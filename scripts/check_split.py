"""黑盒核对独立客户端与服务端，可指定已解包的 bin 目录。"""
from contextlib import contextmanager
from http.client import HTTPConnection
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
import os
from pathlib import Path
import select
import socket
import subprocess
import sys
import tempfile
from threading import Thread
import unittest
import uuid

ROOT = Path(__file__).resolve().parents[1]
TOKEN = 'a' * 32
QUERY_TOKEN = 'b' * 32
ENV = {key: value for key, value in os.environ.items() if not key.startswith('METRIC_')}


@contextmanager
def reply(status, response):
    received = []

    class Handler(BaseHTTPRequestHandler):
        def handle_request(self):
            body = self.rfile.read(int(self.headers.get('Content-Length', '0')))
            received.append((self.path, self.headers, body))
            self.send_response(status)
            self.send_header('Location', '/unexpected')
            self.end_headers()
            self.wfile.write(response(self.path))

        do_GET = do_POST = handle_request

        def log_message(self, *args):
            pass

    with HTTPServer(('127.0.0.1', 0), Handler) as server:
        thread = Thread(target=server.serve_forever, args=(0.02,))
        thread.start()
        try:
            yield f'127.0.0.1:{server.server_port}', received
        finally:
            server.shutdown()
            thread.join()


