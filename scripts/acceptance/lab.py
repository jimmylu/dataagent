"""本机可销毁 Docker 验收环境：一次性 PostgreSQL、Doris、受管服务、负载规格与恢复演练手册。

只管理带 metric.acceptance.project 标签的容器；项目名不得以 metric-lab 开头。
所有凭据都是本脚本生成的随机实验值，只写入 .artifacts 下权限 0600 的文件。
"""
import argparse
from datetime import date, datetime, timedelta
from decimal import Decimal, ROUND_HALF_UP
from http.client import HTTPConnection
import json
import os
from pathlib import Path
import re
import secrets
import shutil
import signal
import socket
import subprocess
import sys
import time
import uuid

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'scripts'))
from managed_load import matches  # noqa: E402

DORIS_IMAGE = 'apache/doris:all-in-one-4.1.3'
PG_IMAGE = 'postgres:16-alpine'
LABEL = 'metric.acceptance.project'
TABLES = {'store': 'store_sales_detail', 'period': 'period_sales_detail'}
COLUMNS = {
    'store': ('region BIGINT NULL', 'store_id BIGINT NULL', 'paid BIGINT NOT NULL', 'amount DECIMAL(12,2) NULL'),
    'period': ('ordered_at DATETIME(6) NULL', 'paid BIGINT NOT NULL', 'amount DECIMAL(12,2) NULL'),
}
READER = 'metric_reader'
# 角色全局备份去掉新集群里必然存在的 postgres 角色；其余角色改为幂等创建，便于在已有角色的集群上重放。
DUMP_GLOBALS = ("pg_dumpall -g | grep -v '^CREATE ROLE postgres;$' | "
                "sed \"s/^CREATE ROLE \\(.*\\);$/DO \\$\\$ BEGIN IF NOT EXISTS (SELECT FROM pg_roles "
                "WHERE rolname = '\\1') THEN CREATE ROLE \\1; END IF; END \\$\\$;/\" > /backup/globals.sql")
FIRST_DAY = date(2023, 2, 20)
DAYS = 385
GRANTS = """GRANT USAGE ON SCHEMA metric TO {role};
GRANT SELECT ON metric.revisions, metric.source_versions, metric.format TO {role};
GRANT INSERT ON metric.revisions, metric.source_versions TO {role};
GRANT SELECT, INSERT ON metric.bindings, metric.publications, metric.admissions,
  metric.completions, metric.events, metric.retirements TO {role};
GRANT SELECT ON metric.query_state TO {role};"""
SERVICES = {
    'store': dict(model='store_sales', view='store_metrics', source='store', role='metric_service',
                  database='metric_meta', template='store_sales.json', query='ranking_top'),
    'period': dict(model='period_sales', view='sales_metrics', source='period', role='metric_service_period',
                   database='metric_meta_period', template='period_sales.json', query='period_daily'),
}
ACTORS = {
    'tester': (True, dict(publish=True, rollback=True, execute=True, audit=True, recover=True,
                          revoke=True, sql=True, dynamic_sql=True)),
    'runner': (False, dict(execute=True, sql=True, dynamic_sql=True)),
    'ops': (False, dict(audit=True, recover=True, revoke=True, execute=True, cancel_others=True)),
}
CLASSES = [
    dict(name='single', weight=80, endpoint='store', kind='sql',
         request=dict(sql='SELECT MEASURE(gmv) AS sales FROM store_metrics')),
    dict(name='group', weight=15, endpoint='store', kind='sql',
         request=dict(sql='SELECT region, store_id, MEASURE(gmv) AS sales FROM store_metrics '
                         'WHERE store_id >= 100 AND store_id <= 109 GROUP BY region, store_id '
                         'ORDER BY region, store_id')),
    dict(name='ranking', weight=3, endpoint='store', kind='registered', query='ranking_top'),
    dict(name='yoy', weight=2, endpoint='period', kind='registered', query='period_daily'),
]


def state_dir(project):
    return ROOT / '.artifacts' / 'acceptance' / project


def check_project(project):
    if not re.fullmatch('[a-z0-9][a-z0-9-]{2,30}', project) or project.startswith('metric-lab'):
        raise SystemExit('项目名只能是小写字母数字与连字符，且不得以 metric-lab 开头')


def load(project):
    check_project(project)
    directory = state_dir(project)
    if not (directory / 'state.json').is_file():
        raise SystemExit(f'环境 {project} 不存在，先运行 up')
    state = json.loads((directory / 'state.json').read_text())
    secrets_path = directory / 'secrets.json'
    if secrets_path.stat().st_mode & 0o077:
        raise SystemExit('secrets.json 权限过宽')
    return state, json.loads(secrets_path.read_text())


def save(project, state, secret_values):
    directory = state_dir(project)
    directory.mkdir(parents=True, exist_ok=True)
    os.umask(0o077)
    (directory / 'state.json').write_text(json.dumps(state, indent=2, ensure_ascii=False))
    (directory / 'secrets.json').write_text(json.dumps(secret_values, indent=2))


def docker(*args, body=None, timeout=300, check=True):
    return subprocess.run(['docker', *args], input=body, text=True, capture_output=True,
                          timeout=timeout, check=check).stdout.strip()


def psql(state, sql, database='postgres'):
    return docker('exec', '-i', '-u', 'postgres', state['pg'], 'psql', '-XqAt', '-v', 'ON_ERROR_STOP=1',
                  '-d', database, body=sql)


def doris(state, sql, timeout=900):
    return docker('exec', '-i', state['doris'], 'mysql', '--no-defaults', '--local-infile=1', '-h127.0.0.1', '-P9030',
                  '-uroot', '-BN', body=sql, timeout=timeout)


def template(name):
    return json.loads((ROOT / 'crates/metric-doris/src/models' / SERVICES[name]['template']).read_text())


def api(port, token, method, path, body=None, key=None, timeout=180):
    connection = HTTPConnection('127.0.0.1', port, timeout=timeout)
    headers = {'Authorization': 'Bearer ' + token}
    if body is not None:
        headers['Content-Type'] = 'application/json'
    if key:
        headers['Idempotency-Key'] = key
    try:
        connection.request(method, '/v1/assets/' + path, json.dumps(body) if body is not None else None, headers)
        response = connection.getresponse()
        raw = response.read()
        try:
            result = json.loads(raw)
        except ValueError:
            result = {'raw': raw.decode('utf-8', 'replace')}
        return response.status, result
    finally:
        connection.close()


def token_for(secret_values, name, actor):
    if actor.startswith('previous-'):
        return secret_values['previous'][name][actor.removeprefix('previous-')]
    return secret_values['tokens'][name][actor]


def health(port, attempts=150):
    for _ in range(attempts):
        try:
            connection = HTTPConnection('127.0.0.1', port, timeout=2)
            connection.request('GET', '/healthz')
            if json.loads(connection.getresponse().read()) == {'status': 'ok'}:
                return
        except (OSError, ValueError):
            pass
        finally:
            connection.close()
        time.sleep(0.2)
    raise SystemExit(f'服务在 127.0.0.1:{port} 未就绪')


def require_ok(status, result, expected=(200, 201, 202)):
    if status not in expected:
        raise SystemExit(f'HTTP {status}: {json.dumps(result, ensure_ascii=False)[:400]}')


def require_port_free(port):
    with socket.socket() as probe:
        if probe.connect_ex(('127.0.0.1', port)) == 0:
            raise SystemExit(f'回环端口 {port} 已被占用')


def wait_postgres(state):
    for _ in range(90):
        try:
            docker('exec', '-u', 'postgres', state['pg'], 'pg_isready', '-h', '127.0.0.1')
            return
        except subprocess.CalledProcessError:
            time.sleep(1)
    raise SystemExit('PostgreSQL 未就绪')


def wait_doris(state, attempts=300):
    for _ in range(attempts):
        try:
            lines = docker('exec', '-i', state['doris'], 'mysql', '--no-defaults', '--local-infile=1', '-h127.0.0.1', '-P9030',
                           '-uroot', '-B', body='SHOW BACKENDS', timeout=30).splitlines()
            if len(lines) >= 2:
                backend = dict(zip(lines[0].split('\t'), lines[1].split('\t')))
                if backend['Alive'] == 'true' and float(backend['TotalCapacity'].split()[0]) > 0:
                    return
        except (subprocess.CalledProcessError, subprocess.TimeoutExpired, KeyError, ValueError):
            pass
        time.sleep(2)
    logs = docker('logs', '--tail', '30', state['doris'], check=False)
    raise SystemExit(f'Doris 未就绪；容器最近日志：\n{logs[-3000:]}')


