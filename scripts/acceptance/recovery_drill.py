"""按手册执行恢复演练：逐步计时、核对备份后的撤销与权限变化，并对照 RTO、RPO 目标。

手册（runbook）是 JSON：每个场景由带阶段的步骤组成，命令在指定位置执行。
阶段：prepare、write、backup、change、mark、fault、restore、verify_read、verify、
compare、verify_change、reapply、cleanup。步骤输出可用 capture 捕获，后续步骤用 {{名称}} 引用。
只应在可销毁环境执行；脚本不持有任何凭据，步骤输出会写入报告。
"""
import argparse
from datetime import datetime, timezone
import json
from pathlib import Path
import re
import subprocess
import sys
import time

PHASES = ('prepare', 'write', 'backup', 'change', 'mark', 'fault', 'restore', 'verify_read', 'verify',
          'compare', 'verify_change', 'reapply', 'cleanup')
REQUIRED = ('backup', 'fault', 'restore', 'verify_read', 'verify_change')
TARGETS = Path(__file__).with_name('targets.json')


def load_runbook(path):
    book = json.loads(Path(path).read_text())
    if not book.get('disposable') or not isinstance(book.get('where'), dict) or not book.get('scenarios'):
        raise ValueError('手册需要 disposable=true、where 与 scenarios')
    targets = json.loads(TARGETS.read_text())['recovery']
    seen = set()
    for scenario in book['scenarios']:
        if scenario['id'] in seen or scenario['target'] not in targets:
            raise ValueError(f'场景 {scenario.get("id")} 重复或缺少目标基线')
        seen.add(scenario['id'])
        phases = [step['phase'] for step in scenario['steps']]
        if not set(phases) <= set(PHASES):
            raise ValueError(f'场景 {scenario["id"]} 含未知阶段')
        missing = [phase for phase in REQUIRED if phase not in phases]
        if 'change' not in phases and scenario.get('change_in_fault') is not True:
            missing.append('change')
        if missing:
            raise ValueError(f'场景 {scenario["id"]} 缺少阶段 {missing}')
        ids = [step['id'] for step in scenario['steps']]
        if len(set(ids)) != len(ids) or not all(isinstance(step.get('run'), str) for step in scenario['steps']):
            raise ValueError(f'场景 {scenario["id"]} 的步骤 id 必须唯一且带 run 字段')
        if not all(step.get('where') in book['where'] for step in scenario['steps']):
            raise ValueError(f'场景 {scenario["id"]} 引用了未定义的位置')
        for entry in scenario['rpo']:
            if entry.get('limit') not in targets[scenario['target']].get('rpo', {}):
                raise ValueError(f'场景 {scenario["id"]} 的 RPO 条目 {entry["name"]} 没有对应目标')
            if not (('backup' in entry) ^ ('replay' in entry) ^ ('fixed' in entry)):
                raise ValueError(f'场景 {scenario["id"]} 的 RPO 条目 {entry["name"]} 需恰好一种来源')
        for step in scenario['steps']:
            if step['phase'] == 'compare':
                sides = [step.get('source'), step.get('restored')]
                if not all(isinstance(side, dict) and ('capture' in side or side.get('run')) for side in sides):
                    raise ValueError(f'比较步骤 {step["id"]} 的 source 与 restored 需要 capture 或 run')
            elif not step['run']:
                raise ValueError(f'步骤 {step["id"]} 缺少命令')
    return book, targets


def parse_time(text):
    value = datetime.fromisoformat(text.strip().replace('Z', '+00:00'))
    return value if value.tzinfo else value.replace(tzinfo=timezone.utc)


def run_step(book, step, captures, log):
    command = step['run']
    for name, value in captures.items():
        command = command.replace('{{' + name + '}}', value)
    started = time.monotonic()
    wall = time.time()
    try:
        done = subprocess.run([*book['where'][step['where']], 'sh', '-ec', command], capture_output=True,
                              text=True, timeout=step.get('timeout', 900))
        code, out, err = done.returncode, done.stdout, done.stderr
    except subprocess.TimeoutExpired as error:
        code, out, err = 124, (error.stdout or b'').decode('utf-8', 'replace'), '步骤超时'
    expected = step.get('expect_exit', 0)
    expected = expected if isinstance(expected, list) else [expected]
    record = dict(id=step['id'], phase=step['phase'], where=step['where'], seconds=round(time.monotonic() - started, 3),
                  exit=code, ok=code in expected, stdout=out.strip()[-1500:], stderr=err.strip()[-1500:])
    if step.get('capture') and out.strip():
        captures[step['capture']] = out.strip().splitlines()[-1]
    elif step.get('capture'):
        record.update(ok=False, stderr='捕获步骤没有输出')
    log(dict(kind='step', scenario=step.get('_scenario'), **record))
    return record, started, wall


