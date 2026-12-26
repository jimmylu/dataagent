"""按业务分布向回环受管服务提交查询，输出分窗统计、资源采样与达标判定。

只连接 127.0.0.1；每个端点从环境变量取令牌；每个查询类必须给出完整的期望响应。
QPS、时长、并发、采样窗口都是参数；数据规模由验收环境的建库参数决定。
出现结果不符立即停止；其余错误计入错误率，按 --max-error-rate 判定。
"""
import argparse
from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor
from http.client import HTTPConnection, HTTPException
import json
import math
import os
from pathlib import Path
import random
import re
import signal
import subprocess
import sys
import threading
import time
import uuid

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from managed_load import matches  # noqa: E402

VERSIONS = ('publication', 'revision', 'binding_version')
RESULT_KEYS = {'model', 'schema', 'rows', *VERSIONS}


def percentile(histogram, percent):
    if not histogram:
        return None
    remaining = math.ceil(sum(histogram.values()) * percent / 100)
    for duration, count in sorted(histogram.items()):
        remaining -= count
        if remaining <= 0:
            return duration
    return None


def load_spec(path, weights):
    spec = json.loads(Path(path).read_text())
    endpoints = spec.get('endpoints')
    classes = spec.get('classes')
    if not isinstance(endpoints, dict) or not endpoints or not isinstance(classes, list) or not classes:
        raise ValueError('规格需要 endpoints 与 classes')
    for name, endpoint in endpoints.items():
        port = endpoint.get('port') if isinstance(endpoint, dict) else None
        token_env = endpoint.get('token_env') if isinstance(endpoint, dict) else None
        if type(port) is not int or not 1 <= port <= 65535 or not isinstance(token_env, str):
            raise ValueError(f'端点 {name} 需要端口与令牌环境变量名')
        token = os.environ.get(token_env, '')
        if not re.fullmatch('[A-Za-z0-9]{32,128}', token):
            raise ValueError(f'端点 {name} 需要 {token_env} 中的 32—128 位字母数字令牌')
        endpoint['token'] = token
    names = set()
    for item in classes:
        name = item.get('name')
        if not isinstance(name, str) or not name or name in names:
            raise ValueError('查询类名称必须唯一且非空')
        names.add(name)
        if item.get('endpoint') not in endpoints:
            raise ValueError(f'查询类 {name} 引用了未知端点')
        expected = item.get('expected')
        kind = item.get('kind')
        request = item.get('request')
        if (not isinstance(expected, dict) or 'query_id' in expected
                or not RESULT_KEYS <= set(expected)
                or not all(type(expected[key]) is int and expected[key] > 0 for key in VERSIONS)):
            raise ValueError(f'查询类 {name} 需要删除 query_id 的完整成功响应及正整数版本号')
        if not isinstance(request, dict) or kind == 'sql' and set(request) != {'sql'}:
            raise ValueError(f'查询类 {name} 的临时查询只接受 sql 字段')
        if kind == 'registered':
            if set(request) != {'model', 'query_name', 'publication'} or expected.get('query_name') != request['query_name']:
                raise ValueError(f'查询类 {name} 的登记查询需要 model、query_name、publication 及同名期望')
        elif kind != 'sql':
            raise ValueError(f'查询类 {name} 的 kind 只能是 sql 或 registered')
    if weights:
        override = dict(pair.split('=', 1) for pair in weights.split(','))
        if not set(override) <= names or any(not value.isdigit() or int(value) < 0 for value in override.values()):
            raise ValueError('--weights 只能覆盖已定义的查询类，权重为非负整数')
        for item in classes:
            item['weight'] = int(override.get(item['name'], 0))
    if any(type(item.get('weight')) is not int or item['weight'] < 0 for item in classes) \
            or sum(item['weight'] for item in classes) <= 0:
        raise ValueError('每个查询类需要非负整数 weight，且至少一个为正')
    return endpoints, classes


def rate_plan(args):
    """返回 [(开始秒, 结束秒, QPS)]；整点突发从第一个周期末尾开始。"""
    if args.qps <= 0 or args.seconds <= 0:
        raise ValueError('检查 QPS 与持续时间')
    if not args.hourly_burst:
        return [(0.0, float(args.seconds), float(args.qps))]
    burst_qps, burst_seconds = (float(value) for value in args.hourly_burst.split('@', 1))
    if burst_qps <= 0 or burst_seconds <= 0 or args.burst_every <= 0:
        raise ValueError('检查突发参数')
    segments, start, cycle = [], 0.0, 1
    while start < args.seconds:
        boundary = min(float(args.seconds), cycle * args.burst_every)
        if boundary > start:
            segments.append((start, boundary, float(args.qps)))
        if boundary >= args.seconds:
            break
        start = min(float(args.seconds), boundary + burst_seconds)
        segments.append((boundary, start, burst_qps))
        cycle += 1
    return segments