def start_postgres(state, secret_values):
    # 新集群从时间线 1 的第 1 段重新写 WAL；旧集群留下的同名归档会让 archive_command 一直失败，必须先清空。
    docker('run', '--rm', '-v', f'{state["backup_volume"]}:/backup', '--entrypoint', 'sh', PG_IMAGE, '-ec',
           'rm -rf /backup/wal && mkdir -p /backup/wal && chown -R postgres:postgres /backup')
    docker('run', '-d', '--name', state['pg'], '--label', f'{LABEL}={state["project"]}',
           '--network', state['network'], '-p', f'127.0.0.1:{state["pg_port"]}:5432',
           '-v', f'{state["backup_volume"]}:/backup', '-v', f'{state["pgdata_volume"]}:/var/lib/postgresql/data',
           '-e', 'POSTGRES_PASSWORD=' + secret_values['pg_super'], PG_IMAGE,
           '-c', 'archive_mode=on', '-c', 'wal_level=replica',
           '-c', 'archive_command=test ! -f /backup/wal/%f && cp %p /backup/wal/%f')
    wait_postgres(state)


def start_doris(state):
    docker('run', '-d', '--name', state['doris'], '--label', f'{LABEL}={state["project"]}',
           '--network', state['network'], '-p', f'127.0.0.1:{state["doris_port"]}:9030',
           '-v', f'{state["backup_volume"]}:/backup', DORIS_IMAGE)
    wait_doris(state)


def table_ddl(name):
    """物理表必须与模型逻辑列完全一致：绑定核验按列名、类型、可空性逐列比较。"""
    columns = ',\n  '.join(COLUMNS[name])
    return (f'CREATE TABLE readonly_lab.{TABLES[name]} (\n  {columns}\n) DUPLICATE KEY({COLUMNS[name][0].split()[0]})\n'
            f'DISTRIBUTED BY HASH({COLUMNS[name][0].split()[0]}) BUCKETS 1\n'
            'PROPERTIES ("replication_num"="1")')


def init_doris(state, secret_values, rows):
    statements = ['CREATE DATABASE IF NOT EXISTS readonly_lab']
    for name in SERVICES:
        table = TABLES[name]
        statements.append(f'DROP TABLE IF EXISTS readonly_lab.{table}')
        statements.append(table_ddl(name))
        if name == 'store':
            select = (f"SELECT number % 50, number % 1000, IF(number % 10 = 0, 0, 1), "
                      f'CAST(number % 1000 AS DECIMAL(12,2)) + 0.25 FROM numbers("number"="{rows}")')
        else:
            select = (f"SELECT DATE_ADD('{FIRST_DAY.isoformat()} 12:00:00', INTERVAL (number % {DAYS}) DAY), "
                      f"IF(number % 10 = 0, 0, 1), CAST(number % 1000 AS DECIMAL(12,2)) + 0.25 "
                      f'FROM numbers("number"="{rows}")')
        statements.append(f'INSERT INTO readonly_lab.{table} {select}')
    statements.append(f"CREATE USER '{READER}'@'%' IDENTIFIED BY '{secret_values['reader']}'")
    statements.extend(f"GRANT SELECT_PRIV ON readonly_lab.{TABLES[name]} TO '{READER}'@'%'" for name in SERVICES)
    doris(state, ';\n'.join(statements) + ';')
    for name in SERVICES:
        count = int(doris(state, f'SELECT COUNT(*) FROM readonly_lab.{TABLES[name]}'))
        if count != rows:
            raise SystemExit(f'{TABLES[name]} 行数 {count} 与参数 {rows} 不符')


def init_catalog(state, secret_values):
    for name, service in SERVICES.items():
        psql(state, f"CREATE ROLE {service['role']} LOGIN PASSWORD '{secret_values['catalog'][name]}'")
        psql(state, f"CREATE DATABASE {service['database']}")
        schema = '\n'.join((ROOT / 'crates/metric-catalog' / f'{file}.sql').read_text()
                           for file in ('schema', 'managed', 'governance', 'upgrade-042'))
        psql(state, schema, service['database'])
        psql(state, GRANTS.format(role=service['role']), service['database'])


def catalog_config(state, secret_values, name):
    service = SERVICES[name]
    identities = [dict(workspace='shop', actor=actor, token=secret_values['tokens'][name][actor], write=write,
                       sources=[service['source']],
                       access=dict(models=[service['view']], read=True, discover=True), managed=managed)
                  for actor, (write, managed) in ACTORS.items()]
    return dict(database=dict(port=state['pg_port'], user=service['role'],
                              dbname=state['services'][name]['dbname']),
                sources=[dict(workspace='shop', id=service['source'], version=1,
                              table=template(name)['catalog']['tables'][0])],
                identities=identities)


def managed_config(state, name):
    service = SERVICES[name]
    columns = {column['name']: True for column in template(name)['catalog']['tables'][0]['columns']}
    reader = dict(model=service['model'], port=state['doris_port'], table=TABLES[name], grain=True, columns=columns,
                  max_rows=200, max_bytes=65536, timeout_secs=state['timeout_secs'])
    return dict(workspace='shop', source=service['source'], source_version=1, quota=state['quota'],
                bindings=[dict(version=7, reader=reader)])


def start_service(project, state, secret_values, name):
    service = SERVICES[name]
    port = state['services'][name]['port']
    binary = ROOT / 'target' / 'release' / 'metric-server'
    environment = {key: value for key, value in os.environ.items() if not key.startswith('METRIC_')}
    environment.update(METRIC_CATALOG_CONFIG=json.dumps(catalog_config(state, secret_values, name), separators=(',', ':')),
                       METRIC_MANAGED_CONFIG=json.dumps(managed_config(state, name), separators=(',', ':')),
                       METRIC_CATALOG_PASSWORD=secret_values['catalog'][name],
                       METRIC_DORIS_PASSWORD=secret_values['reader'])
    with (state_dir(project) / f'service-{name}.log').open('ab') as log:
        process = subprocess.Popen([str(binary), '--enable-catalog', '--enable-managed', '--bind', f'127.0.0.1:{port}'],
                                   env=environment, stdout=log, stderr=subprocess.STDOUT,
                                   start_new_session=True, cwd=state_dir(project))
    state['services'][name]['pid'] = process.pid
    health(port)
    return process.pid


def stop_service(project, state, name, force=False):
    service = state['services'][name]
    pid = service.get('pid')
    if not pid:
        return
    probe = subprocess.run(['ps', '-o', 'command=', '-p', str(pid)], capture_output=True, text=True)
    if 'metric-server' in probe.stdout and f'127.0.0.1:{service["port"]}' in probe.stdout:
        os.kill(pid, signal.SIGKILL if force else signal.SIGTERM)
        for _ in range(150):
            if subprocess.run(['ps', '-p', str(pid)], capture_output=True).returncode != 0:
                break
            time.sleep(0.2)
        else:
            os.kill(pid, signal.SIGKILL)
    service['pid'] = None
    save(project, state, load_secrets(project))


def kill_orphans(state):
    """按二进制路径与监听端口清理本环境遗留的服务进程；状态文件丢失 PID 时兜底。"""
    for service in state['services'].values():
        pattern = (f'{ROOT}/target/release/metric-server --enable-catalog --enable-managed '
                   f'--bind 127.0.0.1:{service["port"]}')
        probe = subprocess.run(['pgrep', '-f', pattern], capture_output=True, text=True)
        for pid in probe.stdout.split():
            try:
                os.kill(int(pid), signal.SIGKILL)
            except (OSError, ValueError):
                pass


def load_secrets(project):
    return json.loads((state_dir(project) / 'secrets.json').read_text())


def model_draft(name, head):
    service = SERVICES[name]
    return dict(name=service['view'], definition=template(name)['metric_view']['definition'], expected_head=head,
                sources=[dict(id=service['source'], version=1)],
                queries=[dict(name=service['query'], sql=template(name)['query'])])


def publish_model(state, secret_values, name):
    service = SERVICES[name]
    port, token = state['services'][name]['port'], secret_values['tokens'][name]['tester']
    status, result = api(port, token, 'POST', 'models', model_draft(name, 0), key='acceptance-create')
    require_ok(status, result, (201,))
    status, result = api(port, token, 'POST', f'models/{service["view"]}/publications',
                         dict(revision=1, expected_publication=0, expected_binding_version=7), key='acceptance-publish')
    require_ok(status, result, (201,))


