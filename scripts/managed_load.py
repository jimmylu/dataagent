"""在隔离回环服务上按固定发布持续查询，输出分窗统计。"""
import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from http.client import HTTPConnection, HTTPException
import json
import math
import os
from pathlib import Path
import re
import threading
import time
import uuid


def matches(expected, identifier, actual):
    target = json.dumps(dict(expected, query_id=identifier), sort_keys=True)
    return json.dumps(actual, sort_keys=True) == target


def success(counts):
    return len(counts) == 1 and counts.get('ok', 0) > 0


def query(port, token, request, expected):
    identifier = str(uuid.uuid4())
    connection = HTTPConnection('127.0.0.1', port, timeout=30)
    try:
        connection.request('POST', '/v1/assets/queries/' + identifier, request,
                           {'Authorization': 'Bearer ' + token, 'Content-Type': 'application/json'})
        response = connection.getresponse()
        if response.status != 200:
            return str(response.status)
        return 'ok' if matches(expected, identifier, json.loads(response.read())) else 'mismatch'
    except (HTTPException, OSError, ValueError) as error:
        return type(error).__name__
    finally:
        connection.close()


def percentile(histogram, percent):
    remaining = math.ceil(sum(histogram.values()) * percent / 100)
    for duration, count in sorted(histogram.items()):
        remaining -= count
        if remaining <= 0:
            return duration
    return None


def measure(port, token, expected, clients, seconds, window):
    request = json.dumps({key: expected[key] for key in ('model', 'query_name', 'publication')})
    lock = threading.Lock()
    stop = threading.Event()
    counts, latency = Counter(), Counter()
    total, timings = Counter(), Counter()

    def worker():
        while not stop.is_set() and time.monotonic() < deadline:
            before = time.monotonic()
            status = query(port, token, request, expected)
            elapsed = math.ceil((time.monotonic() - before) * 1000)
            with lock:
                counts[status] += 1
                if status == 'ok':
                    latency[elapsed] += 1
                else:
                    stop.set()

    def report(kind, start, end, outcomes, histogram):
        print(json.dumps(dict(kind=kind, clients=clients, seconds=round(end - start, 3),
                              counts=outcomes, qps=round(outcomes['ok'] / (end - start), 3),
                              p50_ms=percentile(histogram, 50), p95_ms=percentile(histogram, 95),
                              p99_ms=percentile(histogram, 99), max_ms=max(histogram, default=None))),
              flush=True)

    def flush(start):
        with lock:
            end = time.monotonic()
            report('window', start, end, counts, latency)
            total.update(counts)
            timings.update(latency)
            counts.clear()
            latency.clear()
            return end

    with ThreadPoolExecutor(max_workers=clients) as pool:
        started = previous = time.monotonic()
        deadline = started + seconds
        futures = [pool.submit(worker) for _ in range(clients)]
        try:
            while previous + window < deadline and not stop.wait(window):
                previous = flush(previous)
            stop.wait(max(0, deadline - time.monotonic()))
        finally:
            stop.set()
        for future in futures:
            future.result()
    ended = flush(previous)
    report('total', started, ended, total, timings)
    return success(total) and ended >= deadline


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--expected', type=Path, required=True)
    parser.add_argument('--port', type=int, required=True)
    parser.add_argument('--clients', type=int, choices=(1, 2), required=True)
    parser.add_argument('--seconds', type=int, required=True)
    parser.add_argument('--window', type=int, default=60)
    args = parser.parse_args()
    if not (1 <= args.port <= 65535 and args.seconds > 0 and args.window > 0):
        parser.error('检查端口、持续时间和采样窗口')
    token = os.environ.get('METRIC_CATALOG_TOKEN', '')
    if not re.fullmatch('[A-Za-z0-9]{32,128}', token):
        parser.error('需要查询身份的 METRIC_CATALOG_TOKEN')
    expected = json.loads(args.expected.read_text())
    versions = ('publication', 'revision', 'binding_version')
    if (not isinstance(expected, dict)
            or set(expected) != {'model', 'query_name', 'schema', 'rows', *versions}
            or not all(type(expected[key]) is int and expected[key] > 0 for key in versions)):
        parser.error('需要删除 query_id 的完整成功响应及正整数版本号')
    return not measure(args.port, token, expected, args.clients, args.seconds, args.window)


if __name__ == '__main__':
    raise SystemExit(main())