def execute(book, targets, scenario, log):
    captures, records = {}, []
    marks = dict(fault=None, fault_wall=None, verified=None, backup={})
    replay = None
    ok = True
    for step in scenario['steps']:
        step = dict(step, _scenario=scenario['id'])
        if step['phase'] == 'compare':
            record = dict(id=step['id'], phase='compare', where=step['where'], seconds=0.0, exit=0, ok=True,
                          stdout='', stderr='')
            log(dict(kind='step', scenario=scenario['id'], **record))
            records.append(record)
            values = []
            for name, side in (('source', step['source']), ('restored', step['restored'])):
                if 'capture' in side:
                    values.append(captures.get(side['capture']))
                    continue
                side_record, _, _ = run_step(book, dict(side, id=f'{step["id"]}-{name}', phase='compare',
                                                        where=step['where'], _scenario=scenario['id']), captures, log)
                values.append(side_record['stdout'] if side_record['ok'] else None)
            try:
                source, restored = (int(value.strip().splitlines()[-1]) for value in values)
            except (AttributeError, ValueError, IndexError):
                record.update(ok=False, stderr='比较步骤需要两端输出整数')
                ok = False
                break
            lost = source - restored
            record['compare'] = dict(name=step.get('name', step['id']), source=source, restored=restored, lost=lost)
            if ('expect_lost' in step and lost != step['expect_lost']) \
                    or ('expect_lost_min' in step and lost < step['expect_lost_min']) \
                    or (step.get('expect_equal') and lost != 0):
                record.update(ok=False, stderr=f'丢失 {lost} 不符合预期')
                ok = False
                break
            continue
        record, started, wall = run_step(book, step, captures, log)
        records.append(record)
        if not record['ok']:
            ok = False
            break
        if step['phase'] == 'fault' and marks['fault'] is None:
            marks['fault'], marks['fault_wall'] = started, wall
        if step['phase'] == 'backup':
            marks['backup'][step['id']] = time.monotonic()
        if step['phase'] == 'verify_read' and marks['verified'] is None:
            marks['verified'] = time.monotonic()
        if step.get('capture') and any(entry.get('replay') == step['capture'] for entry in scenario['rpo']):
            replay = captures.get(step['capture'])
    target = targets[scenario['target']]
    checks = []
    rto = None if marks['fault'] is None or marks['verified'] is None else round(marks['verified'] - marks['fault'], 3)
    checks.append(dict(name='RTO', seconds=rto, limit=target['rto_seconds'],
                       passed=rto is not None and rto <= target['rto_seconds']))
    rpos = []
    for entry in scenario['rpo']:
        if 'fixed' in entry:
            seconds = float(entry['fixed'])
        elif 'backup' in entry:
            seconds = None if marks['fault'] is None or entry['backup'] not in marks['backup'] else round(
                max(0.0, marks['fault'] - marks['backup'][entry['backup']]), 3)
        else:
            fault = parse_time(captures[scenario['fault_clock']]) if scenario.get('fault_clock') in captures \
                else datetime.fromtimestamp(marks['fault_wall'] or 0, timezone.utc)
            seconds = None if replay is None else round(max(0.0, (fault - parse_time(replay)).total_seconds()), 3)
        limit = target['rpo'][entry['limit']]
        rpos.append(dict(name=entry['name'], seconds=seconds, limit=limit,
                         passed=seconds is not None and seconds <= limit))
    compares = [record['compare'] for record in records if 'compare' in record]
    result = '达标' if ok and all(check['passed'] for check in checks) and all(item['passed'] for item in rpos) else (
        '未完成' if not ok else '未达标')
    return dict(id=scenario['id'], title=scenario['title'], result=result, rto_seconds=rto,
                rto_limit=target['rto_seconds'], rpo=rpos, compares=compares, steps=records, captures=captures)


def render(results):
    lines = ['| 场景 | RTO 实测（秒） | RTO 目标（秒） | RPO 实测（秒） | RPO 目标（秒） | 丢失核对 | 结论 |',
             '|---|---:|---:|---|---|---|---|']
    for item in results:
        rpo = '；'.join(f'{entry["name"]}={entry["seconds"]}' for entry in item['rpo']) or '—'
        limits = '；'.join(f'{entry["name"]}≤{entry["limit"]}' for entry in item['rpo']) or '—'
        lost = '；'.join(f'{entry["name"]} 少 {entry["lost"]}' for entry in item['compares']) or '—'
        lines.append(f'| {item["title"]} | {item["rto_seconds"]} | {item["rto_limit"]} | {rpo} | {limits} | {lost} | {item["result"]} |')
    return '\n'.join(lines)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--runbook', type=Path, required=True)
    parser.add_argument('--scenario', action='append', help='只执行指定场景 id，可重复')
    parser.add_argument('--output', type=Path, help='JSON 报告路径')
    parser.add_argument('--dry-run', action='store_true', help='只校验结构并列出步骤')
    parser.add_argument('--confirm-disposable', action='store_true', help='确认手册面向可销毁环境')
    args = parser.parse_args()
    try:
        book, targets = load_runbook(args.runbook)
    except (ValueError, KeyError, TypeError, OSError) as error:
        parser.error(str(error))
    scenarios = [item for item in book['scenarios'] if not args.scenario or item['id'] in args.scenario]
    if not scenarios:
        parser.error('没有选中的场景')
    stream = args.output.open('w') if args.output else None

    def log(record):
        line = json.dumps(record, ensure_ascii=False)
        print(line, flush=True)
        if stream:
            stream.write(line + '\n')
            stream.flush()

    log(dict(kind='runbook', name=book['name'], environment=book.get('environment'), where=book['where'],
             scenarios=[item['id'] for item in scenarios]))
    if args.dry_run:
        for scenario in scenarios:
            for step in scenario['steps']:
                log(dict(kind='plan', scenario=scenario['id'], id=step['id'], phase=step['phase'], where=step['where'],
                         run=step['run']))
        return 0
    if not args.confirm_disposable:
        parser.error('执行需要 --confirm-disposable')
    results = [execute(book, targets, scenario, log) for scenario in scenarios]
    log(dict(kind='summary', results=results))
    print(render(results), flush=True)
    if stream:
        stream.close()
    return 0 if all(item['result'] == '达标' for item in results) else 1


if __name__ == '__main__':
    raise SystemExit(main())