def republish_model(state, secret_values, name):
    """撤销演练之后重新发布同一口径，供后续场景继续使用。"""
    service = SERVICES[name]
    port, token = state['services'][name]['port'], secret_values['tokens'][name]['tester']
    status, models = api(port, token, 'GET', 'models')
    require_ok(status, models)
    head = next(item['head_revision'] for item in models['models'] if item['name'] == service['view'])
    status, history = api(port, token, 'GET', f'models/{service["view"]}/publications')
    require_ok(status, history)
    current = max(item['publication'] for item in history['publications'])
    status, result = api(port, token, 'POST', f'models/{service["view"]}/revisions', model_draft(name, head),
                         key=f'acceptance-save-{head + 1}')
    require_ok(status, result, (201,))
    status, result = api(port, token, 'POST', f'models/{service["view"]}/publications',
                         dict(revision=head + 1, expected_publication=current, expected_binding_version=7),
                         key=f'acceptance-republish-{head + 1}')
    require_ok(status, result, (201,))


def column(name, kind, nullable=True):
    return dict(name=name, type=kind, nullable=nullable)


def expected_rows(state):
    """用独立 SQL 与 Python 计算期望值，不经过服务。"""
    table = f'readonly_lab.{TABLES["store"]}'
    period = f'readonly_lab.{TABLES["period"]}'
    single = doris(state, f'SELECT SUM(amount) FROM {table} WHERE paid = 1')
    group = [line.split('\t') for line in doris(state, f"""
        SELECT region, store_id, SUM(amount) FROM {table}
        WHERE paid = 1 AND store_id BETWEEN 100 AND 109 GROUP BY region, store_id ORDER BY region, store_id""").splitlines()]
    ranking = [line.split('\t') for line in doris(state, f"""
        SELECT region, store_id, sales, place FROM (
          SELECT region, store_id, SUM(amount) AS sales,
                 RANK() OVER (PARTITION BY region ORDER BY SUM(amount) DESC) AS place
          FROM {table} WHERE paid = 1 AND store_id < 90 GROUP BY region, store_id) AS ranked
        WHERE place <= 2 ORDER BY region, place""").splitlines()]
    daily = {}
    for line in doris(state, f"SELECT DATE(ordered_at), SUM(amount) FROM {period} WHERE paid = 1 "
                             'GROUP BY DATE(ordered_at)').splitlines():
        day, amount = line.split('\t')
        if amount != 'NULL':
            daily[date.fromisoformat(day)] = Decimal(amount)

    def money(value):
        return None if value is None else f'{value:.2f}'

    def ratio(value, base):
        if value is None or base is None or base == 0:
            return None
        return str(((value - base) / base).quantize(Decimal('0.000001'), rounding=ROUND_HALF_UP))

    yoy, day = [], date(2024, 2, 28)
    while day < date(2024, 3, 5):
        gmv, prior = daily.get(day), daily.get(day - timedelta(days=1))
        try:
            last_year = daily.get(day.replace(year=day.year - 1))
        except ValueError:
            last_year = daily.get(day.replace(year=day.year - 1, day=28))
        yoy.append([day.isoformat(), money(gmv), money(prior), money(last_year),
                    ratio(gmv, prior), ratio(gmv, last_year)])
        day += timedelta(days=1)
    return dict(single=[[single]], group=group, ranking=ranking, yoy=yoy)


def build_spec(state, secret_values, verify=True):
    rows = expected_rows(state)
    schemas = dict(
        single=[column('sales', 'decimal(22,2)')],
        group=[column('region', 'int64'), column('store_id', 'int64'), column('sales', 'decimal(22,2)')],
        ranking=[column('region', 'int64'), column('store_id', 'int64'), column('sales', 'decimal(22,2)'),
                 column('place', 'int64', False)],
        yoy=[column('business_day', 'date'), column('gmv', 'decimal(22,2)'), column('prior', 'decimal(22,2)'),
             column('last_year', 'decimal(22,2)'), column('pop', 'decimal(38,6)'), column('yoy', 'decimal(38,6)')])
    classes = []
    for item in CLASSES:
        service = SERVICES[item['endpoint']]
        request = item.get('request')
        if item['kind'] == 'registered':
            status, history = api(state['services'][item['endpoint']]['port'],
                                  secret_values['tokens'][item['endpoint']]['tester'], 'GET',
                                  f'models/{service["view"]}/publications')
            require_ok(status, history)
            current = max(entry['publication'] for entry in history['publications'])
            request = dict(model=service['view'], query_name=item['query'], publication=current)
        expected = dict(model=service['view'], schema=schemas[item['name']], rows=rows[item['name']])
        if item['kind'] == 'registered':
            expected['query_name'] = item['query']
        classes.append(dict(name=item['name'], weight=item['weight'], endpoint=item['endpoint'], kind=item['kind'],
                            request=request, expected=expected))
    spec = dict(name=f'{state["project"]}-1of10', endpoints={}, classes=classes)
    for item in classes:
        name = item['endpoint']
        spec['endpoints'][name] = dict(port=state['services'][name]['port'], token_env=f'METRIC_CATALOG_TOKEN_{name.upper()}')
    if verify:
        for item in classes:
            name = item['endpoint']
            identifier = str(uuid.uuid4())
            prefix = 'sql/' if item['kind'] == 'sql' else 'queries/'
            status, result = api(state['services'][name]['port'], secret_values['tokens'][name]['runner'], 'POST',
                                 prefix + identifier, item['request'])
            require_ok(status, result)
            versions = {key: result[key] for key in ('publication', 'revision', 'binding_version')}
            item['expected'].update(versions)
            if item['kind'] == 'registered':
                item['request']['publication'] = versions['publication']
            if not matches(item['expected'], identifier, result):
                raise SystemExit(f'查询类 {item["name"]} 的实际响应与独立期望不一致：'
                                 + json.dumps(result, ensure_ascii=False)[:600])
    return spec


def write_spec(project, state, secret_values, verify=True):
    spec = build_spec(state, secret_values, verify)
    (state_dir(project) / 'workload.json').write_text(json.dumps(spec, ensure_ascii=False, indent=1))
    return spec


def new_secrets():
    return dict(pg_super=secrets.token_hex(24), reader=secrets.token_hex(24),
                catalog={name: secrets.token_hex(24) for name in SERVICES},
                tokens={name: {actor: secrets.token_hex(32) for actor in ACTORS} for name in SERVICES},
                auditors={account: secrets.token_hex(16) for account in ('metric_auditor', 'metric_auditor2')},
                previous={name: {} for name in SERVICES})