def query(port, token, item, timeout):
    identifier = str(uuid.uuid4())
    prefix = '/v1/assets/sql/' if item['kind'] == 'sql' else '/v1/assets/queries/'
    connection = HTTPConnection('127.0.0.1', port, timeout=timeout)
    try:
        connection.request('POST', prefix + identifier, json.dumps(item['request']),
                           {'Authorization': 'Bearer ' + token, 'Content-Type': 'application/json'})
        response = connection.getresponse()
        raw = response.read()
        if response.status != 200:
            try:
                code = json.loads(raw)['error']['code']
            except (ValueError, KeyError, TypeError):
                code = 'UNKNOWN'
            return f'http_{response.status}_{code}'
        return 'ok' if matches(item['expected'], identifier, json.loads(raw)) else 'mismatch'
    except (HTTPException, OSError, ValueError) as error:
        return 'TimeoutError' if isinstance(error, TimeoutError) else type(error).__name__
    finally:
        connection.close()


def process_sample(pids):
    result = {}
    for pid in pids:
        status = Path(f'/proc/{pid}/status')
        if status.is_file():
            rss = re.search(r'VmRSS:\s+(\d+)', status.read_text())
            result[f'rss_kib_{pid}'] = int(rss[1]) if rss else None
            try:
                result[f'fds_{pid}'] = len(os.listdir(f'/proc/{pid}/fd'))
            except OSError:
                result[f'fds_{pid}'] = None
            continue
        probe = subprocess.run(['ps', '-o', 'rss=', '-p', str(pid)], capture_output=True, text=True)
        result[f'rss_kib_{pid}'] = int(probe.stdout.strip()) if probe.returncode == 0 and probe.stdout.strip() else None
        result[f'fds_{pid}'] = None
    return result


def sample(pids, audit_cmd):
    values = process_sample(pids)
    if audit_cmd:
        probe = subprocess.run(audit_cmd, shell=True, capture_output=True, text=True, timeout=60)
        if probe.returncode != 0:
            raise RuntimeError('采样命令失败：' + probe.stderr.strip()[-200:])
        values.update(json.loads(probe.stdout.strip().splitlines()[-1]))
    return values


def summarize(counts, latency, lates, seconds):
    ok = sum(count for (_, status), count in counts.items() if status == 'ok')
    mismatch = sum(count for (_, status), count in counts.items() if status == 'mismatch')
    errors = sum(counts.values()) - ok - mismatch
    total = sum(counts.values())
    histogram = Counter()
    for values in latency.values():
        histogram.update(values)
    by_class = {}
    for name in sorted({name for name, _ in counts}):
        class_ok = counts[(name, 'ok')]
        class_errors = sum(count for (owner, status), count in counts.items() if owner == name) - class_ok
        by_class[name] = dict(ok=class_ok, errors=class_errors,
                              p95_ms=percentile(latency[name], 95))
    statuses = Counter()
    for (_, status), count in counts.items():
        statuses[status] += count
    return dict(seconds=round(seconds, 3), requests=total, ok=ok, errors=errors, mismatch=mismatch,
                qps=round(ok / seconds, 3) if seconds > 0 else 0.0,
                error_rate=round(errors / total, 6) if total else None,
                p50_ms=percentile(histogram, 50), p95_ms=percentile(histogram, 95),
                p99_ms=percentile(histogram, 99), max_ms=max(histogram, default=None),
                late_p95_ms=percentile(lates, 95), by_class=by_class, statuses=dict(sorted(statuses.items())))


