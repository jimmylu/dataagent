"""黑盒核对独立客户端与服务端，可指定已解包的 bin 目录。"""
from contextlib import contextmanager
from http.client import HTTPConnection
from http.server import BaseHTTPRequestHandler, HTTPServer
import json
import os
from pathlib import Path
import select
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
                                      'metric-catalog', 'metric-compiler', 'mysql', 'postgres',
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
