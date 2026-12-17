"""通过本机伪终端和隔离 HTTP 服务核对 SQL 控制台。"""
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import errno
import json
import os
from pathlib import Path
import pty
import select
import signal
import socket
import subprocess
import tempfile
import termios
from threading import Event, Thread
import time
import unittest
import uuid

from check_split import ENV, ROOT, TOKEN

BIN = Path(os.environ.get('CARGO_TARGET_DIR', ROOT / 'target')) / 'debug' / 'metric'
SQL = 'SELECT region FROM inventory_metrics'


class Terminal:
    def open_terminal(self, command, env):
        self.master, slave = pty.openpty()
        self.addCleanup(os.close, self.master)
        termios.tcsetwinsize(slave, (40, 160))
        self.process = subprocess.Popen(command, env=env, stdin=slave, stdout=slave, stderr=slave)
        os.close(slave)
        self.addCleanup(self.process.wait, 5)
        self.addCleanup(self.process.kill)
        self.pending = b''

    def wait(self, text):
        end = time.monotonic() + 10
        while text.encode() not in self.pending:
            if not select.select([self.master], [], [], max(0, end - time.monotonic()))[0]:
                self.fail(f'{text} 未出现 {self.pending[-500:]}')
            chunk = os.read(self.master, 4096)
            self.assertTrue(chunk, self.pending)
            self.pending += chunk
        before, _, self.pending = self.pending.partition(text.encode())
        return before

    def send(self, text):
        os.write(self.master, text.encode())

    def finish(self, code):
        end = time.monotonic() + 10
        while self.process.poll() is None:
            remaining = end - time.monotonic()
            if remaining <= 0:
                self.fail('控制台没有退出')
            if select.select([self.master], [], [], min(remaining, 0.2))[0]:
                try:
                    if not os.read(self.master, 4096):
                        break
                except OSError as error:
                    if error.errno != errno.EIO:
                        raise
                    break
        self.assertEqual(self.process.wait(5), code)