def build_runbook(project, state):
    """生成五类恢复演练手册；命令只引用实验环境里的容器、端口与口令文件。"""
    directory = state_dir(project)
    py = f'{sys.executable} {Path(__file__).resolve()} --project {project}'
    table = f'readonly_lab.{TABLES["store"]}'
    mysql = 'mysql --no-defaults -h127.0.0.1 -P9030 -uroot -BN'
    backup_detail = f'{py} backup-detail'

    def psql(database):
        return f'psql -XqAt -v ON_ERROR_STOP=1 -d {database}'

    def shell_psql(database, sql, tail=''):
        return f"""{psql(database)} <<'SQL'{tail}
{sql}
SQL"""

    def step(identifier, phase, where, run, **extra):
        return dict(id=identifier, phase=phase, where=where, run=run, **extra)

    def query(service, actor, cls, uid):
        prefix = 'sql' if cls in ('single', 'group') else 'queries'
        return (f'{py} api --service {service} --as {actor} --method POST --path {prefix}/{uid} '
                f'--expect-class {cls}')

    def status(actor, uid):
        return f'{py} api --service store --as {actor} --method GET --path queries/{uid}'

    def count_events(database='metric_meta'):
        return shell_psql(database, 'SELECT count(*) FROM metric.events;')

    def count_rows():
        return f"{mysql} -e 'SELECT COUNT(*) FROM {table}'"

    def denied(account):
        return (f"MYSQL_PWD=$(cat /backup/{account}.pass) mysql --no-defaults -h127.0.0.1 -P9030 -u{account} -BN "
                f"-e 'SELECT COUNT(*) FROM {table}' 2>&1 | grep -q 'denied'")

    def allowed(account, rows):
        return (f"MYSQL_PWD=$(cat /backup/{account}.pass) mysql --no-defaults -h127.0.0.1 -P9030 -u{account} -BN "
                f"-e 'SELECT COUNT(*) FROM {table}' | grep -qx {rows}")

    def privilege(database, name, want):
        return shell_psql(database, f"SELECT has_table_privilege('metric_service','metric.{name}','INSERT');",
                          f' | grep -qx {want}')

    def clock(expression):
        return shell_psql('postgres', f"SET TIME ZONE 'UTC';\nSELECT to_char({expression}, "
                                      "'YYYY-MM-DD\"T\"HH24:MI:SS.US') || '+00';")

    grant_insert = shell_psql('metric_meta', 'GRANT INSERT ON metric.completions TO metric_service;')
    revoke_insert = shell_psql('metric_meta', 'REVOKE INSERT ON metric.completions FROM metric_service;')
    new_rows = f"INSERT INTO {table} SELECT 7, 5000 + number % 100, 1, 1.00 FROM numbers('number'='1000')"
    whole_machine = [
        step('backup_catalog', 'backup', 'pg',
             'pg_dump -Fc -f /backup/metric_meta.dump metric_meta && '
             f'pg_dump -Fc -f /backup/metric_meta_period.dump metric_meta_period && {DUMP_GLOBALS}'),
        step('backup_detail', 'backup', 'host', backup_detail),
        step('write_after_backup', 'write', 'host', query('store', 'runner', 'single', _uid_of('whole_machine'))),
        step('change_revoke', 'change', 'pg', revoke_insert),
        step('events_before_fault', 'mark', 'pg', count_events(), capture='events_before_fault'),
        step('fault', 'fault', 'host', f'{py} kill'),
        step('restore', 'restore', 'host', f'{py} restore --hold'),
        step('events_lost', 'compare', 'pg', '', name='备份后审计事件', expect_lost_min=1,
             source=dict(capture='events_before_fault'), restored=dict(run=count_events())),
        step('start_services', 'restore', 'host', f'{py} start-services'),
        step('verified_read', 'verify_read', 'host', query('store', 'runner', 'ranking', uuid.uuid4())),
        step('lost_query', 'verify', 'host', status('runner', _uid_of('whole_machine')) + ' --status 404'),
        step('revoke_resurrected', 'verify_change', 'pg', privilege('metric_meta', 'completions', 't')),
        step('reapply_revoke', 'reapply', 'pg', revoke_insert),
        step('service_blocked', 'verify_change', 'host',
             query('store', 'runner', 'single', uuid.uuid4()) + ' --status 503'),
        step('cleanup_grant', 'cleanup', 'pg', grant_insert),
        # 目录写入失败会把进程置为阻断：重启后待核查任务来自目录库，需按手册第 6 节用运维身份逐项恢复。
        step('cleanup_stop', 'cleanup', 'host', f'{py} stop-services --service store'),
        step('cleanup_start', 'cleanup', 'host', f'{py} start-services --service store'),
        step('cleanup_recover', 'cleanup', 'host', f'{py} recover-pending --service store'),
        step('cleanup_read', 'cleanup', 'host', query('store', 'runner', 'single', uuid.uuid4())),
    ]
    keys = [
        step('backup_keys', 'backup', 'host',
             f"sha256sum {directory}/secrets.json | cut -c1-16 && install -m 600 {directory}/secrets.json "
             f"{directory}/secrets.backup.json"),
        step('fault', 'fault', 'host', f'{py} rotate-keys'),
        step('old_token_rejected', 'verify_change', 'host',
             f'{py} api --service store --as previous-runner --method GET --path models --status 401'),
        step('verified_read', 'verify_read', 'host', query('store', 'runner', 'single', uuid.uuid4())),
        step('restore', 'restore', 'host', f'{py} restore-keys'),
        step('backup_token_read', 'verify', 'host', query('store', 'previous-runner', 'single', uuid.uuid4())),
        step('cleanup_rotate', 'cleanup', 'host', f'{py} rotate-keys'),
        step('cleanup_read', 'cleanup', 'host', query('store', 'runner', 'single', uuid.uuid4())),
    ]
    roles = [
        step('backup_roles', 'backup', 'pg',
             f'{DUMP_GLOBALS} && pg_dump -Fc -f /backup/metric_meta.dump metric_meta'),
        step('grants_at_backup', 'mark', 'pg',
             shell_psql('metric_meta', "SELECT count(*) FROM information_schema.role_table_grants "
                                       "WHERE grantee='metric_service';"), capture='grants_at_backup'),
        step('change_grant', 'change', 'pg',
             shell_psql('metric_meta', 'GRANT INSERT ON metric.format TO metric_service;')),
        step('change_revoke', 'change', 'pg', revoke_insert),
        step('fault', 'fault', 'host', f'{py} stop-services --service store'),
        step('fault_drop_owned', 'fault', 'pg', shell_psql('metric_meta', 'DROP OWNED BY metric_service;')),
        step('fault_drop_role', 'fault', 'pg', shell_psql('postgres', 'DROP ROLE metric_service;')),
        step('restore_globals', 'restore', 'pg',
             'psql -XqAt -v ON_ERROR_STOP=1 -d postgres -f /backup/globals.sql'),
        step('restore_database', 'restore', 'pg', shell_psql('postgres', 'CREATE DATABASE metric_roles;')),
        step('restore_dump', 'restore', 'pg', 'pg_restore --exit-on-error -d metric_roles /backup/metric_meta.dump'),
        step('restore_service', 'restore', 'host', f'{py} switch-database --service store --dbname metric_roles'),
        step('verified_read', 'verify_read', 'host', query('store', 'runner', 'single', uuid.uuid4())),
        step('grants_lost', 'compare', 'pg', '', name='表级授权条数', expect_equal=True,
             source=dict(capture='grants_at_backup'),
             restored=dict(run=shell_psql('metric_roles', "SELECT count(*) FROM information_schema.role_table_grants "
                                                        "WHERE grantee='metric_service';"))),
        step('revoke_resurrected', 'verify_change', 'pg', privilege('metric_roles', 'completions', 't')),
        step('grant_missing', 'verify_change', 'pg', privilege('metric_roles', 'format', 'f')),
        step('reapply', 'reapply', 'pg',
             shell_psql('metric_roles', 'REVOKE INSERT ON metric.completions FROM metric_service;\n'
                                        'GRANT INSERT ON metric.format TO metric_service;')),
        step('service_blocked', 'verify_change', 'host',
             query('store', 'runner', 'single', uuid.uuid4()) + ' --status 503'),
        step('cleanup_grant', 'cleanup', 'pg',
             shell_psql('metric_roles', 'GRANT INSERT ON metric.completions TO metric_service;')),
        step('cleanup_revoke_roles', 'cleanup', 'pg',
             shell_psql('metric_roles', 'REVOKE INSERT ON metric.format FROM metric_service;')),
        step('cleanup_grant_meta', 'cleanup', 'pg', grant_insert),
        step('cleanup_restore_meta', 'cleanup', 'pg',
             shell_psql('metric_meta', GRANTS.format(role='metric_service'))),
        step('cleanup_revoke_meta', 'cleanup', 'pg',
             shell_psql('metric_meta', 'REVOKE INSERT ON metric.format FROM metric_service;')),
        step('cleanup_switch', 'cleanup', 'host', f'{py} switch-database --service store --dbname metric_meta'),
        step('cleanup_recover', 'cleanup', 'host', f'{py} recover-pending --service store'),
        step('cleanup_read', 'cleanup', 'host', query('store', 'runner', 'single', uuid.uuid4())),
    ]
    pitr = [
        step('write_before_backup', 'write', 'host', query('store', 'runner', 'single', _uid_of('pitr_before'))),
        step('backup_base', 'backup', 'pg',
             'rm -rf /backup/base && pg_basebackup -D /backup/base -X stream -c fast -h /var/run/postgresql -U postgres'),
        step('events_at_target', 'mark', 'pg', count_events(), capture='events_at_target'),
        step('target_time', 'mark', 'pg', clock('clock_timestamp()'), capture='target_time'),
        step('settle', 'mark', 'host', 'sleep 2'),
        step('write_after_target', 'write', 'host', query('store', 'runner', 'single', _uid_of('pitr_after'))),
        step('change_revoke', 'change', 'host',
             f'{py} revoke --service store'),
        step('events_before_fault', 'mark', 'pg', count_events(), capture='events_before_fault'),
        step('fault_time', 'mark', 'pg', clock('clock_timestamp()'), capture='fault_time'),
        step('fault', 'fault', 'host', f'{py} stop-services'),
        step('fault_damage', 'fault', 'pg',
             shell_psql('metric_meta', 'TRUNCATE metric.completions, metric.events, metric.admissions CASCADE;')),
        # 切换 WAL 段后等归档落地再停库：真实环境由归档系统保证这一点，演练不能把归档进程的调度时序当成已归档。
        step('fault_switch_wal', 'fault', 'pg',
             """prev=$(psql -XqAt -c "SELECT coalesce(last_archived_wal, '') FROM pg_stat_archiver")
psql -XqAt -v ON_ERROR_STOP=1 -d metric_meta -c "SELECT pg_switch_wal()" >/dev/null
for attempt in $(seq 1 120); do
  cur=$(psql -XqAt -c "SELECT coalesce(last_archived_wal, '') FROM pg_stat_archiver")
  if [ -n "$cur" ] && [ "$cur" != "$prev" ]; then echo "$cur"; exit 0; fi
  sleep 1
done
echo "切换后的 WAL 段未在 120 秒内归档" >&2
exit 1"""),
        step('fault_stop_database', 'fault', 'pg', 'pg_ctl -D "$PGDATA" -m fast stop', expect_exit=[0, 137]),
        step('restore', 'restore', 'host', f'{py} pitr-restore --target-time {{{{target_time}}}}'),
        step('last_replay', 'mark', 'pg',
             shell_psql('metric_meta', "SELECT to_char(max(created_at), 'YYYY-MM-DD\"T\"HH24:MI:SS.US') || '+00' "
                                      'FROM metric.events;'), capture='last_replay'),
        step('events_at_target_kept', 'compare', 'pg', '', name='目标时间点审计事件', expect_equal=True,
             source=dict(capture='events_at_target'), restored=dict(run=count_events())),
        step('events_lost', 'compare', 'pg', '', name='目标时间点之后审计事件', expect_lost_min=1,
             source=dict(capture='events_before_fault'), restored=dict(run=count_events())),
        step('restore_service', 'restore', 'host', f'{py} start-services'),
        step('verified_read', 'verify_read', 'host', query('store', 'runner', 'single', uuid.uuid4())),
        step('before_target_kept', 'verify', 'host', status('runner', _uid_of('pitr_before')) + ' --state success'),
        step('after_target_lost', 'verify', 'host', status('runner', _uid_of('pitr_after')) + ' --status 404'),
        step('revoke_resurrected', 'verify_change', 'host', query('store', 'runner', 'ranking', uuid.uuid4())),
        step('reapply_revoke', 'reapply', 'host',
             f'{py} revoke --service store'),
        step('revoked_blocked', 'verify_change', 'host',
             query('store', 'runner', 'ranking', uuid.uuid4()) + ' --status 403,404'),
        step('cleanup', 'cleanup', 'host', f'{py} republish && {py} expected'),
        step('cleanup_read', 'cleanup', 'host', query('store', 'runner', 'single', uuid.uuid4())),
    ]
    detail = [
        step('prepare_auditor', 'prepare', 'doris',
             f"""{mysql} -e "DROP USER IF EXISTS 'metric_auditor'@'%'; DROP USER IF EXISTS 'metric_auditor2'@'%'; CREATE USER 'metric_auditor'@'%' IDENTIFIED BY '$(cat /backup/metric_auditor.pass)'; GRANT SELECT_PRIV ON {table} TO 'metric_auditor'@'%';" """),
        step('backup_detail', 'backup', 'host', backup_detail),
        step('rows_at_backup', 'mark', 'doris', count_rows(), capture='rows_at_backup'),
        step('write_after_backup', 'write', 'doris', f"""{mysql} -e "{new_rows}" """),
        step('change_revoke', 'change', 'doris',
             f"""{mysql} -e "REVOKE SELECT_PRIV ON {table} FROM 'metric_auditor'@'%'" """),
        step('change_grant', 'change', 'doris',
             f"""{mysql} -e "CREATE USER 'metric_auditor2'@'%' IDENTIFIED BY '$(cat /backup/metric_auditor2.pass)'; GRANT SELECT_PRIV ON {table} TO 'metric_auditor2'@'%';" """),
        step('rows_before_fault', 'mark', 'doris', count_rows(), capture='rows_before_fault'),
        step('fault', 'fault', 'doris', f"{mysql} -e 'DROP TABLE {table}'"),
        step('restore', 'restore', 'host', f'{py} restore-detail --table store'),
        step('checksum', 'verify', 'doris',
             f"{mysql} -e 'SELECT COUNT(*), SUM(amount) FROM {table}' | diff - /backup/detail.sha"),
        step('rows_lost', 'compare', 'doris', '', name='备份后新增明细行', expect_lost=1000,
             source=dict(capture='rows_before_fault'), restored=dict(run=count_rows())),
        step('verified_read', 'verify_read', 'host', query('store', 'runner', 'single', uuid.uuid4())),
        step('revoke_kept', 'verify_change', 'doris', denied('metric_auditor')),
        # Doris 的账号与授权是集群级的，不随表备份恢复：备份后的撤销与授权都保持原状，无需重新施加。
        step('grant_kept', 'verify_change', 'doris', allowed('metric_auditor2', '{{rows_at_backup}}')),
        step('cleanup', 'cleanup', 'doris',
             f"""{mysql} -e "{new_rows}; DROP USER 'metric_auditor'@'%'; DROP USER 'metric_auditor2'@'%'" """),
        step('cleanup_expected', 'cleanup', 'host', f'{py} expected'),
    ]
    scenarios = [
        dict(id='whole_machine', title='整机恢复（服务、目录库、Doris）', target='whole_machine',
             rpo=[dict(name='目录库', backup='backup_catalog', limit='catalog_seconds'),
                  dict(name='明细', backup='backup_detail', limit='detail_seconds')], steps=whole_machine),
        dict(id='keys', title='密钥恢复与轮换', target='keys', change_in_fault=True,
             rpo=[dict(name='密钥', fixed=0, limit='rpo_seconds')], steps=keys),
        dict(id='roles', title='角色与权限恢复', target='roles',
             rpo=[dict(name='目录库', backup='backup_roles', limit='rpo_seconds')], steps=roles),
        dict(id='pitr', title='目录库时间点恢复', target='pitr', fault_clock='fault_time',
             rpo=[dict(name='目录库 WAL', replay='last_replay', limit='rpo_seconds')], steps=pitr),
        dict(id='detail', title='明细恢复（Doris）', target='detail',
             rpo=[dict(name='明细', backup='backup_detail', limit='rpo_seconds')], steps=detail),
    ]
    return dict(name=f'{project}-1of10', environment='本机可销毁 Docker 验收环境（受控网络，实验凭据）',
                disposable=True, where=dict(host=[], pg=['docker', 'exec', '-i', '-u', 'postgres', state['pg']],
                                            doris=['docker', 'exec', '-i', state['doris']]),
                scenarios=scenarios)


