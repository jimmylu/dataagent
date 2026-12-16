"""用本地 Docker 和一次性数据库演练受管镜像升级与回退。"""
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
from check_tls import certificates
from managed_load import matches

DEPLOY = ROOT / 'deploy'
PREVIOUS = 'debian:bookworm-slim@sha256:e67eeead736ff7bbe258ef088bff683635c561b1fcfefad0806c1df4ab49ce0e'


class Delivery(DockerLab):
    def build(self, name, *options):
        image = f'{self.network}:{name}'
        subprocess.run(['docker', 'build', '--platform', 'linux/amd64', '--pull=false',
                        '-f', DEPLOY / 'Dockerfile', '-t', image, *options, BIN],
                       check=True, timeout=180)
        self.addCleanup(docker, 'image', 'rm', image)
        info = json.loads(docker('image', 'inspect', image))[0]
        self.assertEqual((info['Os'], info['Architecture']), ('linux', 'amd64'))
        self.assertEqual(info['Config']['User'], '65532:65532')
        self.assertEqual(info['Config']['Entrypoint'], ['/usr/local/bin/metric-server'])
        docker('run', '--pull=never', '--rm', '--network', 'none', '--entrypoint', 'sh', image,
               '-ec', 'test ! -e /run/secrets && ! command -v metric && ! command -v cargo')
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
        self.doris(ddl + f"\nCREATE USER 'metric_reader'@'%' IDENTIFIED BY '{reader}';"
                   "\nGRANT SELECT_PRIV ON readonly_lab.stock_detail TO 'metric_reader'@'%';")
        self.fixture = json.loads((ROOT / 'crates/metric-doris/src/models/inventory_snapshots.json').read_text())
        self.model = self.fixture['metric_view']['name']
        identity = dict(workspace='shop', actor='tester', token=token, write=True, sources=['stock'],
                        access=dict(models=[self.model], read=True, discover=True),
                        managed=dict(publish=True, execute=True, audit=True, recover=True))
        config = dict(database=dict(host='catalog-db', port=5432, user='metric_service', dbname='postgres'),
                      sources=[dict(workspace='shop', id='stock', version=1, table=self.fixture['catalog']['tables'][0])],
                      identities=[identity])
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
