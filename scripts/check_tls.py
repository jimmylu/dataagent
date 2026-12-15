"""在本机生成临时 CA，验证双向 TLS 及业务授权。"""
from contextlib import contextmanager
from http.client import HTTPSConnection, RemoteDisconnected
import json
import os
from pathlib import Path
import select
import socket
import ssl
import subprocess
import sys
import tempfile
import time
import unittest
import uuid

ROOT = Path(__file__).resolve().parents[1]
ENV = {key: value for key, value in os.environ.items() if not key.startswith('METRIC_')}
TOKEN = 'a' * 32


def certificates(directory):
    def issue(name, issuer=None, *extensions):
        options = ['-newkey', 'ec', '-pkeyopt', 'ec_paramgen_curve:P-256', '-nodes',
                   '-keyout', name + '.key', '-subj', '/CN=' + name]
        if issuer:
            options.extend(['-new', '-out', name + '.csr', '-addext', 'basicConstraints=critical,CA:FALSE',
                            '-addext', 'keyUsage=critical,digitalSignature'])
        else:
            options.extend(['-x509', '-days', '1', '-out', name + '.pem',
                            '-addext', 'basicConstraints=critical,CA:TRUE',
                            '-addext', 'keyUsage=critical,keyCertSign,cRLSign'])
        for extension in extensions:
            options.extend(['-addext', extension])
        subprocess.run(['openssl', 'req', *options], check=True, cwd=directory, capture_output=True)
        if issuer:
            subprocess.run(['openssl', 'x509', '-req', '-in', name + '.csr', '-days', '1',
                            '-CA', issuer + '.pem', '-CAkey', issuer + '.key', '-CAcreateserial',
                            '-copy_extensions', 'copy', '-out', name + '.pem'],
                           check=True, cwd=directory, capture_output=True)

    issue('servers')
    issue('clients')
    issue('server', 'servers', 'extendedKeyUsage=serverAuth', 'subjectAltName=DNS:localhost,DNS:metric-api')
    issue('client', 'clients', 'extendedKeyUsage=clientAuth')
    issue('foreign', 'servers', 'extendedKeyUsage=clientAuth')
    return (
        dict(METRIC_SERVER_CERT_FILE=directory / 'server.pem', METRIC_SERVER_KEY_FILE=directory / 'server.key',
             METRIC_CLIENT_CA_FILE=directory / 'clients.pem'),
        dict(METRIC_CLIENT_CERT_FILE=directory / 'client.pem', METRIC_CLIENT_KEY_FILE=directory / 'client.key',
             METRIC_SERVER_CA_FILE=directory / 'servers.pem'),
    )


class TlsTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        temporary = tempfile.TemporaryDirectory()
        cls.addClassCleanup(temporary.cleanup)
        cls.directory = Path(temporary.name)
        cls.server, cls.client = certificates(cls.directory)
        cls.fixture = (ROOT / 'crates/metric-cli/tests/fixtures/request.json').read_bytes()

    def test_configuration(self):
        def reject(env, *flags):
            result = subprocess.run([BIN / 'metric-server', '--bind', '127.0.0.1:0', *flags],
                                    env=ENV | env, capture_output=True, timeout=10)
            self.assertEqual(result.returncode, 1, result.stderr)
            self.assertEqual(result.stdout, b'')
            self.assertNotIn(str(self.directory).encode(), result.stderr)
            self.assertNotIn(b'PRIVATE KEY', result.stderr)

        reject({}, '--mtls')
        reject(self.server)
        for name in self.server:
            reject({key: path for key, path in self.server.items() if key != name}, '--mtls')
            reject(self.server | {name: self.directory / 'missing'}, '--mtls')
        reject(dict(self.server, METRIC_SERVER_KEY_FILE=self.directory / 'client.key'), '--mtls')
        reject(dict(self.server, METRIC_CLIENT_CA_FILE=self.directory / 'server.key'), '--mtls')
        oversized = self.directory / 'large.pem'
        oversized.write_bytes((self.directory / 'server.pem').read_bytes() + b' ' * 1048576)
        reject(dict(self.server, METRIC_SERVER_CERT_FILE=oversized), '--mtls')

    @contextmanager
    def listening(self, *flags, **settings):
        with subprocess.Popen([BIN / 'metric-server', '--bind', '127.0.0.1:0', '--mtls', *flags],
                              env=ENV | self.server | settings, stderr=subprocess.PIPE) as process:
            try:
                self.assertTrue(select.select([process.stderr], [], [], 30)[0])
                line = process.stderr.readline().decode().strip()
                self.assertTrue(line.startswith('metric listening on 127.0.0.1:'), line)
                self.process = process
                yield int(line.rsplit(':', 1)[1])
                if process.poll() is None:
                    process.terminate()
                self.assertEqual(process.wait(timeout=10), 0)
                self.assertEqual(process.stderr.read(), b'')
            finally:
                if process.poll() is None:
                    process.kill()

    def request(self, port, path, method='GET', identity='client', token=None, tls12=False):
        context = ssl.create_default_context(cafile=self.client['METRIC_SERVER_CA_FILE'])
        if tls12:
            context.maximum_version = ssl.TLSVersion.TLSv1_2
        if identity:
            context.load_cert_chain(self.directory / (identity + '.pem'), self.directory / (identity + '.key'))
        connection = HTTPSConnection('localhost', port, timeout=5, context=context)
        try:
            headers = {'Authorization': 'Bearer ' + token} if token else {}
            connection.request(method, path, headers=headers)
            response = connection.getresponse()
            return response.status, json.load(response)
        finally:
            connection.close()

    def compile(self, address, credentials, code):
        env = dict(ENV | credentials, METRIC_CATALOG_ADDR=address, METRIC_CATALOG_TOKEN=TOKEN,
                   HTTPS_PROXY='http://127.0.0.1:1', NO_PROXY='')
        result = subprocess.run([BIN / 'metric', 'compile', '--request', '-'], input=self.fixture,
                                capture_output=True, timeout=20, env=env)
        self.assertEqual(result.returncode, code, result.stderr)
        if code:
            self.assertEqual(result.stdout, b'')
            self.assertEqual(json.loads(result.stderr), {'error': {'code': 'SERVICE_UNAVAILABLE'}})
        else:
            self.assertEqual(result.stderr, b'')
            self.assertEqual(json.loads(result.stdout)['output_schema'][0]['name'], 'total')

    def test_handshake(self):
        with self.listening() as port:
            with self.assertRaises((ssl.SSLError, ConnectionResetError)):
                self.request(port, '/healthz', tls12=True)
            for identity in [None, 'foreign']:
                for path in ['/healthz', '/readyz', '/v1/compile']:
                    with self.assertRaises((ssl.SSLError, ConnectionResetError, RemoteDisconnected)):
                        self.request(port, path, identity=identity)
            with socket.create_connection(('127.0.0.1', port), timeout=5) as plain:
                plain.sendall(b'GET /healthz HTTP/1.1\r\nHost: localhost\r\n\r\n')
                try:
                    self.assertNotIn(b'HTTP/', plain.recv(1024))
                except ConnectionResetError:
                    pass
            with socket.create_connection(('127.0.0.1', port), timeout=5):
                self.assertEqual(self.request(port, '/healthz'), (200, {'status': 'ok'}))
                self.assertEqual(self.request(port, '/readyz')[1]['capabilities'], ['compile'])
                self.compile(f'https://localhost:{port}', self.client, 0)

    def test_client(self):
        with self.listening() as port:
            address = f'https://localhost:{port}'
            for name in self.client:
                self.compile(address, {key: path for key, path in self.client.items() if key != name}, 1)
            self.compile(address, dict(self.client, METRIC_SERVER_CA_FILE=self.directory / 'clients.pem'), 1)
            self.compile(f'https://127.0.0.1:{port}', self.client, 1)
            for invalid in [address + '/', address + '?private', address + '#private',
                            f'https://private@localhost:{port}', f'http://localhost:{port}']:
                self.compile(invalid, self.client, 1)
        with socket.create_server(('127.0.0.1', 0)) as plain:
            self.compile(f'127.0.0.1:{plain.getsockname()[1]}', self.client, 1)
            self.assertFalse(select.select([plain], [], [], 0)[0])

    def test_rotation(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            server, client = certificates(directory)

            def bundle(name, old, new):
                path = directory / (name + '.pem')
                path.write_bytes(old[name].read_bytes() + new[name].read_bytes())
                return {name: path}

            clients = bundle('METRIC_CLIENT_CA_FILE', self.server, server)
            servers = bundle('METRIC_SERVER_CA_FILE', self.client, client)
            for identity in [self.server, server]:
                with self.listening(**(identity | clients)) as port:
                    for caller in [self.client, client]:
                        self.compile(f'https://localhost:{port}', caller | servers, 0)
            with self.listening(**server) as port:
                address = f'https://localhost:{port}'
                self.compile(address, client, 0)
                self.compile(address, self.client | servers, 1)
                self.compile(address, dict(client, METRIC_SERVER_CA_FILE=self.client['METRIC_SERVER_CA_FILE']), 1)

    def test_shutdown(self):
        context = ssl.create_default_context(cafile=self.client['METRIC_SERVER_CA_FILE'])
        context.load_cert_chain(self.client['METRIC_CLIENT_CERT_FILE'], self.client['METRIC_CLIENT_KEY_FILE'])
        with self.listening() as port, socket.create_connection(('127.0.0.1', port), timeout=5) as socket_io:
            with context.wrap_socket(socket_io, server_hostname='localhost') as stream, stream.makefile('rb') as raw:
                stream.sendall(('POST /v1/compile HTTP/1.1\r\nHost: localhost\r\nExpect: 100-continue\r\n'
                                'Connection: close\r\nContent-Type: application/json\r\n'
                                f'Content-Length: {len(self.fixture)}\r\n\r\n').encode())
                self.assertTrue(raw.readline().startswith(b'HTTP/1.1 100 '))
                self.assertEqual(raw.readline(), b'\r\n')
                self.process.terminate()
                for _ in range(100):
                    try:
                        socket.create_connection(('127.0.0.1', port), timeout=1).close()
                    except ConnectionRefusedError:
                        break
                    except ConnectionResetError:
                        pass
                    time.sleep(0.02)
                else:
                    self.fail('TLS 监听未停止')
                self.assertIsNone(self.process.poll())
                stream.sendall(self.fixture)
                headers, body = raw.read().split(b'\r\n\r\n', 1)
                self.assertTrue(headers.startswith(b'HTTP/1.1 200 '))
                self.assertEqual(json.loads(body)['output_schema'][0]['name'], 'total')

    def test_query_scope(self):
        config = dict(port=9030, table='stock', grain=True, columns={}, max_rows=10,
                      max_bytes=4096, timeout_secs=3)
        with self.listening('--enable-query', METRIC_DORIS_CONFIG=json.dumps(config),
                            METRIC_QUERY_TOKEN=TOKEN, METRIC_DORIS_PASSWORD='temporary') as port:
            path = f'/v1/query/local/{uuid.uuid4()}'
            for method in ['POST', 'DELETE']:
                with self.assertRaises((ssl.SSLError, ConnectionResetError, RemoteDisconnected)):
                    self.request(port, path, method, identity=None, token=TOKEN)
                for token in [None, 'b' * 32]:
                    self.assertEqual(self.request(port, path, method, token=token)[0], 401)
                self.assertEqual(self.request(port, path.replace('local', 'other'), method, token=TOKEN)[0], 403)


if __name__ == '__main__':
    BIN = Path(sys.argv.pop(1)).resolve() if len(sys.argv) > 1 else Path(
        os.environ.get('CARGO_TARGET_DIR', ROOT / 'target')) / 'debug'
    unittest.main()