class Console(Terminal, unittest.TestCase):
    def setUp(self):
        self.calls = []
        self.started = Event()
        self.cancelled = Event()
        self.disconnected = Event()
        self.mode = 'normal'
        test = self

        class Handler(BaseHTTPRequestHandler):
            def log_message(self, *args):
                pass

            def finish(self):
                super().finish()
                test.disconnected.set()

            def handle_request(self):
                body = json.loads(self.rfile.read(int(self.headers.get('Content-Length', 0))) or b'{}')
                test.calls.append((self.command, self.path, body))
                if test.mode == 'drop_response' and self.command == 'POST':
                    self.close_connection = True
                    return
                status, result = test.reply(self.command, self.path, self.headers.get('Authorization'))
                payload = json.dumps(result).encode()
                test.connection = self.connection
                self.send_response(status)
                self.send_header('Content-Length', str(len(payload)))
                self.end_headers()
                self.wfile.write(payload)

            do_GET = do_POST = do_DELETE = handle_request

        server = self.enterContext(ThreadingHTTPServer(('127.0.0.1', 0), Handler))
        self.handler = Handler
        Thread(target=server.serve_forever, args=(0.02,), daemon=True).start()
        self.addCleanup(server.shutdown)
        self.home = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.env = dict(ENV, HOME=str(self.home), TERM='xterm-256color',
                        METRIC_CATALOG_ADDR=f'127.0.0.1:{server.server_port}', METRIC_CATALOG_TOKEN=TOKEN)

    def reply(self, method, path, auth):
        identifier = path.split('/')[-1]
        if auth != 'Bearer ' + TOKEN:
            return 401, dict(error=dict(code='UNAUTHORIZED'))
        if path.endswith('/session'):
            if self.mode == 'old':
                return 404, {}
            can_read = self.mode != 'runner'
            return 200, dict(workspace='shop', execute=True, discover=can_read, read=can_read, sql=can_read)
        if path.endswith('/published'):
            return 200, dict(models=[dict(name='inventory_metrics', publication=1)])
        if path == '/v1/catalog/catalogs':
            return 200, dict(catalogs=['local', 'prod'])
        if path == '/v1/catalog/schemas?catalog=prod':
            return 200, dict(schemas=['east', 'west'])
        if path.startswith('/v1/catalog/objects'):
            item = dict(object_id='daffbeef-1234-4567-89ab-012345678901', name='local.default.stock',
                        kind='TABLE', version=1, status='registered')
            if 'prod.east.stock' in path or 'catalog=prod&schema=east' in path:
                item['name'] = 'prod.east.stock'
            if '/stock' in path or 'prod.east.stock' in path:
                return 200, dict(item, fields=[dict(role='COLUMN', ordinal=0, name='qty\x1b',
                                                     type='int64', nullable=False)])
            return 200, dict(objects=[item], next_cursor=None)
        if path.endswith('/inventory_metrics'):
            return 200, dict(name='inventory_metrics', publication=1, revision=1, dimensions=['region'],
                             measures=['stock'], queries=[dict(name='regional', sql=SQL)])
        if method == 'DELETE':
            self.cancelled.set()
            return 202, dict(query_id=identifier, accepted=True)
        if method == 'GET':
            if self.mode == 'idle':
                return 200, dict(query_id=identifier, state='success')
            return 200, dict(query_id=identifier, state='cancelled')
        if self.mode == 'slow':
            self.started.set()
            self.cancelled.wait(5)
            return 409, dict(error=dict(code='CANCELLED'))
        if self.mode == 'blocked':
            return 422, dict(error=dict(code='POLICY_BLOCKED', message=TOKEN))
        schema = [dict(name=name, type=kind, nullable=True) for name, kind in
                  [('area', 'utf8'), ('units', 'int64'), ('amount', 'decimal(22,2)')]]
        rows = [['华东\x1b', '9223372036854775807', '12.60'], ['', None, None]]
        result = dict(query_id=identifier, model='inventory_metrics', publication=1, revision=1,
                      binding_version=7, schema=schema, rows=rows)
        if '/queries/' in path:
            result['query_name'] = 'regional'
        if self.mode == 'bad':
            rows.append([1])
        if self.mode == 'mismatch':
            result['query_id'] = str(uuid.uuid4())
        if self.mode == 'wrong_type':
            rows[0][-1] = 12.6
        if self.mode == 'version':
            result['revision'] = 0
        if self.mode == 'empty':
            result['rows'] = []
        return 200, result

    def batch(self, *args, code=0, body=''):
        result = subprocess.run([BIN, *args], input=body, capture_output=True, text=True, timeout=8, env=self.env)
        self.assertEqual(result.returncode, code, result.stderr)
        self.assertEqual(result.stdout if code else result.stderr, '')
        return result.stderr if code else result.stdout

    def shell(self, *args):
        self.open_terminal([BIN, *args], self.env)

    def test_namespace(self):
        self.shell()
        self.wait('metric>')
        for command in ['USE CATALOG prod', 'USE SCHEMA east', 'USE SCHEMA missing',
                        'SHOW TABLES', 'DESCRIBE stock', SQL, 'USE CATALOG prod', SQL]:
            self.send(command + ';\r')
            output = self.wait('metric>')
            if command.endswith('missing'):
                self.assertIn(b'NOT_FOUND', output)
            if command in ('SHOW TABLES', 'DESCRIBE stock'):
                self.assertIn(b'prod.east.stock', output)
        posts = [call for call in self.calls if call[0] == 'POST']
        self.assertEqual(len(posts), 2)
        self.assertTrue(posts[0][1].startswith('/v2/assets/sql/'))
        self.assertEqual(posts[0][2], dict(sql=SQL+';', namespace=dict(catalog='prod', schema='east')))
        self.assertEqual(posts[1][2]['namespace'], dict(catalog='prod'))
        self.batch('-c', 'SELECT region FROM prod.west.metrics')
        self.assertEqual(self.calls[-1][2]['namespace'], dict(catalog='local', schema='default'))
        self.send('\\q\r')
        self.finish(0)
        self.shell()
        self.wait('metric>')
        self.send(SQL + ';\r')
        self.wait('12.60')
        self.assertEqual(self.calls[-1][2]['namespace'], dict(catalog='local', schema='default'))

    def test_object_discovery(self):
        self.mode = 'runner'
        command = 'show tables in local.default limit 1;'
        page = json.loads(self.batch('-c', command))
        self.assertEqual(page['objects'][0]['name'], 'local.default.stock')
        request = self.calls[-1]
        self.assertEqual(request[0], 'GET')
        self.assertIn('/v1/catalog/objects?', request[1])
        self.assertIn('kind=TABLE', request[1])
        self.assertIn('limit=1', request[1])
        detail = self.batch('-f', '-', '--format', 'table', body='describe stock version 1;')
        self.assertIn('qty\\u{1b}', detail)
        self.assertNotIn('\x1b', detail)
        self.assertEqual(self.calls[-1][1], '/v1/catalog/objects/stock?version=1')
        for invalid in ['SHOW TABLES LIMIT 0', 'SHOW VIEWS', 'DESCRIBE ../stock', 'DESCRIBE stock VERSION -1']:
            self.batch('-c', invalid, code=2)
        self.assertEqual(len(self.calls), 2)
        self.batch('-f', '-', body='-- report\n/* scope */ SHOW TABLES LIMIT 1; -- done\n')
        self.assertEqual(self.calls[-1], request)
        self.shell()
        self.wait('metric>')
        self.send(command + '\r')
        self.wait('local.default.stock')
        self.assertEqual(self.calls[-1], request)
        self.send('\\status\r')
        self.wait('本次会话还没有查询')
        self.assertTrue(all(call[0] == 'GET' for call in self.calls))
        self.send('\\run inventory_metrics.regional\r')
        self.wait('12.60')
        query_id = self.calls[-1][1].split('/')[-1]
        self.send(command + '\r')
        self.wait('local.default.stock')
        self.send('\\status\r')
        self.wait(query_id + ' · cancelled')

    def test_entry_and_connection(self):
        self.assertIn('INVALID_ARGUMENTS', self.batch(code=2))
        self.batch('shell', code=2)
        self.batch('-c', SQL, '-f', '-', code=2)
        directory = self.home / '.config/metric'
        directory.mkdir(parents=True)
        token = directory / 'token'
        token.write_text(TOKEN + '\n')
        config = directory / 'client.json'
        config.write_text(json.dumps(dict(address=self.env['METRIC_CATALOG_ADDR'], token_file=str(token))))
        del self.env['METRIC_CATALOG_TOKEN']
        self.batch('-c', SQL, code=1)
        self.assertFalse(self.calls)
        del self.env['METRIC_CATALOG_ADDR']
        saved = config.read_text()
        for invalid in [saved[:-1] + ', "extra": true}', saved[:-1] + ', "address": "127.0.0.1:1"}',
                        saved.replace(str(token), 'relative'), ' ' * 16385 + saved]:
            config.write_text(invalid)
            error = json.loads(self.batch('-c', SQL, code=1))
            self.assertEqual(error, dict(error=dict(code='INVALID_CONFIG')))
        config.write_text(saved)
        token.write_text(TOKEN + '\n' + TOKEN)
        self.batch('-c', SQL, code=1)
        self.assertFalse(self.calls)
        token.write_text(TOKEN + '\n')
        self.batch('-c', SQL)
        token.write_text('b' * 32)
        self.shell()
        self.wait('UNAUTHORIZED')
        self.finish(2)
        token.write_text(TOKEN)
        self.mode = 'old'
        self.shell('shell')
        self.wait('升级')
        self.finish(1)

    def test_runner_permissions(self):
        self.mode = 'runner'
        self.shell()
        self.wait('仅可运行登记查询')
        self.wait('metric>')
        self.send('\\edit inventory_metrics.regional\r')
        self.wait('FORBIDDEN')
        self.send(SQL + ';\r')
        self.wait('FORBIDDEN')
        self.assertEqual(len(self.calls), 1)
        self.send('\\run inventory_metrics.regional\r')
        self.wait('12.60')
        self.assertIn('/queries/', self.calls[-1][1])

    def test_recovery_and_eof(self):
        self.shell('shell')
        self.wait('metric>')
        self.send('\\unknown\r')
        self.wait('命令不可用')
        self.send('-- comment ;\r')
        self.wait('metric>')
        self.mode = 'blocked'
        self.send(SQL + ';\r')
        self.wait('POLICY_BLOCKED')
        self.mode = 'normal'
        self.send(SQL + ';\r')
        self.wait('12.60')
        self.send('SELECT incomplete\r')
        self.wait('->')
        self.send('\x04')
        self.finish(0)
        self.assertEqual(sum(call[0] == 'POST' for call in self.calls), 2)

    def test_repl_editing(self):
        self.shell()
        self.wait('shop')
        self.wait('metric>')
        self.send('\\d\r')
        self.wait('inventory_metrics')
        self.wait('metric>')
        self.send('\\edit inventory_metrics.regional\r')
        self.wait('SELECT region')
        self.assertFalse(any(call[0] == 'POST' for call in self.calls))
        self.send('\x03')
        self.wait('metric>')
        self.send('\x1b[200~SELECT a FROM test;\nSELECT b FROM test;\x1b[201~\r')
        self.wait('INVALID_SQL')
        self.send("SELECT region /* ; /* ; */ */ -- ;\r")
        self.wait('->')
        self.send("FROM inven\t;\r")
        self.wait('12.60')
        self.assertIn('inventory_metrics', self.calls[-1][2]['sql'])
        self.wait('metric>')
        self.send('\x1b[A\r')
        self.wait('12.60')
        self.wait('metric>')
        self.send('\\run inventory_metrics.regional\r')
        self.wait('12.60')
        self.assertEqual(self.calls[-1][2], dict(model='inventory_metrics', query_name='regional'))
        self.wait('metric>')
        self.send('\\q\r')
        self.finish(0)
        self.assertEqual(sum(call[0] == 'POST' for call in self.calls), 3)

    def test_idle_disconnect(self):
        def close_idle():
            self.disconnected.clear()
            self.connection.shutdown(socket.SHUT_WR)
            self.assertTrue(self.disconnected.wait(5), '控制台等待输入时未处理连接关闭')

        self.handler.protocol_version = 'HTTP/1.1'
        self.mode = 'idle'
        self.shell()
        self.wait('metric>')
        for command in ['\\run inventory_metrics.regional', SQL + ';']:
            close_idle()
            self.send(command + '\r')
            self.assertIn(b'12.60', self.wait('metric>'))
            query_id = self.calls[-1][1].split('/')[-1]
            close_idle()
            self.send('\\status\r')
            self.assertIn(f'{query_id} · success'.encode(), self.wait('metric>'))
        self.mode = 'drop_response'
        self.send(SQL + ';\r')
        output = self.wait('metric>')
        self.assertIn('未确认执行结果'.encode(), output)
        self.assertIn(self.calls[-1][1].split('/')[-1].encode(), output)
        self.send('\\q\r')
        self.finish(0)
        self.assertEqual([method for method, *_ in self.calls], ['GET', 'POST', 'GET', 'POST', 'GET', 'POST'])

    def test_cancel(self):
        self.mode = 'slow'
        self.shell()
        self.wait('metric>')
        self.send(SQL + ';\r')
        self.wait('\r\n')
        self.assertTrue(self.started.wait(4))
        self.process.send_signal(signal.SIGINT)
        self.wait('CANCELLED')
        self.send('\\status\r')
        self.wait('cancelled')
        self.assertEqual([method for method, *_ in self.calls], ['GET', 'POST', 'DELETE', 'GET'])
        self.assertEqual(len({path.split('/')[-1] for _, path, _ in self.calls[1:]}), 1)

    def test_table_and_json(self):
        self.batch('-c', SQL + ';' + SQL, code=2)
        self.batch('-f', '-', body='a' * 16385, code=2)
        self.assertFalse(self.calls)
        result = json.loads(self.batch('-f', '-', body=SQL))
        self.assertEqual(uuid.UUID(result['query_id']).version, 4)
        report = self.home / 'report.sql'
        report.write_text(SQL + ';\n')
        again = json.loads(self.batch('-f', report, '--format', 'json'))
        self.assertNotEqual(result['query_id'], again['query_id'])
        self.assertEqual(result['rows'], again['rows'])
        table = self.batch('-c', SQL, '--format', 'table')
        for part in ['华东', '9223372036854775807', '12.60', 'NULL', "''", '2 行', '发布 1']:
            self.assertIn(part, table)
        self.assertNotIn('\x1b', table)
        self.mode = 'empty'
        self.assertIn('0 行', self.batch('-c', SQL, '--format', 'table'))
        for self.mode in ['bad', 'mismatch', 'wrong_type', 'version']:
            self.batch('-c', SQL, '--format', 'table', code=1)
        self.mode = 'blocked'
        error = json.loads(self.batch('-c', SQL, code=2))
        self.assertEqual(error['error'], dict(code='POLICY_BLOCKED'))
        self.assertEqual(error['query_id'], self.calls[-1][1].split('/')[-1])


if __name__ == '__main__':
    unittest.main()