_UIDS = {}


def _uid_of(identifier):
    """同一场景里引用先前步骤提交的查询 ID。"""
    return _UIDS.setdefault(identifier, str(uuid.uuid4()))


def write_env(project, secret_values):
    lines = [f'export METRIC_CATALOG_TOKEN_{name.upper()}={secret_values["tokens"][name]["runner"]}' for name in SERVICES]
    (state_dir(project) / 'lab.env').write_text('\n'.join(lines) + '\n')


def up(args):
    check_project(args.project)
    if (state_dir(args.project) / 'state.json').is_file():
        raise SystemExit('环境已存在；先运行 down')
    binary = ROOT / 'target' / 'release' / 'metric-server'
    if not binary.is_file():
        raise SystemExit('缺少 target/release/metric-server，先执行 cargo build --release --locked')
    if not 1 <= args.quota <= 2:
        raise SystemExit('受管配额必须在 1 到 2 之间：服务端把超过上限的配额视为配置错误，服务无法启动')
    ports = dict(api=args.api_port, period=args.period_port, pg=args.pg_port, doris=args.doris_port)
    kill_orphans(dict(services={name: dict(port=ports['api' if name == 'store' else 'period']) for name in SERVICES}))
    for port in ports.values():
        require_port_free(port)
    state = dict(project=args.project, rows=args.rows, quota=args.quota, timeout_secs=args.timeout_secs,
                 network=f'{args.project}-net', pg=f'{args.project}-pg', doris=f'{args.project}-doris',
                 backup_volume=f'{args.project}-backup', pgdata_volume=f'{args.project}-pgdata',
                 api_port=ports['api'], period_port=ports['period'], pg_port=ports['pg'], doris_port=ports['doris'],
                 services={name: dict(port=ports['api' if name == 'store' else 'period'],
                                      dbname=SERVICES[name]['database'], pid=None) for name in SERVICES})
    secret_values = new_secrets()
    os.umask(0o077)
    docker('network', 'create', state['network'])
    save(args.project, state, secret_values)
    try:
        start_postgres(state, secret_values)
        start_doris(state)
        init_doris(state, secret_values, args.rows)
        init_catalog(state, secret_values)
        for name in SERVICES:
            start_service(args.project, state, secret_values, name)
            publish_model(state, secret_values, name)
        spec = write_spec(args.project, state, secret_values)
        for account, value in secret_values['auditors'].items():
            docker('exec', '-i', state['doris'], 'sh', '-ec', f'umask 077; cat >/backup/{account}.pass', body=value)
        (state_dir(args.project) / 'runbook.json').write_text(
            json.dumps(build_runbook(args.project, state), ensure_ascii=False, indent=1))
    except BaseException:
        stop_all(args.project, state, keep_state=True)
        raise
    save(args.project, state, secret_values)
    write_env(args.project, secret_values)
    print(json.dumps(dict(project=args.project, rows=args.rows, services={name: item['port'] for name, item in state['services'].items()},
                          pg_port=args.pg_port, doris_port=args.doris_port, workload=str(state_dir(args.project) / 'workload.json'),
                          classes=[dict(name=item['name'], weight=item['weight'], rows=len(item['expected']['rows']))
                                   for item in spec['classes']]), ensure_ascii=False))


