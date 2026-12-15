"""仅用于无外部网络、全新数据库的可销毁 Linux 验收容器。"""
from http.client import HTTPConnection
import json
import os
from pathlib import Path
import re
import secrets
import subprocess
import time
import uuid

from managed_load import matches


def require_lab(root):
    if not ((root / '.dockerenv').is_file()
            and (root / 'run/metric-disposable').is_file()
            and (root / 'proc/1/comm').read_text().strip() == 'systemd'
            and len((root / 'proc/net/route').read_text().splitlines()) == 1
            and not (root / 'etc/metric/managed.env').exists()):
        raise RuntimeError('需要标记过的全新隔离 systemd 验收容器')


def check(condition, stage):
    if not condition:
        raise RuntimeError(stage)


def run(*command, body=None):
    return subprocess.run(command, input=body, text=True, check=True,
                          stdout=subprocess.PIPE, timeout=90).stdout.strip()


def postgres(sql, database='metric_meta'):
    return run('runuser', '-u', 'postgres', '--', 'psql', '-XqAt', '-v', 'ON_ERROR_STOP=1',
               '-d', database, body=sql)


def doris(sql):
    return run('mysql', '--no-defaults', '-h127.0.0.1', '-P9030', '-uroot', '-BN', body=sql)


def request(path, token, data=None, key=None, status=200):
    headers = {'Authorization': 'Bearer ' + token, 'Content-Type': 'application/json'}
    if key:
        headers['Idempotency-Key'] = key
    connection = HTTPConnection('127.0.0.1', 8080, timeout=20)
    try:
        connection.request('GET' if data is None else 'POST', '/v1/assets/' + path,
                           json.dumps(data) if data is not None else None, headers)
        response = connection.getresponse()
        result = json.loads(response.read())
        check(response.status == status, f'{path} HTTP {response.status}')
        return result
    finally:
        connection.close()


def ready():
    for _ in range(100):
        try:
            connection = HTTPConnection('127.0.0.1', 8080, timeout=1)
            connection.request('GET', '/healthz')
            if json.loads(connection.getresponse().read()) == {'status': 'ok'}:
                return
        except OSError:
            pass
        finally:
            connection.close()
        time.sleep(0.2)
    raise RuntimeError('服务未启动')


def service(*args):
    return run('systemctl', *args, 'metric.service')


def install_config(config, managed, pg_password, reader_password):
    settings = {
        'METRIC_CATALOG_CONFIG': json.dumps(config, separators=(',', ':')),
        'METRIC_MANAGED_CONFIG': json.dumps(managed, separators=(',', ':')),
        'METRIC_CATALOG_PASSWORD': pg_password,
        'METRIC_DORIS_PASSWORD': reader_password,
    }
    path = Path('/etc/metric/managed.env')
    with path.open('w') as stream:
        for name, value in settings.items():
            check("'" not in value, '配置字符')
            stream.write(f"{name}='{value}'\n")


def stock_values(snapshot):
    values = []
    for row in snapshot.splitlines():
        check(re.fullmatch(r'[0-9]+\t[0-9]+\t[0-9]{4}-[0-9]{2}-[0-9]{2}\t1\t[0-9]+\t[0-9]+\.[0-9]{2}', row),
              '隔离样例字段异常')
        region, warehouse, day, approved, quantity, amount = row.split('\t')
        values.append(f"({region},{warehouse},'{day}',{approved},{quantity},{amount})")
    check(len(values) == 3, '隔离样例必须为三行')
    return ','.join(values)


def restore_backup(dump, events, saved_events, ddl, snapshot, stock):
    postgres('CREATE DATABASE metric_copy', 'postgres')
    run('runuser', '-u', 'postgres', '--', 'pg_restore', '--exit-on-error', '-d', 'metric_copy', dump)
    check(postgres(events, 'metric_copy') == saved_events, '审计恢复')
    bindings = 'SELECT * FROM metric.bindings ORDER BY version'
    check(postgres(bindings) == postgres(bindings, 'metric_copy'), '绑定指纹恢复')
    rows = snapshot.read_text()
    values = stock_values(rows)
    create = ddl[ddl.index('CREATE TABLE'):ddl.index('INSERT INTO')]
    doris('ALTER TABLE readonly_lab.stock_detail RENAME stock_before_restore;')
    doris(create + 'INSERT INTO readonly_lab.stock_detail VALUES ' + values)
    check(doris(stock) == rows, 'Doris 明细恢复')