class SplitTests(unittest.TestCase):
    def client(self, address, *args, body=b'', code=0):
        env = dict(ENV, METRIC_CATALOG_ADDR=address, METRIC_CATALOG_TOKEN=TOKEN,
                   METRIC_QUERY_TOKEN=QUERY_TOKEN, METRIC_DORIS_CONFIG='invalid')
        result = subprocess.run([BIN / 'metric', *args], env=env, input=body,
                                capture_output=True, timeout=20)
        self.assertEqual(result.returncode, code, result.stderr)
        self.assertEqual(result.stdout if code else result.stderr, b'')
        return json.loads(result.stderr if code else result.stdout)

    def test_split_dependencies(self):
        metadata = json.loads(subprocess.check_output(
            ['cargo', 'metadata', '--locked', '--no-deps', '--format-version=1'], cwd=ROOT))
        packages = {package['name']: package for package in metadata['packages']}
        self.assertEqual({target['name'] for package in packages.values()
                          for target in package['targets'] if 'bin' in target['kind']},
                         {'metric', 'metric-server'})
        direct = {dep['name'] for dep in packages['metric-cli']['dependencies'] if not dep['kind']}
        self.assertIn('metric-client', direct)
        self.assertFalse(direct & {'reqwest', 'hyper', 'http'})
        for package in ['metric-cli', 'metric-client']:
            tree = subprocess.check_output(['cargo', 'tree', '--locked', '-p', package,
                                            '-e', 'normal', '--prefix', 'none'], cwd=ROOT, text=True)
            names = {line.split()[0] for line in tree.splitlines()}
            self.assertFalse(names & {'metric-server', 'metric-api', 'metric-doris',
                                      'metric-catalog', 'metric-compiler', 'metric-db-host', 'mysql', 'postgres',
                                      'tokio-postgres', 'datafusion', 'arrow', 'axum'})
            if package == 'metric-client':
                self.assertFalse(names & {'metric-cli', 'clap'})
        self.client('127.0.0.1:1', 'serve', '--help', code=2)

    def test_server(self):
        for flags in [('--bind', '0.0.0.0:0'), ('--enable-managed',), ('--enable-catalog', '--enable-query'),
                      ('--enable-catalog',), ('--enable-query', '--bind', '0.0.0.0:0')]:
            result = subprocess.run([BIN / 'metric-server', *flags], capture_output=True,
                                    env=ENV, timeout=10)
            self.assertNotEqual(result.returncode, 0)
        with subprocess.Popen([BIN / 'metric-server', '--bind', '127.0.0.1:0'],
                              env=ENV, stderr=subprocess.PIPE) as process:
            try:
                self.assertTrue(select.select([process.stderr], [], [], 30)[0])
                line = process.stderr.readline().decode().strip()
                self.assertTrue(line.startswith('metric listening on 127.0.0.1:'), line)
                address = line.split()[-1]
                connection = HTTPConnection(address, timeout=5)
                try:
                    connection.request('GET', '/healthz')
                    self.assertEqual(json.load(connection.getresponse()), {'status': 'ok'})
                finally:
                    connection.close()
                request = (ROOT / 'crates/metric-cli/tests/fixtures/request.json').read_bytes()
                result = self.client(address, 'compile', '--request', '-', body=request)
                self.assertEqual(result['output_schema'][0]['name'], 'total')
                fixtures = ROOT / 'crates/metric-cli/tests/fixtures'
                with tempfile.TemporaryDirectory() as directory:
                    catalog = Path(directory) / 'catalog.json'
                    original = (fixtures / 'catalog.json').read_text()
                    catalog.write_text(original.replace('{', '{"tables":[],', 1))
                    error = self.client(address, 'compile', '--name', 'sales_metrics',
                                        '--metric-view', fixtures / 'metrics.yaml',
                                        '--catalog', catalog, '--query', fixtures / 'query.sql', code=2)
                    self.assertEqual(error['error']['code'], 'INVALID_REQUEST')
            finally:
                process.terminate()
                try:
                    self.assertEqual(process.wait(timeout=10), 0)
                except subprocess.TimeoutExpired:
                    process.kill()
                    raise

    def test_database_configuration(self):
        command = [BIN / 'metric-server', '--enable-query', '--bind', '127.0.0.1:0']
        source = dict(host='10.0.0.9', port=9030, table='stock', grain=True,
                      columns={}, max_rows=10, max_bytes=4096, timeout_secs=3)
        private = ['--allow-private-databases']
        with tempfile.TemporaryDirectory() as directory:
            secret = Path(directory) / 'private-key'
            secret.write_bytes(b'private-value\r\n')
            env = dict(ENV, METRIC_DORIS_PASSWORD_FILE=str(secret), METRIC_QUERY_TOKEN=QUERY_TOKEN,
                       METRIC_DORIS_CONFIG=json.dumps(source))

            def refused(args, settings):
                result = subprocess.run(args, env=settings, capture_output=True, timeout=8)
                self.assertEqual(result.returncode, 1, result.stderr)
                self.assertEqual(result.stdout, b'')
                for sensitive in [str(secret), 'private-value', QUERY_TOKEN, TOKEN, source['host'], 'sensitive']:
                    self.assertNotIn(sensitive.encode(), result.stderr)
                return result.stderr

            refused(command, env)
            with subprocess.Popen(command + private, env=env, stderr=subprocess.PIPE) as process:
                try:
                    self.assertTrue(select.select([process.stderr], [], [], 8)[0])
                    line = process.stderr.readline()
                    self.assertTrue(line.startswith(b'metric listening on 127.0.0.1:'), line)
                finally:
                    process.kill()
            refused([BIN / 'metric-server', '--bind', '0.0.0.0:0', *private], env)
            for host in ['203.0.113.1', '169.254.1.1', 'user:sensitive@host', '/tmp/sensitive', None]:
                refused(command + private, dict(env, METRIC_DORIS_CONFIG=json.dumps(dict(source, host=host))))
            refused(command + private, dict(env, METRIC_DORIS_PASSWORD='private-value'))
            catalog = [BIN / 'metric-server', '--enable-catalog', *private]
            with socket.create_server(('127.0.0.1', 0)) as listener:
                database = dict(port=listener.getsockname()[1], user='reader', dbname='metric')
                identity = dict(workspace='shop', actor='reader', token=TOKEN, write=False, sources=[])
                config = dict(database=database, sources=[], identities=[identity])
                settings = dict(ENV, METRIC_CATALOG_PASSWORD_FILE=str(secret),
                                METRIC_CATALOG_CONFIG=json.dumps(config))
                conflict = dict(settings, METRIC_CATALOG_PASSWORD='private-value')
                self.assertIn('数据库凭据配置无效'.encode(), refused(catalog, conflict))
                database['host'] = 'user:sensitive@host'
                invalid = dict(settings, METRIC_CATALOG_CONFIG=json.dumps(config))
                self.assertIn('目录配置无效'.encode(), refused(catalog, invalid))
                self.assertFalse(select.select([listener], [], [], 0)[0])
                self.assertIn('目录不可用'.encode(), refused(catalog, settings))
                self.assertTrue(select.select([listener], [], [], 0)[0])
            for content in [b'', b'\n', b'one\ntwo', b'one\rtwo', b'a\0b', b'\xff', b'x' * 4097]:
                secret.write_bytes(content)
                refused(command + private, env)
            secret.unlink()
            refused(command + private, env)

    def test_config_files(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'private-catalog.json'
            env = dict(ENV, METRIC_CATALOG_CONFIG_FILE=path, METRIC_CATALOG_PASSWORD='temporary')

            def rejected(message, **options):
                result = subprocess.run([BIN / 'metric-server', '--enable-catalog', '--bind', '127.0.0.1:0'],
                                        env=env | options, capture_output=True, timeout=10)
                self.assertEqual(result.returncode, 1)
                self.assertEqual(result.stdout, b'')
                self.assertIn(message.encode(), result.stderr)
                self.assertNotIn(str(path).encode(), result.stderr)
                self.assertNotIn(TOKEN.encode(), result.stderr)

            rejected('目录配置无效')
            for content in [b'', b'\xff', b'\0', TOKEN.encode()]:
                path.write_bytes(content)
                rejected('目录配置无效')
            with socket.socket() as reserved:
                reserved.bind(('127.0.0.1', 0))
                database = dict(port=reserved.getsockname()[1], user='reader', dbname='metric')
                identity = dict(workspace='shop', actor='reader', token=TOKEN, write=False, sources=[])
                data = json.dumps(dict(database=database, sources=[], identities=[identity]), indent=2)
                path.write_text(data.ljust(1024 * 1024))
                rejected('目录不可用')
                rejected('目录配置无效', METRIC_CATALOG_CONFIG=data)
                path.write_text(data.ljust(1024 * 1024 + 1))
                rejected('目录配置无效')

    def test_http_client(self):
        compile_args = ['compile', '--request', '-']
        fixture = (ROOT / 'crates/metric-cli/tests/fixtures/request.json').read_bytes()
        self.client('127.0.0.1:0', *compile_args, body=fixture, code=1)
        with reply(200, lambda path: b'{"output_schema":[]}') as (addr, received):
            self.client(addr, *compile_args, body=b'{}')
            path, headers, body = received.pop()
            self.assertEqual((path, body), ('/v1/compile', b'{}'))
            self.assertNotIn('Authorization', headers)
            self.client(addr, *compile_args, body=b'x' * 262145, code=2)
            self.assertFalse(received)
        with reply(200, lambda path: json.dumps({'query_id': path.split('/')[-1],
                                                'rows': [], 'schema': []}).encode()) as (addr, received):
            result = self.client(addr, 'query', '--source', 'local', '--request', '-', body=b'{}')
            path, headers, body = received.pop()
            self.assertEqual(uuid.UUID(result['query_id']).version, 4)
            self.assertEqual((path, body), ('/v1/query/local/' + result['query_id'], b'{}'))
            self.assertEqual(headers['Authorization'], 'Bearer ' + QUERY_TOKEN)
        for status, payload in [(302, b'{}'), (200, b'bad'), (200, b'{}'),
                                (200, b' ' * 263169 + b'{"output_schema":[]}')]:
            with reply(status, lambda path: payload) as (addr, received):
                error = self.client(addr, *compile_args, body=b'{}', code=1)
                self.assertEqual(error, {'error': {'code': 'SERVICE_UNAVAILABLE'}})
                self.assertEqual(len(received), 1)
        with reply(200, lambda path: b'{"query_id":"other","schema":[],"rows":[]}') as (addr, _):
            self.client(addr, 'query', '--source', 'local', '--request', '-', body=b'{}', code=1)
        with reply(503, lambda path: b'{"error":{"code":"COMPILER_BUSY","message":"private"}}') as (addr, _):
            result = self.client(addr, *compile_args, body=b'{}', code=1)
            self.assertEqual(result, {'error': {'code': 'COMPILER_BUSY'}})
        with reply(500, lambda path: b'{"error":{"code":"INTERNAL_ERROR","message":"private"}}') as (addr, _):
            result = self.client(addr, *compile_args, body=b'{}', code=1)
            self.assertNotIn('private', str(result))
            self.assertEqual(result['error']['stage'], 'internal')
            self.assertEqual(result['error']['path'], '')
        for addr in ['192.0.2.1:80', '127.0.0.1:0']:
            self.client(addr, *compile_args, body=b'{}', code=1)

    def test_catalog_client(self):
        error = b'{"error":{"code":"INVALID_DDL","offset":3,"message":"private"}}'
        with reply(400, lambda path: error) as (addr, received):
            result = self.client(addr, 'ddl', '--request', '-', '--key', 'once', body=b'{}', code=2)
            self.assertEqual(result, {'error': {'code': 'INVALID_DDL', 'offset': 3}})
            path, headers, body = received.pop()
            self.assertEqual((path, body), ('/v1/assets/ddl', b'{}'))
            self.assertEqual(headers['Idempotency-Key'], 'once')
            self.assertEqual(headers['Authorization'], 'Bearer ' + TOKEN)
            self.client(addr, 'model', 'history', '../bad', code=2)
            self.assertFalse(received)
        query_id = str(uuid.uuid4())
        payload = json.dumps({'query_id': query_id, 'schema': [], 'rows': []}).encode()
        with reply(200, lambda path: payload) as (addr, received):
            result = self.client(addr, 'model', 'query', '--request', '-', '--id', query_id, body=b'{}')
            self.assertEqual(result['query_id'], query_id)
            path, headers, body = received.pop()
            self.assertEqual((path, body), ('/v1/assets/queries/' + query_id, b'{}'))
            self.assertEqual(headers['Authorization'], 'Bearer ' + TOKEN)
            self.assertNotIn('Idempotency-Key', headers)
        error = b'{"error":{"code":"RETIREMENT_BLOCKED","blockers":["query","private"]}}'
        with reply(409, lambda path: error) as (addr, _):
            result = self.client(addr, 'ddl', '--request', '-', body=b'{}', code=2)
            self.assertEqual(result, {'error': {'code': 'RETIREMENT_BLOCKED', 'blockers': ['query']}})


if __name__ == '__main__':
    if len(sys.argv) > 1:
        BIN = Path(sys.argv.pop(1)).resolve()
    else:
        subprocess.run(['cargo', 'build', '--workspace', '--all-features', '--locked', '--bins'],
                       cwd=ROOT, check=True)
        BIN = Path(os.environ.get('CARGO_TARGET_DIR', ROOT / 'target')) / 'debug'
    unittest.main()