def stop_all(project, state, keep_state=False):
    kill_orphans(state)
    for name in state['services']:
        try:
            stop_service(project, state, name, force=True)
        except (OSError, SystemExit):
            pass
    listing = docker('ps', '-aq', '--filter', f'label={LABEL}={project}')
    containers = [item for item in listing.splitlines() if item]
    for container in containers:
        name = docker('inspect', '-f', '{{.Name}}', container).lstrip('/')
        if name in (state['pg'], state['doris']):
            docker('rm', '-fv', container)
    docker('network', 'rm', state['network'], check=False)
    if not keep_state:
        for volume in (state['pgdata_volume'], state['backup_volume']):
            docker('volume', 'rm', volume, check=False)


def down(args):
    state, _ = load(args.project)
    stop_all(args.project, state)
    if args.purge:
        shutil.rmtree(state_dir(args.project), ignore_errors=True)
    print(json.dumps(dict(project=args.project, removed=True, purged=args.purge)))


def status(args):
    state, _ = load(args.project)
    report = dict(project=args.project, containers={}, services={})
    for key in ('pg', 'doris'):
        report['containers'][key] = docker('inspect', '-f', '{{.State.Status}}', state[key], check=False) or 'missing'
    for name, service in state['services'].items():
        alive = bool(service['pid']) and subprocess.run(
            ['ps', '-p', str(service['pid'])], capture_output=True).returncode == 0
        report['services'][name] = dict(port=service['port'], pid=service['pid'], running=alive, dbname=service['dbname'])
    print(json.dumps(report, ensure_ascii=False))


def free_kib(container, path):
    probe = docker('exec', container, 'df', '-k', path, check=False).splitlines()
    return int(probe[-1].split()[3]) if len(probe) > 1 else None


def rss_kib(pid):
    probe = subprocess.run(['ps', '-o', 'rss=', '-p', str(pid)], capture_output=True, text=True)
    return int(probe.stdout.strip()) if probe.returncode == 0 and probe.stdout.strip() else None


def sample(args):
    state, _ = load(args.project)
    databases = [service['database'] for service in SERVICES.values()]
    values = {'pg_connections': int(psql(state, 'SELECT count(*) FROM pg_stat_activity WHERE datname IN ('
                                         + ','.join(repr(name) for name in databases) + ')'))}
    for table in ('events', 'completions', 'admissions'):
        values[f'audit_{table}'] = sum(int(psql(state, f'SELECT count(*) FROM metric.{table}', name) or 0)
                                       for name in databases)
    sizes = psql(state, 'SELECT sum(pg_database_size(datname)) FROM pg_database WHERE datname IN ('
                        + ','.join(repr(name) for name in databases) + ')')
    values['pg_database_bytes'] = int(sizes or 0)
    values['pg_free_kib'] = free_kib(state['pg'], '/var/lib/postgresql/data')
    values['backup_free_kib'] = free_kib(state['pg'], '/backup')
    for name, service in state['services'].items():
        if service['pid']:
            values[f'rss_kib_{service["pid"]}'] = rss_kib(service['pid'])
    print(json.dumps(values))


def call_api(args):
    state, secret_values = load(args.project)
    token = token_for(secret_values, args.service, args.actor)
    body = json.loads(args.body) if args.body else None
    item = None
    if args.expect_class:
        spec = json.loads((state_dir(args.project) / 'workload.json').read_text())
        item = next(entry for entry in spec['classes'] if entry['name'] == args.expect_class)
        if args.method == 'POST' and body is None:
            body = item['request']
    status, result = api(state['services'][args.service]['port'], token, args.method, args.path, body, args.key)
    expected = {int(code) for code in args.status.split(',')}
    problems = []
    if status not in expected:
        problems.append(f'状态码 {status} 不在 {sorted(expected)}')
    elif item is not None and status < 400 and not matches(item['expected'], args.path.rsplit('/', 1)[-1], result):
        problems.append('响应与期望不符')
    if args.state and result.get('state') != args.state:
        problems.append(f'任务状态 {result.get("state")} 不是 {args.state}')
    for expression in args.expect or []:
        path, _, literal = expression.partition('=')
        value = result
        for part in path.split('.'):
            value = value.get(part) if isinstance(value, dict) else None
        if value != json.loads(literal):
            problems.append(f'{path} 不是 {literal}')
    print(json.dumps(dict(status=status, body=result, problems=problems), ensure_ascii=False))
    return 1 if problems else 0


def expected(args):
    state, secret_values = load(args.project)
    spec = write_spec(args.project, state, secret_values, verify=not args.no_verify)
    print(json.dumps(dict(workload=str(state_dir(args.project) / 'workload.json'),
                          classes=[dict(name=item['name'], publication=item['expected']['publication'],
                                       revision=item['expected']['revision']) for item in spec['classes']])))


def switch_database(args):
    state, secret_values = load(args.project)
    stop_service(args.project, state, args.service)
    state['services'][args.service]['dbname'] = args.dbname
    save(args.project, state, secret_values)
    start_service(args.project, state, secret_values, args.service)
    save(args.project, state, secret_values)
    print(json.dumps(dict(service=args.service, dbname=args.dbname, pid=state['services'][args.service]['pid'])))


def services(args, running):
    state, secret_values = load(args.project)
    for name in ([args.service] if args.service else list(SERVICES)):
        if running:
            start_service(args.project, state, secret_values, name)
        else:
            stop_service(args.project, state, name, force=args.force)
    save(args.project, state, secret_values)
    print(json.dumps(dict(running=running, services={name: state['services'][name]['pid'] for name in SERVICES})))


def rotate_keys(args):
    """轮换目录库口令、Doris 只读口令与全部令牌；旧令牌保留在 previous 供演练核对。"""
    state, secret_values = load(args.project)
    for name in SERVICES:
        stop_service(args.project, state, name)
    old = secret_values
    fresh = dict(pg_super=old['pg_super'], reader=secrets.token_hex(24),
                 catalog={name: secrets.token_hex(24) for name in SERVICES},
                 tokens={name: {actor: secrets.token_hex(32) for actor in ACTORS} for name in SERVICES},
                 auditors=old['auditors'], previous={name: old['tokens'][name] for name in SERVICES})
    shutil.copyfile(state_dir(args.project) / 'secrets.json', state_dir(args.project) / 'secrets.backup.json')
    psql(state, ''.join(f"ALTER ROLE {SERVICES[name]['role']} PASSWORD '{fresh['catalog'][name]}';" for name in SERVICES))
    doris(state, f"ALTER USER '{READER}'@'%' IDENTIFIED BY '{fresh['reader']}';")
    write_env(args.project, fresh)
    save(args.project, state, fresh)
    for name in SERVICES:
        start_service(args.project, state, secret_values=fresh, name=name)
    save(args.project, state, fresh)
    print(json.dumps(dict(rotated=list(SERVICES), services={name: state['services'][name]['pid'] for name in SERVICES})))


