"""用本地 Docker 和一次性数据库演练受管镜像升级与回退。"""
import hashlib
import json
import os
from pathlib import Path
import re
import secrets
import subprocess
import sys
import tempfile
import time
import unittest
import uuid

from check_database_network import DockerLab, IMAGE, ROOT, docker
from check_console import Terminal
from check_tls import certificates
from managed_load import matches

DEPLOY = ROOT / 'deploy'
PREVIOUS = 'debian:bookworm-slim@sha256:e67eeead736ff7bbe258ef088bff683635c561b1fcfefad0806c1df4ab49ce0e'


class Delivery(Terminal, DockerLab):
    def build(self, name, *options):
        image = f'{self.network}:{name}'
        server = ROOT / 'target/x86_64-unknown-linux-gnu/release/metric-server'
        self.assertTrue(server.is_file(), f'镜像使用 {server}，先在该路径准备 Linux 服务端程序')
        packaged = BIN / 'metric-server'
        if packaged.is_file():
            self.assertEqual(hashlib.sha256(server.read_bytes()).hexdigest(),
                             hashlib.sha256(packaged.read_bytes()).hexdigest())
        subprocess.run(['docker', 'build', '--platform', 'linux/amd64', '--pull=false',
                        '-f', DEPLOY / 'Dockerfile', '-t', image, *options, ROOT],
                       check=True, timeout=180)
        self.addCleanup(docker, 'image', 'rm', image)
        info = json.loads(docker('image', 'inspect', image))[0]
        self.assertEqual((info['Os'], info['Architecture']), ('linux', 'amd64'))
        self.assertEqual(info['Config']['User'], '65532:65532')
        self.assertEqual(info['Config']['Entrypoint'], ['/usr/local/bin/metric-server'])
        docker('run', '--pull=never', '--rm', '--network', 'none', '--entrypoint', 'sh', image,
               '-ec', 'test ! -e /run/secrets && ! command -v metric && ! command -v cargo'
                     ' && test -r /usr/share/licenses/metric/LICENSE'
                     ' && test -r /usr/share/licenses/metric/THIRD_PARTY_LICENSES.md')
        return image, info['Id']

    def compose(self, *args, omit=None):
        env = {key: value for key, value in os.environ.items() if not key.startswith(('METRIC_', 'COMPOSE_'))}
        env.update(METRIC_IMAGE=self.image, METRIC_NETWORK=self.network, METRIC_SECRETS_DIR=str(self.files))
        if omit:
            del env[omit]
        return subprocess.run(['docker', 'compose', '--env-file', os.devnull, '-p', self.network,
                               '-f', DEPLOY / 'compose.yaml', *args], env=env, capture_output=True,
                              text=True, timeout=90, check=True).stdout.strip()

    def prepare(self):
        instructions = (ROOT / 'docs/operations.md').read_text()
        ddl, grants = re.findall(r'```sql\n(.*?)```', instructions, re.S)[:2]
        catalog, reader, token = self.credentials = [secrets.token_hex(24) for _ in range(3)]
        schema = '\n'.join((ROOT / 'crates/metric-catalog' / f'{name}.sql').read_text()
                           for name in ['schema', 'managed', 'governance', 'upgrade-042'])
        self.postgres(f"CREATE ROLE metric_service LOGIN PASSWORD '{catalog}';\n" + schema + '\n' + grants)
        self.mysql = self.doris(ddl + f"\nCREATE USER 'metric_reader'@'%' IDENTIFIED BY '{reader}';"
                   "\nGRANT SELECT_PRIV ON readonly_lab.stock_detail TO 'metric_reader'@'%';")
        self.fixture = json.loads((ROOT / 'crates/metric-doris/src/models/inventory_snapshots.json').read_text())
        self.model = self.fixture['metric_view']['name']
        identity = dict(workspace='shop', actor='tester', token=token, write=True, sources=['stock'],
                        access=dict(models=[self.model], read=True, discover=True),
                        managed=dict(publish=True, execute=True, audit=True, recover=True, sql=True, revoke=True))
        identities = [identity, dict(identity, actor='fixed', token=secrets.token_hex(24), write=False,
                                     managed=dict(execute=True, sql=True))]
        identity['managed']['dynamic_sql'] = True
        for actor, discover, read in [('runner', False, False), ('browser', True, False), ('author', True, True)]:
            identities.append(dict(identity, actor=actor, token=secrets.token_hex(24), write=False,
                                   access=dict(models=[self.model], discover=discover, read=read),
                                   managed=dict(execute=True)))
        config = dict(database=dict(host='catalog-db', port=5432, user='metric_service', dbname='postgres'),
                      sources=[dict(workspace='shop', id='stock', version=1, table=self.fixture['catalog']['tables'][0])],
                      identities=identities)
        managed = json.loads(re.search(r"export METRIC_MANAGED_CONFIG='(.*)'", instructions)[1])
        managed['bindings'][0]['reader']['host'] = 'doris-fe'
        self.expected = json.loads(re.search(r'```json\n(.*?)```', (ROOT / 'docs/integration.md').read_text(), re.S)[1])
        directory = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.files = directory / 'server'
        self.files.mkdir()
        server, client = certificates(directory)
        for path in server.values():
            (self.files / path.name).write_bytes(path.read_bytes())
        for name, value in [('catalog.json', json.dumps(config, indent=2)), ('managed.json', json.dumps(managed)),
                            ('catalog.pass', catalog), ('doris.pass', reader)]:
            (self.files / name).write_text(value + '\n')
        for path in self.files.iterdir():
            path.chmod(0o444)
        self.client = self.container('--entrypoint', '/bin/sleep', IMAGE, '900')
        docker('cp', str(BIN / 'metric'), f'{self.client}:/tmp/metric')
        self.flags = ['-e', 'METRIC_CATALOG_ADDR=https://metric-api:8443']
        for variable, path in client.items():
            docker('cp', str(path), f'{self.client}:/tmp/{path.name}')
            self.flags.extend(['-e', f'{variable}=/tmp/{path.name}'])
        docker('exec', '-i', self.client, 'sh', '-ec', 'umask 077; cat >/tmp/token', body=token)
        for account in identities:
            docker('exec', '-i', self.client, 'sh', '-ec', 'umask 077; cat >"/tmp/$1"', 'auth',
                   account['actor'], body='Authorization: Bearer ' + account['token'])

    def metric(self, *args, body=None):
        result = docker('exec', '-i', *self.flags, self.client, 'sh', '-ec',
                        'export METRIC_CATALOG_TOKEN=$(cat /tmp/token); exec /tmp/metric "$@"',
                        'metric', *args, body=json.dumps(body) if body else None)
        return json.loads(result)

    def sanitized(self, text):
        for value in [*self.credentials, 'PRIVATE KEY']:
            self.assertFalse(value in text, '输出包含凭据')

    def check_rejections(self):
        for name in ['METRIC_IMAGE', 'METRIC_NETWORK', 'METRIC_SECRETS_DIR']:
            with self.assertRaises(subprocess.CalledProcessError) as error:
                self.compose('config', omit=name)
            self.assertIn(name, error.exception.stderr)
        self.sanitized(self.compose('config'))
        path = self.files / 'managed.json'
        saved = path.read_bytes()
        path.unlink()
        with self.assertRaises(subprocess.CalledProcessError):
            self.compose('run', '--rm', '-T', 'metric-api')
        path.write_text('invalid-' + self.credentials[2])
        path.chmod(0o444)
        with self.assertRaises(subprocess.CalledProcessError) as error:
            self.compose('run', '--rm', '-T', 'metric-api')
        self.assertEqual(error.exception.returncode, 1)
        self.sanitized(error.exception.stdout + error.exception.stderr)
        path.unlink()
        path.write_bytes(saved)
        path.chmod(0o444)
        with self.assertRaises(subprocess.CalledProcessError) as error:
            self.compose('run', '--rm', '-T', '-e', 'METRIC_MANAGED_CONFIG={}', 'metric-api')
        self.assertEqual(error.exception.returncode, 1)

    def check_runtime(self, identifier, expected):
        raw = docker('inspect', identifier)
        self.sanitized(raw)
        info = json.loads(raw)[0]
        self.assertEqual(info['Image'], expected)
        self.assertEqual(info['Config']['User'], '65532:65532')
        self.assertEqual(info['Path'], '/usr/local/bin/metric-server')
        host = info['HostConfig']
        self.assertTrue(host['ReadonlyRootfs'])
        self.assertFalse(host['Privileged'] or host['PortBindings'])
        self.assertIn('ALL', host['CapDrop'])
        self.assertIn('no-new-privileges:true', host['SecurityOpt'])
        self.assertEqual({mount['Destination'] for mount in info['Mounts']},
                         {'/run/secrets/' + path.name for path in self.files.iterdir()})
        self.assertTrue(all(not mount['RW'] for mount in info['Mounts']))
        for _ in range(60):
            self.sanitized(self.compose('logs', '--no-color'))
            if docker('inspect', '-f', '{{.State.Status}}', identifier) != 'running':
                self.fail('受管服务提前退出')
            try:
                self.metric('model', 'list')
                return
            except subprocess.CalledProcessError:
                time.sleep(0.5)
        self.fail('受管目录未就绪')

    def publish(self):
        draft = dict(self.fixture['metric_view'], expected_head=0, sources=[dict(id='stock', version=1)],
                     queries=[dict(name='regional', sql=self.fixture['query'])])
        self.assertEqual(self.metric('model', 'create', '--key', 'stock', '--request', '-', body=draft)['revision'], 1)
        release = dict(revision=1, expected_publication=0, expected_binding_version=7)
        result = self.metric('model', 'publish', self.model, '--key', 'first', '--request', '-', body=release)
        self.assertEqual(result['publication'], 1)

    def query(self):
        identifier = str(uuid.uuid4())
        request = dict(model=self.model, query_name='regional', publication=1)
        result = self.metric('model', 'query', '--id', identifier, '--request', '-', body=request)
        self.assertTrue(matches(self.expected, identifier, result))
        events = self.metric('audit', 'list')['events']
        self.assertTrue(any(event.get('query_id') == identifier and event['action'] == 'complete'
                            and event['outcome'] == 'success' and event['publication'] == 1 for event in events))
        return identifier

    def api(self, path, body=None, actor='tester', code=200):
        options = ['--data-binary', '@-', '-H', 'Content-Type: application/json'] if body else []
        response = docker('exec', '-i', self.client, 'curl', '-sS', '--cert', '/tmp/client.pem',
                          '--key', '/tmp/client.key', '--cacert', '/tmp/servers.pem', '-H', '@/tmp/' + actor,
                          '-w', '\n%{http_code}', *options, 'https://metric-api:8443/v1/assets/' + path,
                          body=json.dumps(body) if body else None)
        data, status = response.rsplit('\n', 1)
        self.assertEqual(int(status), code, data)
        return json.loads(data)

    def published_access(self):
        draft = dict(self.fixture['metric_view'], expected_head=1, sources=[dict(id='stock', version=1)],
                     queries=[dict(name='draft_only', sql=self.fixture['query'])])
        self.metric('model', 'save', self.model, '--key', 'draft', '--request', '-', body=draft)
        self.api('published', actor='runner', code=403)
        self.assertEqual(self.api('published', actor='browser')['models'], [dict(name=self.model, publication=1)])
        self.assertEqual(self.api('published?after=' + self.model)['models'], [])
        for actor in ('runner', 'browser', 'author'):
            self.assertFalse(self.api('session', actor=actor)['sql'])
            self.api('sql/' + str(uuid.uuid4()), dict(sql=self.fixture['query']), actor, 403)
            detail = self.api('published/' + self.model, actor=actor)
            self.assertEqual(detail['revision'], 1)
            if actor == 'author':
                self.assertEqual(detail['queries'][0]['sql'], self.fixture['query'])
                self.assertIn('stock', detail['measures'])
                self.assertNotIn('approved', detail['dimensions'])
            else:
                self.assertNotIn('dimensions', detail)
                self.assertEqual(detail['queries'], [dict(name='regional')])
        return self.api('queries/' + str(uuid.uuid4()), dict(model=self.model, query_name='regional'), 'runner')

    def dynamic_queries(self):
        pairs = 'select region,warehouse from inventory_metrics group by region,warehouse;'
        docker(*self.mysql, body="INSERT INTO readonly_lab.stock_detail VALUES (9,99,'2024-03-01',0,500,99.90)")
        first = self.metric('-c', pairs)
        self.assertCountEqual(first['rows'], [['1', '10'], ['1', '20']])
        self.assertEqual([column['name'] for column in first['schema']], ['region', 'warehouse'])
        self.assertEqual(self.api('queries/' + first['query_id'])['state'], 'success')
        summary = ('SELECT warehouse AS depot, MEASURE(stock) AS units, MEASURE(balance) AS amount, '
                   'MEASURE(locations) AS locations FROM inventory_metrics '
                   "WHERE snapshot_day >= DATE '2024-02-29' GROUP BY warehouse ORDER BY units DESC LIMIT 1")
        result = self.metric('-c', summary)
        self.assertEqual(result['rows'], [['10', '7', '7.10', '1']])
        self.assertEqual([column['type'] for column in result['schema']],
                         ['int64', 'int64', 'decimal(22,2)', 'int64'])
        totals = self.metric('-c', 'SELECT MEASURE(mean_balance) AS mean_amt, MEASURE(locations) AS sites '
                             'FROM inventory_metrics')
        self.assertEqual(totals['rows'], [['5.266667', '2']])
        self.assertEqual(totals['schema'][0]['type'], 'decimal(16,6)')
        empty = self.metric('-c', 'SELECT region FROM inventory_metrics WHERE warehouse < 0 GROUP BY region')
        self.assertEqual(empty['rows'], [])
        self.assertEqual(empty['schema'], first['schema'][:1])
        daily = self.metric('-c', 'SELECT snapshot_day, MEASURE(stock) AS units FROM inventory_metrics '
                            'GROUP BY snapshot_day HAVING MEASURE(stock) > 3 ORDER BY snapshot_day')
        self.assertEqual(daily['rows'], [['2024-02-29', '5'], ['2024-03-01', '7']])
        docker(*self.mysql, body="INSERT INTO readonly_lab.stock_detail VALUES (NULL,30,'2024-04-10',1,NULL,NULL)")
        nullable = self.metric('-c', 'SELECT region, MEASURE(balance) AS total FROM inventory_metrics '
                               'WHERE region IS NULL GROUP BY region')
        self.assertEqual(nullable['rows'], [[None, None]])

    def managed_sql_governance(self, sql, identifier):
        self.api('queries/' + identifier, dict(model=self.model, query_name='regional'), code=409)
        self.assertEqual(self.api('queries/' + identifier)['state'], 'success')
        shifted = dict(sql=sql.replace('2024-03-03', '2024-04-03'))
        self.assertEqual(self.api('sql/' + str(uuid.uuid4()), shifted)['rows'], [['14', '14.80']])
        for body, status, code, actor in [
            (dict(sql=sql, publication=1), 400, 'INVALID_REQUEST', 'tester'),
            (dict(sql=sql, dynamic_sql=True), 400, 'INVALID_REQUEST', 'fixed'),
            (dict(sql=sql + '; DELETE FROM t'), 400, 'INVALID_SQL', 'tester'),
            (dict(sql='SELECT approved FROM inventory_metrics'), 422, 'INVALID_QUERY', 'tester'),
            (shifted, 422, 'POLICY_BLOCKED', 'fixed'),
            (dict(sql='SELECT region, warehouse, MEASURE(stock) AS units, RANK() OVER (PARTITION BY region '
                      'ORDER BY MEASURE(stock) DESC NULLS LAST) AS place FROM inventory_metrics '
                      'GROUP BY region, warehouse ORDER BY region, place'), 422, 'POLICY_BLOCKED', 'tester'),
        ]:
            task = str(uuid.uuid4())
            self.assertEqual(self.api('sql/' + task, body, actor=actor, code=status)['error']['code'], code)
            if status == 422:
                self.assertEqual(self.api('queries/' + task, actor=actor)['state'], 'failed')
        audit = self.metric('audit', 'list')
        self.assertNotIn('CLOSING_SUM', json.dumps(audit))
        self.assertTrue(any(event.get('query_id') == identifier and event['action'] == 'complete'
                            for event in audit['events']))
        self.api(f'models/{self.model}/revoke', dict(publication=1, reason='incident'), code=202)
        self.assertEqual(self.api('published')['models'], [])
        self.api('sql/' + str(uuid.uuid4()), dict(sql=sql), code=403)

    def test_console_inventory(self):
        self.image, expected = self.build('console')
        self.prepare()
        self.addCleanup(self.compose, 'down')
        self.compose('up', '-d', '--no-build')
        self.check_runtime(self.compose('ps', '-aq', 'metric-api'), expected)
        self.publish()
        self.assertEqual(self.published_access()['rows'], [['1', '12', '12.60']])
        history = self.metric('model', 'history', self.model)
        sql = self.fixture['query'].replace('SELECT region, ', 'SELECT ').split(' GROUP BY')[0]
        self.open_terminal(['docker', 'exec', '-it', *self.flags, '-e', 'TERM=xterm', self.client,
                            'sh', '-ec', 'export METRIC_CATALOG_TOKEN=$(cat /tmp/token); exec /tmp/metric'],
                           os.environ)
        self.wait('metric>')
        self.send('\\d\r')
        self.wait('inventory_metrics')
        self.wait('metric>')
        self.send('select region,warehouse from inventory_metrics group by region,warehouse;\r')
        self.wait('2 行')
        self.wait('metric>')
        self.send('\\status\r')
        self.wait('success')
        self.wait('metric>')
        for line in ['\\run inventory_metrics.regional', sql + ';']:
            self.send(line + '\r')
            self.wait('12.60')
            self.wait('1 行')
            self.wait('metric>')
        self.send('\\q\r')
        self.finish(0)
        self.dynamic_queries()
        first = self.metric('-c', sql)
        self.assertEqual(first['rows'], [['12', '12.60']])
        self.assertNotIn('query_name', first)
        docker(*self.mysql, body="INSERT INTO readonly_lab.stock_detail VALUES (1,10,'2024-03-02',1,9,9.30)")
        second = self.metric('-c', sql)
        self.assertNotEqual(first['query_id'], second['query_id'])
        self.assertEqual(second['rows'], [['14', '14.80']])
        self.assertEqual(self.metric('model', 'history', self.model), history)
        self.managed_sql_governance(sql, first['query_id'])

    def test_lifecycle(self):
        previous = self.build('previous', '--build-arg', 'RUNTIME=' + PREVIOUS)
        current = self.build('current')
        self.assertNotEqual(previous[1], current[1])
        self.image = previous[0]
        self.prepare()
        self.addCleanup(self.compose, 'down')
        self.check_rejections()
        identifiers = set()
        for self.image, expected in [previous, current, current, previous]:
            self.compose('up', '-d', '--no-build', '--force-recreate')
            identifier = self.compose('ps', '-aq', 'metric-api')
            self.assertTrue(identifier)
            self.assertNotIn(identifier, identifiers)
            self.check_runtime(identifier, expected)
            if not identifiers:
                self.publish()
                history = self.metric('model', 'history', self.model)
                first = self.query()
            else:
                self.assertEqual(self.metric('model', 'history', self.model), history)
                self.assertEqual(self.metric('model', 'status', first)['state'], 'success')
                self.query()
            identifiers.add(identifier)
            self.compose('stop')
            self.assertEqual(docker('inspect', '-f', '{{.State.ExitCode}}', identifier), '0')
            self.sanitized(self.compose('logs', '--no-color'))
            print(self.image, expected, 'OK', flush=True)


if __name__ == '__main__':
    BIN = Path(sys.argv.pop(1)).resolve()
    unittest.main()
