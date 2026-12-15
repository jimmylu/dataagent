"""在本机测量 Release CLI 经 SDK 调用和直接 HTTP 调用的编译延迟。"""
import argparse
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
import http.client
import json
import math
import os
from pathlib import Path
import resource
import select
import subprocess
import sys
import time


ROOT = Path(__file__).resolve().parents[1]
FIXTURES = ROOT / 'crates/metric-cli/tests/fixtures'
MODELS = ROOT / 'crates/metric-doris/src/models'
CASES = [FIXTURES / f'{name}.json' for name in ('request', 'derived_measures', 'source_cte')]
CASES += [MODELS / f'{name}.json' for name in ('rolling_events', 'store_lines', 'inventory_snapshots')]


def percentile(samples, percent):
    return sorted(samples)[math.ceil(len(samples) * percent / 100) - 1]


def verify(body, reference):
    if json.loads(body) != reference:
        raise ValueError('编译结果与基准不一致')


def cli(binary, payload, port):
    return subprocess.run([binary, 'compile', '--request', '-'], input=payload,
                          env=dict(os.environ, METRIC_CATALOG_ADDR=f'127.0.0.1:{port}'),
                          stdout=subprocess.PIPE, check=True, timeout=30).stdout


@contextmanager
def serve(binary):
    with subprocess.Popen([binary, '--bind', '127.0.0.1:0'],
                          stderr=subprocess.PIPE, text=True) as process:
        try:
            if not select.select([process.stderr], [], [], 30)[0]:
                raise TimeoutError('等待回环 HTTP 服务启动超时')
            address = process.stderr.readline().strip()
            if not address.startswith('metric listening on 127.0.0.1:'):
                raise RuntimeError(address)
            yield int(address.rsplit(':', 1)[1])
        finally:
            process.terminate()
            try:
                process.wait(timeout=10)
            except subprocess.TimeoutExpired:
                process.kill()
                process.wait()
                raise


def post(port, payload):
    connection = http.client.HTTPConnection('127.0.0.1', port, timeout=30)
    try:
        connection.request('POST', '/v1/compile', payload, {'Content-Type': 'application/json'})
        response = connection.getresponse()
        body = response.read()
        if response.status != 200:
            raise RuntimeError((response.status, body))
        return body
    finally:
        connection.close()


def measure(run, payload, reference, count, concurrency):
    def sample(_):
        start = time.perf_counter_ns()
        body = run(payload)
        elapsed = time.perf_counter_ns() - start
        verify(body, reference)
        return elapsed / 1_000_000, len(body)

    with ThreadPoolExecutor(max_workers=concurrency) as workers:
        start = time.perf_counter()
        durations, sizes = zip(*workers.map(sample, range(count)))
        elapsed = time.perf_counter() - start
    if len(set(sizes)) != 1:
        raise ValueError('同一输入的响应大小不稳定')
    return dict(response_bytes=sizes[0], p50_ms=round(percentile(durations, 50), 3),
                p95_ms=round(percentile(durations, 95), 3),
                requests_per_second=round(count / elapsed, 1))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, default=ROOT / 'target/release/metric')
    parser.add_argument('--server', type=Path)
    parser.add_argument('--reference', type=Path)
    parser.add_argument('--samples', type=int, default=30)
    args = parser.parse_args()
    if args.samples < 4:
        parser.error('至少需要四个请求')
    results = []
    with serve(args.server or args.binary.with_name('metric-server')) as port:
        for path in CASES:
            payload = path.read_bytes()
            expected = cli(args.reference or args.binary, payload, port)
            reference = json.loads(expected)
            verify(post(port, payload), reference)
            for mode, concurrency in [('cli_http', 1), ('http', 1), ('http', 4)]:
                def run(body):
                    return cli(args.binary, body, port) if mode == 'cli_http' else post(port, body)

                results.append(dict(case=path.stem, mode=mode, concurrency=concurrency,
                                    **measure(run, payload, reference, args.samples, concurrency)))
    peak = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
    print(json.dumps(dict(samples=args.samples, results=results,
                          max_child_rss_bytes=peak if sys.platform == 'darwin' else peak * 1024)))


if __name__ == '__main__':
    main()