def restore_keys(args):
    """从备份的密钥材料恢复：把口令改回备份值并用备份配置重启。"""
    state, current = load(args.project)
    backup = json.loads((state_dir(args.project) / 'secrets.backup.json').read_text())
    for name in SERVICES:
        stop_service(args.project, state, name)
    psql(state, ''.join(f"ALTER ROLE {SERVICES[name]['role']} PASSWORD '{backup['catalog'][name]}';" for name in SERVICES))
    doris(state, f"ALTER USER '{READER}'@'%' IDENTIFIED BY '{backup['reader']}';")
    restored = dict(backup, previous=current['previous'], auditors=current['auditors'])
    write_env(args.project, restored)
    save(args.project, state, restored)
    for name in SERVICES:
        start_service(args.project, state, secret_values=restored, name=name)
    save(args.project, state, restored)
    print(json.dumps(dict(restored=list(SERVICES), services={name: state['services'][name]['pid'] for name in SERVICES})))


def kill(args):
    """整机故障：强杀服务进程并删除数据库容器与数据卷，只保留备份卷。"""
    state, _ = load(args.project)
    for name in state['services']:
        stop_service(args.project, state, name, force=True)
    for key in ('pg', 'doris'):
        name = docker('inspect', '-f', '{{.Name}}', state[key], check=False).lstrip('/')
        if name == state[key]:
            docker('rm', '-fv', state[key])
    docker('network', 'rm', state['network'], check=False)
    docker('volume', 'rm', state['pgdata_volume'], check=False)
    print(json.dumps(dict(killed=['services', state['pg'], state['doris'], state['pgdata_volume']],
                          kept=state['backup_volume'])))