def measure(args, endpoints, classes, segments, emit):
    started = previous = time.monotonic()
    deadline = started + args.seconds
    lock = threading.Lock()
    stop, abort = threading.Event(), threading.Event()
    state = dict(stopped_early=False)
    counts, latency, lates = Counter(), defaultdict(Counter), Counter()
    total_counts, total_latency, total_lates = Counter(), defaultdict(Counter), Counter()
    samples = []
    picker = random.Random(args.seed)
    names = [item['name'] for item in classes]
    weights = [item['weight'] for item in classes]
    index = {'next_due': started, 'segment': 0}

    def limit():
        """开环限速：只在到期时刻已过时取号，避免把请求预排到速率切换点或结束时刻之后。"""
        while not stop.is_set() and not abort.is_set():
            with lock:
                due = index['next_due']
                # 边界留 1 微秒容差：按速率累加出来的到期时刻可能比整点边界小一个浮点误差，
                # 不留容差会让速率切换晚一个基础间隔，突发段少发请求。
                if due - started >= args.seconds - 1e-6:
                    return None
                booked = due if due <= time.monotonic() else None
                if booked is not None:
                    while index['segment'] < len(segments) - 1 and \
                            booked - started >= segments[index['segment']][1] - 1e-6:
                        index['segment'] += 1
                    index['next_due'] = booked + 1.0 / segments[index['segment']][2]
            if booked is None:
                if stop.wait(max(0.001, due - time.monotonic())) or abort.is_set():
                    return None
                continue
            return time.monotonic() - booked
        return None

    def worker():
        while True:
            late = limit()
            if late is None:
                return
            item = picker.choices(classes, weights)[0]
            endpoint = endpoints[item['endpoint']]
            before = time.monotonic()
            status = query(endpoint['port'], endpoint['token'], item, args.timeout)
            elapsed = math.ceil((time.monotonic() - before) * 1000)
            with lock:
                counts[(item['name'], status)] += 1
                lates[math.ceil(max(0.0, late) * 1000)] += 1
                if status == 'ok':
                    latency[item['name']][elapsed] += 1
                elif status == 'mismatch':
                    abort.set()

    def flush(kind):
        nonlocal previous
        with lock:
            end = time.monotonic()
            record = dict(kind=kind, index=len(samples), **summarize(counts, latency, lates, end - previous))
            total_counts.update(counts)
            total_lates.update(lates)
            for name, values in latency.items():
                total_latency[name].update(values)
            counts.clear()
            lates.clear()
            latency.clear()
            previous = end
        values = sample(args.service_pid, args.audit_cmd)
        samples.append(values)
        emit(dict(kind='sample', at_seconds=round(end - started, 3), **values))
        emit(record)

    def request_stop(*_):
        state['stopped_early'] = True
        stop.set()

    signal.signal(signal.SIGTERM, request_stop)
    signal.signal(signal.SIGINT, request_stop)
    emit(dict(kind='start', spec=str(args.spec), qps=args.qps, seconds=args.seconds,
              concurrency=args.concurrency, window=args.window, segments=segments,
              classes=[dict(name=item['name'], weight=item['weight'], kind=item['kind'],
                           endpoint=item['endpoint']) for item in classes]))
    samples.append(sample(args.service_pid, args.audit_cmd))
    emit(dict(kind='sample', at_seconds=0.0, **samples[0]))
    # 采样完成后再开始计时：采样命令可能耗时数秒，不能吃掉计划的请求。
    started = previous = time.monotonic()
    deadline = started + args.seconds
    index['next_due'] = started
    stop_file = Path(args.stop_file) if args.stop_file else None
    with ThreadPoolExecutor(max_workers=args.concurrency) as pool:
        futures = [pool.submit(worker) for _ in range(args.concurrency)]
        while not stop.is_set() and not abort.is_set():
            now = time.monotonic()
            if now >= deadline:
                stop.set()
            elif stop_file is not None and stop_file.exists():
                state['stopped_early'] = True
                stop.set()
            elif now - previous >= args.window:
                flush('window')
            else:
                stop.wait(min(1.0, deadline - now, args.window - (now - previous)))
        for future in futures:
            future.result()
    ended = time.monotonic()
    flush('window')
    total = summarize(total_counts, total_latency, total_lates, ended - started)
    emit(dict(kind='total', **total))
    scheduled = sum((end - start) * qps for start, end, qps in segments)
    growth = {key: samples[-1][key] - samples[0][key] for key in samples[-1]
              if key in samples[0] and all(isinstance(entry.get(key), (int, float)) for entry in samples)}
    emit(dict(kind='growth', from_seconds=0.0, to_seconds=round(ended - started, 3),
              **{key: value for key, value in growth.items() if not key.startswith(('rss_kib', 'fds'))}))
    for key in sorted(growth):
        if not key.startswith('rss_kib'):
            continue
        values = [entry[key] for entry in samples if isinstance(entry.get(key), (int, float))]
        if not values or not values[0]:
            continue
        # 首尾各取若干采样的均值：单个采样点不足以支撑长稳的内存增长结论。
        count = max(1, min(5, len(values) // 3))
        first = sum(values[:count]) / count
        last = sum(values[-count:]) / count
        emit(dict(kind='rss_growth', pid=key.rsplit('_', 1)[1], samples=len(values), edge_samples=count,
                  first_kib=round(first), last_kib=round(last), ratio=round((last - first) / first, 4),
                  min_kib=min(values), max_kib=max(values)))
    return total, scheduled, state['stopped_early'], ended - started


def judge(args, total, scheduled, stopped_early, elapsed):
    reasons, checks = [], []

    def check(name, value, limit, ok):
        checks.append(dict(name=name, value=value, limit=limit, passed=bool(ok)))
        if not ok:
            reasons.append(f'{name} 未通过')

    check('samples', total['ok'], '> 0', total['ok'] > 0)
    check('mismatch', total['mismatch'], 0, total['mismatch'] == 0)
    check('error_rate', total['error_rate'], args.max_error_rate,
          total['error_rate'] is not None and total['error_rate'] <= args.max_error_rate)
    check('completed_requests', total['requests'], round(scheduled, 1),
          stopped_early or total['requests'] >= scheduled - max(1.0, scheduled * 0.01))
    check('duration_seconds', round(elapsed, 3), args.seconds, stopped_early or elapsed >= args.seconds)
    if args.targets:
        targets = json.loads(Path(args.targets).read_text())['performance']
        check('p95_ms', total['p95_ms'], targets['end_to_end_p95_ms'],
              total['p95_ms'] is not None and total['p95_ms'] <= targets['end_to_end_p95_ms'])
        check('p99_ms', total['p99_ms'], targets['end_to_end_p99_ms'],
              total['p99_ms'] is not None and total['p99_ms'] <= targets['end_to_end_p99_ms'])
        if not args.enforce_targets:
            reasons = [reason for reason in reasons if not reason.startswith(('p95_ms', 'p99_ms'))]
    result = 'partial' if stopped_early else ('fail' if reasons else 'pass')
    return dict(kind='verdict', result=result, reasons=reasons, checks=checks,
                stopped_early=stopped_early, enforce_targets=bool(args.enforce_targets))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--spec', type=Path, required=True, help='负载规格：端点、查询类、权重与期望响应')
    parser.add_argument('--qps', type=float, required=True, help='目标 QPS；突发用 --hourly-burst 叠加')
    parser.add_argument('--seconds', type=float, required=True)
    parser.add_argument('--concurrency', type=int, default=8, help='最大在途请求数')
    parser.add_argument('--window', type=float, default=60, help='分窗与采样间隔秒数')
    parser.add_argument('--hourly-burst', help='每个周期一次的突发，格式 QPS@秒数，例如 30@60')
    parser.add_argument('--burst-every', type=float, default=3600)
    parser.add_argument('--weights', help='覆盖规格权重，例如 single=80,group=15,ranking=3,yoy=2')
    parser.add_argument('--timeout', type=float, default=60, help='单次请求超时秒数')
    parser.add_argument('--max-error-rate', type=float, default=0.0)
    parser.add_argument('--targets', type=Path, help='对照的目标基线 JSON')
    parser.add_argument('--enforce-targets', action='store_true', help='尾延迟不达目标时也判失败')
    parser.add_argument('--service-pid', type=int, action='append', default=[], help='被测服务进程，可重复')
    parser.add_argument('--audit-cmd', help='输出单行 JSON 的采样命令：审计行数、磁盘、连接数等')
    parser.add_argument('--stop-file', help='出现该文件时在当前窗口结束后停止并标记为未完成')
    parser.add_argument('--output', type=Path, help='JSON Lines 输出文件，默认标准输出')
    parser.add_argument('--seed', type=int, default=1)
    args = parser.parse_args()
    try:
        if args.concurrency < 1 or args.window <= 0 or args.timeout <= 0 or not 0 <= args.max_error_rate <= 1:
            raise ValueError('检查并发、窗口、超时与错误率')
        if args.stop_file and Path(args.stop_file).exists():
            raise ValueError('停止文件已存在')
        endpoints, classes = load_spec(args.spec, args.weights)
        segments = rate_plan(args)
    except (ValueError, KeyError, TypeError, OSError) as error:
        parser.error(str(error))
    stream = args.output.open('w') if args.output else None

    def emit(record):
        line = json.dumps(record, ensure_ascii=False)
        print(line, flush=True)
        if stream:
            stream.write(line + '\n')
            stream.flush()

    try:
        total, scheduled, stopped_early, elapsed = measure(args, endpoints, classes, segments, emit)
        verdict = judge(args, total, scheduled, stopped_early, elapsed)
        emit(verdict)
    finally:
        if stream:
            stream.close()
    return {'pass': 0, 'fail': 1, 'partial': 3}[verdict['result']]


if __name__ == '__main__':
    raise SystemExit(main())