def main():
    require_lab(Path('/'))
    os.umask(0o077)
    os.chdir('/opt/metric/current')
    run('sha256sum', '-c', 'SHA256SUMS')
    unit = '/etc/systemd/system/metric.service'
    run('cmp', 'metric.service', unit)
    run('systemd-analyze', 'verify', unit)
    check(not postgres("SELECT 1 FROM pg_database WHERE datname IN ('metric_meta','metric_copy')",
                       'postgres'), '目录库已存在')
    check(not doris("SHOW DATABASES LIKE 'readonly_lab'"), '明细库已存在')
    instructions = Path('operations.md').read_text()
    ddl, grants = re.findall(r'```sql\n(.*?)```', instructions, re.S)[:2]
    reader_password, pg_password, token = [secrets.token_hex(24) for _ in range(3)]
    doris(ddl + f"\nCREATE USER 'metric_reader'@'127.0.0.1' IDENTIFIED BY '{reader_password}';"
          "\nGRANT SELECT_PRIV ON readonly_lab.stock_detail TO 'metric_reader'@'127.0.0.1';")
    postgres(f"CREATE ROLE metric_service LOGIN PASSWORD '{pg_password}';\n"
             "CREATE DATABASE metric_meta;", 'postgres')
    for name in ['schema', 'managed', 'governance', 'upgrade-042']:
        postgres(Path(f'sql/{name}.sql').read_text())
    postgres(grants)
    fixture = json.loads(Path('examples/inventory_snapshots.json').read_text())
    model = fixture['metric_view']['name']
    config = dict(database=dict(port=5432, user='metric_service', dbname='metric_meta'),
                  sources=[dict(workspace='shop', id='stock', version=1, table=fixture['catalog']['tables'][0])],
                  identities=[dict(workspace='shop', actor='tester', token=token, write=True,
                                   sources=['stock'], access=dict(models=[model], read=True, discover=True),
                                   managed=dict(publish=True, execute=True, audit=True, recover=True))])
    managed = json.loads(re.search(r"export METRIC_MANAGED_CONFIG='(.*)'", instructions)[1])
    install_config(config, managed, pg_password, reader_password)
    check(Path('/etc/metric/managed.env').stat().st_mode & 0o777 == 0o600, '配置文件权限')
    run('systemctl', 'daemon-reload')
    service('start')
    ready()
    pid = service('show', '-p', 'MainPID', '--value')
    uid = int(re.search(r'Uid:\s+(\d+)', Path(f'/proc/{pid}/status').read_text())[1])
    check(uid != 0 and uid == int(run('id', '-u', 'metric')), '服务账户')
    listeners = [line.split()[1] for name in ('tcp', 'tcp6')
                 for line in Path(f'/proc/net/{name}').read_text().splitlines()[1:]
                 if line.split()[3] == '0A' and line.split()[1].endswith(':1F90')]
    check(listeners == ['0100007F:1F90'], '8080 仅允许 IPv4 回环监听')
    print('systemd verify, health and service uid', uid, flush=True)
    draft = dict(name=model, definition=fixture['metric_view']['definition'], expected_head=0,
                 sources=[dict(id='stock', version=1)], queries=[dict(name='regional', sql=fixture['query'])])
    request('models', token, draft, 'stock', 201)
    history = f'models/{model}/publications'
    request(history, token, dict(revision=1, expected_publication=0, expected_binding_version=7), 'first', 201)
    expected = json.loads(re.search(r'```json\n(.*?)```', Path('integration.md').read_text(), re.S)[1])
    del expected['query_id']

    def query(status=200):
        identifier = str(uuid.uuid4())
        result = request('queries/' + identifier, token,
                         dict(model=model, query_name='regional', publication=1), status=status)
        if status == 200:
            check(matches(expected, identifier, result), '库存结果')
        else:
            check(result['error']['code'] == 'CATALOG_UNAVAILABLE', '阻断错误码')
        return identifier

    query()
    postgres('REVOKE INSERT ON metric.completions FROM metric_service')
    interrupted = query(503)
    postgres('GRANT INSERT ON metric.completions TO metric_service')
    runtime = request('audit', token)['runtime']
    check(runtime['blocked'] and runtime['audit_failures'] == 1, '审计写失败阻断')
    started = time.monotonic()
    service('kill', '--signal=SIGKILL', '--kill-who=main')
    for _ in range(100):
        if service('show', '-p', 'MainPID', '--value') not in ('0', pid):
            break
        time.sleep(0.2)
    ready()
    check(int(service('show', '-p', 'NRestarts', '--value')) == 1, '异常自动重启')
    runtime = request('audit', token)['runtime']
    check(runtime['blocked'] and runtime['pending_review'] == [interrupted], '重启阻断')
    query(503)
    check('metric_reader' not in doris('SHOW PROCESSLIST'), '仍有后端连接')
    request(f'queries/{interrupted}/recover', token, dict(reason='verified_stopped'))
    saved = query()
    print('crash to verified read (s)', round(time.monotonic() - started, 3), flush=True)
    publications = request(history, token)
    service('stop')
    check(service('show', '-p', 'Result', '--value') == 'success', '正常停机')
    stock = 'SELECT * FROM readonly_lab.stock_detail ORDER BY warehouse,snapshot_day'
    snapshot = Path('/run/stock.tsv')
    snapshot.write_text(doris(stock))
    stock_values(snapshot.read_text())
    point = time.monotonic()
    dump = '/var/lib/postgresql/metric-043.dump'
    run('runuser', '-u', 'postgres', '--', 'pg_dump', '-Fc', '-f', dump, 'metric_meta')
    events = "SELECT row_to_json(events) FROM metric.events ORDER BY event_id"
    saved_events = postgres(events)
    check(bool(saved_events), '缺少备份事件')
    service('start')
    ready()
    delta = query()
    check(request('queries/' + delta, token)['state'] == 'success', '源库增量任务')
    started = time.monotonic()
    service('stop')
    extra = len(postgres(events).splitlines()) - len(saved_events.splitlines())
    check(extra > 0, '源库增量事件')
    restore_backup(dump, events, saved_events, ddl, snapshot, stock)
    config['database']['dbname'] = 'metric_copy'
    install_config(config, managed, pg_password, reader_password)
    service('start')
    ready()
    check(request(history, token) == publications, '发布历史')
    check(request('queries/' + saved, token)['state'] == 'success', '历史任务')
    check(request('queries/' + interrupted, token)['state'] == 'reviewed', '恢复核查记录')
    request('queries/' + delta, token, status=404)
    query()
    runtime = request('audit', token)['runtime']
    check(runtime == dict(active=0, blocked=False, pending_review=[], audit_failures=0, quota=2),
          '恢复后审计状态')
    print('restore to verified read (s)', round(time.monotonic() - started, 3),
          'snapshot age at stop (s)', round(started - point, 3),
          'saved audit events', len(saved_events.splitlines()), 'missing post-backup query', 1,
          'missing events', extra)
    print('runtime', runtime)
    service('stop')


if __name__ == '__main__':
    main()
