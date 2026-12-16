"""用本机 Docker 和 Linux 二进制验证跨容器数据库连接。"""
import json
import os
from pathlib import Path
import secrets
import subprocess
import sys
import tempfile
import time
import unittest

from check_tls import certificates

ROOT = Path(__file__).resolve().parents[1]
IMAGE = 'apache/doris:all-in-one-4.1.3'


def docker(*args, body=None):
    return subprocess.run(['docker', *args], input=body, text=True, capture_output=True,
                          check=True, timeout=90).stdout.strip()


class DockerLab(unittest.TestCase):
    def setUp(self):
        endpoint = os.environ.get('DOCKER_HOST') or docker('context', 'inspect', '--format',
                                                           '{{.Endpoints.docker.Host}}')
        self.assertTrue(endpoint.startswith('unix://'), '需要本机 Docker')
        self.network = 'metric-' + secrets.token_hex(8)
        network = docker('network', 'create', '--internal', self.network)
        self.addCleanup(docker, 'network', 'rm', network)

    def container(self, *args):
        identifier = docker('run', '--pull=never', '-d', '--network', self.network, *args)
        self.addCleanup(docker, 'rm', '-fv', identifier)
        return identifier

    def postgres(self, sql):
        database = self.container('--network-alias', 'catalog-db', '--entrypoint', 'sh',
                                  'postgres:16-alpine', '-ec',
                                  'export POSTGRES_PASSWORD=$(cat /proc/sys/kernel/random/uuid); '
                                  'exec docker-entrypoint.sh postgres')
        for _ in range(60):
            try:
                docker('exec', database, 'pg_isready', '-h', '127.0.0.1', '-U', 'postgres')
                break
            except subprocess.CalledProcessError:
                time.sleep(1)
        else:
            self.fail('PostgreSQL 未就绪')
        docker('exec', '-i', database, 'psql', '-X', '-U', 'postgres', '-v', 'ON_ERROR_STOP=1', body=sql)

    def doris(self, sql):
        database = self.container('--network-alias', 'doris-fe', IMAGE)
        mysql = ['exec', '-i', database, 'mysql', '--no-defaults', '-h127.0.0.1', '-P9030', '-uroot', '-B']
        for _ in range(90):
            try:
                lines = docker(*mysql, body='SHOW BACKENDS').splitlines()
                if len(lines) == 2:
                    backend = dict(zip(lines[0].split('\t'), lines[1].split('\t')))
                    if backend['Alive'] == 'true' and float(backend['TotalCapacity'].split()[0]) > 0:
                        break
            except subprocess.CalledProcessError:
                pass
            time.sleep(2)
        else:
            self.fail('Doris 未就绪')
        docker(*mysql, body=sql)
        return mysql