def detail_chunks(state, name, chunk_rows):
    """按首列取值范围切分明细表，返回 (列名, 类型, 条件列表)。"""
    table = TABLES[name]
    key, kind = COLUMNS[name][0].split()[0], COLUMNS[name][0].split()[1]
    low, high, total = doris(state, f'SELECT MIN(`{key}`), MAX(`{key}`), COUNT(*) FROM readonly_lab.{table}').split('\t')
    count = max(1, -(-int(total) // chunk_rows))
    numeric = kind.startswith(('BIGINT', 'INT', 'DECIMAL'))
    if numeric:
        low, high = int(low), int(high)
        step = max(1, -(-(high - low + 1) // count))
        edges = [low + index * step for index in range(count)]
        return key, numeric, [f'`{key}` >= {edges[index]}' + (f' AND `{key}` < {edges[index + 1]}'
                                                            if index + 1 < count else f' AND `{key}` <= {high}')
                              for index in range(count)]
    # DATETIME 输出带微秒后缀；比较字面量去掉后缀即可，边界按秒取整。
    low = datetime.fromisoformat(low.split('.')[0])
    high = datetime.fromisoformat(high.split('.')[0])
    step = max(1, -(-int((high - low).total_seconds()) // count))
    edges = [low + timedelta(seconds=index * step) for index in range(count)]
    stamp = lambda value: f"'{value:%Y-%m-%d %H:%M:%S}'"  # noqa: E731
    return key, numeric, [f'`{key}` >= {stamp(edges[index])}' + (f' AND `{key}` < {stamp(edges[index + 1])}'
                                                                if index + 1 < count else f' AND `{key}` <= {stamp(high)}')
                          for index in range(count)]


def backup_detail(args):
    """把明细表按首列范围分块导出为 TSV 写入备份卷，并记录行数与金额校验。

    整表一次导出在内存紧张的机器上会被 Doris 的系统内存检查拒绝；分块并重试后结果与整表导出逐行一致。
    """
    state, _ = load(args.project)
    directory = state_dir(args.project)
    report = {}
    for name in SERVICES:
        table = TABLES[name]
        _, _, conditions = detail_chunks(state, name, args.chunk_rows)
        target = directory / f'{table}.tsv'
        exported = 0
        with target.open('wb') as handle:
            for condition in conditions:
                sql = f'SELECT * FROM readonly_lab.{table} WHERE {condition}'
                for attempt in range(args.attempts):
                    result = subprocess.run(
                        ['docker', 'exec', state['doris'], 'mysql', '--no-defaults', '--quick', '-h127.0.0.1',
                         '-P9030', '-uroot', '-BN', '-e', sql], capture_output=True, timeout=1800)
                    if result.returncode == 0:
                        handle.write(result.stdout)
                        exported += len(result.stdout.splitlines())
                        break
                    if attempt + 1 == args.attempts:
                        raise SystemExit(f'{table} 分块导出失败（{condition}）：{result.stderr.decode()[-400:]}')
                    time.sleep(10)
        total = int(doris(state, f'SELECT COUNT(*) FROM readonly_lab.{table}'))
        if exported != total:
            raise SystemExit(f'{table} 导出行数 {exported} 与表行数 {total} 不符')
        docker('cp', str(target), f'{state["doris"]}:/backup/{table}.tsv')
        target.unlink()
        report[table] = dict(chunks=len(conditions), rows=exported)
    checksum = doris(state, f'SELECT COUNT(*), SUM(amount) FROM readonly_lab.{TABLES["store"]}')
    docker('exec', state['doris'], 'sh', '-c', 'printf "%s\\n" "$1" > /backup/detail.sha', 'sh', checksum)
    print(json.dumps(report))


def restore_detail(args):
    """从 /backup/<表>.tsv 重建明细表并恢复服务账号的只读授权；--table 只恢复一张表。"""
    state, secret_values = load(args.project)
    names = [args.table] if getattr(args, 'table', None) else list(SERVICES)
    statements = ['CREATE DATABASE IF NOT EXISTS readonly_lab',
                  f"CREATE USER IF NOT EXISTS '{READER}'@'%' IDENTIFIED BY '{secret_values['reader']}'"]
    for name in names:
        table = TABLES[name]
        statements.append(f'DROP TABLE IF EXISTS readonly_lab.{table}')
        statements.append(table_ddl(name))
        statements.append(f"LOAD DATA LOCAL INFILE '/backup/{table}.tsv' INTO TABLE readonly_lab.{table} "
                          "COLUMNS TERMINATED BY '\\t' LINES TERMINATED BY '\\n'")
    statements.extend(f"GRANT SELECT_PRIV ON readonly_lab.{TABLES[name]} TO '{READER}'@'%'" for name in names)
    doris(state, ';\n'.join(statements) + ';')
    print(json.dumps({TABLES[name]: int(doris(state, f'SELECT COUNT(*) FROM readonly_lab.{TABLES[name]}'))
                      for name in names}))


def restore(args):
    """整机恢复：用备份卷在新容器里重建目录库与明细，再启动服务。"""
    state, secret_values = load(args.project)
    # 不存在的网络 inspect 会输出空数组而不是报错，需要一并判断。
    if docker('network', 'inspect', state['network'], check=False) in ('', '[]'):
        docker('network', 'create', state['network'])
    # 恢复可重入：清掉上次中断留下的同名容器与数据目录，备份卷不动。
    for key in ('pg', 'doris'):
        if docker('inspect', '-f', '{{.Name}}', state[key], check=False).lstrip('/') == state[key]:
            docker('rm', '-fv', state[key])
    docker('volume', 'rm', state['pgdata_volume'], check=False)
    start_postgres(state, secret_values)
    start_doris(state)
    existing = set(psql(state, 'SELECT datname FROM pg_database').splitlines())
    for name in SERVICES:
        if SERVICES[name]['database'] not in existing:
            psql(state, f"CREATE DATABASE {SERVICES[name]['database']}")
    # 备份步骤已去掉新集群里必然存在的 postgres 角色，这里直接导入。
    psql(state, '\\i /backup/globals.sql')
    for name, service in SERVICES.items():
        psql(state, f"ALTER ROLE {service['role']} PASSWORD '{secret_values['catalog'][name]}'")
        docker('exec', '-i', '-u', 'postgres', state['pg'], 'pg_restore', '--exit-on-error', '-d',
               service['database'], f'/backup/{service["database"]}.dump')
    restore_detail(args)
    if not args.hold:
        for name in SERVICES:
            start_service(args.project, state, secret_values, name)
    save(args.project, state, secret_values)
    print(json.dumps(dict(restored=True, services={name: state['services'][name]['pid'] for name in SERVICES})))


def pitr_restore(args):
    '''目录库时间点恢复：保留损坏的数据目录，把基础备份放回原位并按目标时间前滚。'''
    state, _ = load(args.project)
    if docker('inspect', '-f', '{{.State.Running}}', state['pg'], check=False) == 'true':
        raise SystemExit('PostgreSQL 仍在运行，先停库')
    script = ('set -e; rm -rf /backup/damaged; mkdir -p /backup/damaged; mv /data/* /backup/damaged/; '
              'cp -a /backup/base/. /data/; chmod 700 /data; '
              "printf \"restore_command = 'cp /backup/wal/%%f %%p'\\nrecovery_target_time = '%s'"
              "\\nrecovery_target_action = 'promote'\\n\" " + repr(args.target_time)
              + ' >> /data/postgresql.auto.conf; touch /data/recovery.signal')
    docker('run', '--rm', '-v', f'{state["pgdata_volume"]}:/data', '-v', f'{state["backup_volume"]}:/backup',
           '--entrypoint', 'sh', PG_IMAGE, '-ec', script)
    docker('start', state['pg'])
    for _ in range(180):
        # 恢复失败时容器会直接退出；立刻报出日志尾部，而不是空等超时。
        if docker('inspect', '-f', '{{.State.Running}}', state['pg'], check=False) != 'true':
            logs = subprocess.run(['docker', 'logs', '--tail', '8', state['pg']], capture_output=True, text=True)
            raise SystemExit('PostgreSQL 恢复时退出：' + (logs.stderr or logs.stdout)[-600:])
        probe = docker('exec', '-u', 'postgres', state['pg'], 'psql', '-XqAt', '-c', 'SELECT pg_is_in_recovery()',
                       check=False)
        if probe.strip() == 'f':
            print(json.dumps(dict(restored=True, target_time=args.target_time)))
            return
        time.sleep(1)
    raise SystemExit('时间点恢复未在限定时间内完成')


def revoke(args):
    """撤销某个服务当前生效的发布（演练用）；成功返回 202，否则非零退出。"""
    state, secret_values = load(args.project)
    service = SERVICES[args.service]
    port, tokens = state['services'][args.service]['port'], secret_values['tokens'][args.service]
    # 发布历史只对发布身份可读；撤销用运维身份。
    status, history = api(port, tokens['tester'], 'GET', f'models/{service["view"]}/publications')
    require_ok(status, history)
    current = max(item['publication'] for item in history['publications'])
    status, result = api(port, tokens['ops'], 'POST', f'models/{service["view"]}/revoke',
                         dict(publication=current, reason='incident'))
    print(json.dumps(dict(status=status, publication=current, body=result), ensure_ascii=False))
    return 0 if status == 202 else 1


def recover_pending(args):
    """用运维身份逐项恢复待核查任务，并核对运行态回到未阻断。"""
    state, secret_values = load(args.project)
    port, token = state['services'][args.service]['port'], secret_values['tokens'][args.service]['ops']
    status, report = api(port, token, 'GET', 'audit')
    require_ok(status, report)
    recovered = []
    for identifier in report['runtime']['pending_review']:
        status, result = api(port, token, 'POST', f'queries/{identifier}/recover', dict(reason='verified_stopped'))
        require_ok(status, result, (200, 202, 204))
        recovered.append(identifier)
    status, report = api(port, token, 'GET', 'audit')
    require_ok(status, report)
    runtime = report['runtime']
    print(json.dumps(dict(recovered=recovered, runtime=runtime), ensure_ascii=False))
    return 0 if not runtime['blocked'] and not runtime['pending_review'] else 1


def republish(args):
    state, secret_values = load(args.project)
    for name in SERVICES:
        republish_model(state, secret_values, name)
    print(json.dumps(dict(republished=list(SERVICES))))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--project', default='metric-accept')
    sub = parser.add_subparsers(dest='command', required=True)
    up_parser = sub.add_parser('up', help='创建一次性环境、写入负载规格与演练手册')
    up_parser.add_argument('--rows', type=int, default=10_000_000, help='明细行数；1/10 规模为 1000 万')
    up_parser.add_argument('--quota', type=int, default=2, help='受管服务并发配额；当前服务端上限为 2')
    up_parser.add_argument('--timeout-secs', type=int, default=30)
    up_parser.add_argument('--api-port', type=int, default=19081)
    up_parser.add_argument('--period-port', type=int, default=19082)
    up_parser.add_argument('--pg-port', type=int, default=19083)
    up_parser.add_argument('--doris-port', type=int, default=19084)
    down_parser = sub.add_parser('down', help='销毁环境')
    down_parser.add_argument('--purge', action='store_true', help='同时删除 .artifacts 下的状态与日志')
    sub.add_parser('status')
    sub.add_parser('sample', help='输出单行 JSON：连接数、审计行数、库大小、磁盘与进程 RSS')
    api_parser = sub.add_parser('api', help='以实验身份调用受管 API 并核对状态码、期望响应或任务状态')
    api_parser.add_argument('--service', choices=list(SERVICES), default='store')
    api_parser.add_argument('--as', dest='actor', default='runner')
    api_parser.add_argument('--method', default='GET')
    api_parser.add_argument('--path', required=True)
    api_parser.add_argument('--body')
    api_parser.add_argument('--key')
    api_parser.add_argument('--status', default='200')
    api_parser.add_argument('--expect-class')
    api_parser.add_argument('--state')
    api_parser.add_argument('--expect', action='append', help='点路径=JSON 值，例如 runtime.blocked=true')
    expected_parser = sub.add_parser('expected', help='重算独立期望并重写负载规格')
    expected_parser.add_argument('--no-verify', action='store_true')
    switch_parser = sub.add_parser('switch-database', help='把某个服务切到另一个目录库并重启')
    switch_parser.add_argument('--service', choices=list(SERVICES), required=True)
    switch_parser.add_argument('--dbname', required=True)
    for name in ('start-services', 'stop-services'):
        item = sub.add_parser(name)
        item.add_argument('--service', choices=list(SERVICES))
        item.add_argument('--force', action='store_true')
    sub.add_parser('rotate-keys', help='轮换口令与令牌')
    sub.add_parser('restore-keys', help='从备份恢复口令与令牌')
    sub.add_parser('kill', help='整机故障演练：删除服务进程、数据库容器与数据卷')
    restore_parser = sub.add_parser('restore', help='整机恢复演练：从备份卷重建环境')
    restore_parser.add_argument('--table', choices=list(SERVICES), help='只恢复一张明细表（默认全部）')
    restore_parser.add_argument('--hold', action='store_true', help='只恢复数据库与明细，不启动服务')
    restore_detail_parser = sub.add_parser('restore-detail', help='明细恢复演练：从导出的 TSV 重建明细表')
    restore_detail_parser.add_argument('--table', choices=list(SERVICES), help='只恢复一张明细表（默认全部）')
    backup_detail_parser = sub.add_parser('backup-detail', help='明细备份：按首列范围分块导出 TSV 到备份卷并记录校验')
    backup_detail_parser.add_argument('--chunk-rows', type=int, default=500_000, help='每个分块的目标行数')
    backup_detail_parser.add_argument('--attempts', type=int, default=5, help='单个分块因内存检查失败时的重试次数')
    sub.add_parser('republish', help='撤销演练后重新发布模型')
    revoke_parser = sub.add_parser('revoke', help='撤销某个服务当前生效的发布（演练用）')
    recover_parser = sub.add_parser('recover-pending', help='用运维身份恢复待核查任务并核对运行态')
    recover_parser.add_argument('--service', choices=list(SERVICES), required=True)
    revoke_parser.add_argument('--service', choices=list(SERVICES), required=True)
    pitr_parser = sub.add_parser('pitr-restore', help='目录库时间点恢复演练：放回基础备份并前滚到目标时间')
    pitr_parser.add_argument('--target-time', required=True)
    args = parser.parse_args()
    handlers = {'up': up, 'down': down, 'status': status, 'sample': sample, 'api': call_api, 'expected': expected,
                'switch-database': switch_database, 'start-services': lambda a: services(a, True),
                'stop-services': lambda a: services(a, False), 'rotate-keys': rotate_keys,
                'restore-keys': restore_keys, 'kill': kill, 'restore': restore, 'restore-detail': restore_detail,
                'backup-detail': backup_detail,
                'republish': republish, 'revoke': revoke, 'recover-pending': recover_pending,
                'pitr-restore': pitr_restore}
    try:
        return handlers[args.command](args) or 0
    except subprocess.CalledProcessError as error:
        raise SystemExit(f'命令失败（退出码 {error.returncode}）：{(error.stderr or error.stdout or "")[-600:]}')
    except subprocess.TimeoutExpired:
        raise SystemExit('命令超时')


if __name__ == '__main__':
    raise SystemExit(main())