class DatabaseNetwork(DockerLab):
    remote = False

    def setUp(self):
        super().setUp()
        sleeper = ['--entrypoint', '/bin/sleep', IMAGE, '900']
        self.service = self.container('--network-alias', 'metric-api', *sleeper)
        self.client = self.container(*sleeper) if self.remote else self.service
        docker('cp', str(BIN / 'metric-server'), f'{self.service}:/tmp/metric-server')
        docker('cp', str(BIN / 'metric'), f'{self.client}:/tmp/metric')
        self.client_flags = []
        self.server_flags = []
        if self.remote:
            with tempfile.TemporaryDirectory() as directory:
                server, client = certificates(Path(directory))
                for container, files, flags in [(self.service, server, self.server_flags),
                                                (self.client, client, self.client_flags)]:
                    for variable, path in files.items():
                        docker('cp', str(path), f'{container}:/tmp/{path.name}')
                        flags.extend(['-e', f'{variable}=/tmp/{path.name}'])
        self.key = secrets.token_hex(24)
        self.token = secrets.token_hex(24)
        self.fixture = json.loads((ROOT / 'crates/metric-doris/src/items.json').read_text())

    def start(self, mode, config):
        for name, value in [('config', json.dumps(config)), ('key', self.key), ('token', self.token)]:
            docker('exec', '-i', self.service, 'sh', '-ec', f'umask 077; cat >/tmp/{name}', body=value + '\n')
        prefix = 'METRIC_DORIS' if mode == 'query' else 'METRIC_CATALOG'
        options = '--mtls --bind 0.0.0.0:8080' if self.remote else ''
        docker('exec', '-d', *self.server_flags, self.service, 'sh', '-ec',
               f'export {prefix}_CONFIG=$(cat /tmp/config) {prefix}_PASSWORD_FILE=/tmp/key '
               'METRIC_QUERY_TOKEN=$(cat /tmp/token); '
               f'exec /tmp/metric-server --enable-{mode} --allow-private-databases {options}')
        if self.remote:
            docker('exec', '-i', self.client, 'sh', '-ec', 'umask 077; cat >/tmp/token', body=self.token)
            probe = ['--cacert', '/tmp/servers.pem', '--cert', '/tmp/client.pem', '--key', '/tmp/client.key',
                     'https://metric-api:8080/healthz']
            address = 'https://metric-api:8080'
        else:
            probe = ['http://127.0.0.1:8080/healthz']
            address = '127.0.0.1:8080'
        self.client_flags.extend(['-e', f'METRIC_CATALOG_ADDR={address}'])
        docker('exec', self.client, 'curl', '-fsS', '--retry-connrefused', '--retry', '5', *probe)

    def metric(self, *args, body=None):
        result = docker('exec', '-i', *self.client_flags, self.client, 'sh', '-ec',
                        'export METRIC_QUERY_TOKEN=$(cat /tmp/token) METRIC_CATALOG_TOKEN=$(cat /tmp/token); '
                        'exec /tmp/metric "$@"', 'metric', *args, body=json.dumps(body) if body else None)
        return json.loads(result)

    def test_private_catalog(self):
        schema = (ROOT / 'crates/metric-catalog/schema.sql').read_text()
        self.postgres(schema + f"""
                   CREATE ROLE service LOGIN PASSWORD '{self.key}';
                   GRANT USAGE ON SCHEMA metric TO service;
                   GRANT SELECT, INSERT ON ALL TABLES IN SCHEMA metric TO service;
               """)
        source = dict(workspace='shop', id='sales', version=1, table=self.fixture['catalog']['tables'][0])
        author = dict(workspace='shop', actor='author', token=self.token, write=True, sources=['sales'])
        connection = dict(host='catalog-db', port=5432, dbname='postgres', user='service')
        self.start('catalog', dict(database=connection, sources=[source], identities=[author]))
        with self.assertRaises(subprocess.CalledProcessError) as rejected:
            docker('exec', *self.client_flags, '-e', 'METRIC_CATALOG_TOKEN=' + 'b' * 32,
                   self.client, '/tmp/metric', 'model', 'list')
        self.assertEqual(rejected.exception.returncode, 2)
        self.assertEqual(json.loads(rejected.exception.stderr), {'error': {'code': 'UNAUTHORIZED'}})
        draft = dict(self.fixture['metric_view'], expected_head=0, sources=[dict(id='sales', version=1)], queries=[])
        created = self.metric('model', 'create', '--request', '-', '--key', 'create', body=draft)
        self.assertEqual(created['revision'], 1)
        self.assertEqual(self.metric('model', 'list'), {'models': [{'name': 'sales_metrics', 'head_revision': 1}]})

    def test_private_doris(self):
        self.doris(f"""
            CREATE DATABASE readonly_lab;
            USE readonly_lab;
            CREATE TABLE sales_detail (
                bucket BIGINT NULL, price BIGINT NULL, quantity BIGINT NULL,
                cost BIGINT NOT NULL, buyer BIGINT NULL, amount DECIMAL(12,3) NULL
            ) DUPLICATE KEY(bucket) DISTRIBUTED BY HASH(bucket) BUCKETS 1
              PROPERTIES ('replication_num'='1');
            INSERT INTO sales_detail VALUES (1,10,1,4,7,1.005),(1,20,2,9,7,2.006),
                (2,5,7,10,8,NULL),(NULL,-5,0,0,8,-1.005),(2,100,10,-1,9,100.000);
            CREATE USER 'metric_reader'@'%' IDENTIFIED BY '{self.key}';
            GRANT SELECT_PRIV ON readonly_lab.sales_detail TO 'metric_reader'@'%';
        """)
        columns = self.fixture['catalog']['tables'][0]['columns']
        source = dict(host='doris-fe', port=9030, table='sales_detail', grain=True,
                      columns={column['name']: True for column in columns},
                      max_rows=10, max_bytes=1024, timeout_secs=15)
        self.start('query', source)
        result = self.metric('query', '--source', 'local', '--request', '-', body=self.fixture)
        self.assertEqual(result['rows'], [['8.5000', '2.006', '2']])


class RemoteNetwork(DatabaseNetwork):
    remote = True


if __name__ == '__main__':
    BIN = Path(sys.argv.pop(1)).resolve()
    unittest.main()
