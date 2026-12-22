"""按明确清单生成本机 Release 服务包或独立客户端包。"""
import argparse
import hashlib
import io
import json
from pathlib import Path
import platform
import subprocess
import tarfile
import tempfile


ROOT = Path(__file__).resolve().parents[1]
BINARIES = ('metric', 'metric-server')
# 格式 5 升级工具是 metric-catalog 的示例程序，不在 --bins 里，需要单独构建。
UPGRADE = 'catalog_upgrade'
CLIENT_FILES = {
    'integration.md': 'docs/integration.md',
    'examples/request.json': 'crates/metric-cli/tests/fixtures/request.json',
    'examples/inventory_snapshots.json': 'crates/metric-doris/src/models/inventory_snapshots.json',
    'examples/items.json': 'crates/metric-doris/src/items.json',
}
LICENSES = ('LICENSE', 'THIRD_PARTY_LICENSES.md')
FILES = {
    **CLIENT_FILES,
    'operations.md': 'docs/operations.md',
    'metric.service': 'deploy/metric.service',
    'compose.yaml': 'deploy/compose.yaml',
    **{f'sql/{name}.sql': f'crates/metric-catalog/{name}.sql'
       for name in ('schema', 'upgrade-039', 'managed', 'governance', 'upgrade-042',
                    'namespaces', 'discovery', 'external', 'external-cleanup')},
}


def package(binaries, archive, build, *, client_only=False):
    checksums = []
    with tarfile.open(archive, 'w:gz') as bundle:
        def add(name, content, executable=False):
            entry = tarfile.TarInfo(name)
            entry.size = len(content)
            entry.mode = 0o755 if executable else 0o644
            bundle.addfile(entry, io.BytesIO(content))
            checksums.append(f'{hashlib.sha256(content).hexdigest()}  {name}\n')

        for name in (('metric',) if client_only else (*BINARIES, UPGRADE)):
            add(f'bin/{name}', binaries[name].read_bytes(), executable=True)
        add('BUILD.json', (json.dumps(build, indent=2) + '\n').encode())
        for name, source in (CLIENT_FILES if client_only else FILES).items():
            add(name, (ROOT / source).read_bytes())
        for name in LICENSES:
            add(name, (ROOT / name).read_bytes())
        add('SHA256SUMS', ''.join(checksums).encode())


def output(*command):
    return subprocess.check_output(command, cwd=ROOT, text=True).strip()


def build_info(binaries, host):
    """`BUILD.json` 的内容；`programs` 只列 `binaries` 里实际存在的程序。"""
    return {
        'version': output(binaries['metric'], '--version'),
        'programs': {name: output(binaries[name], '--version') for name in BINARIES if name in binaries},
        'host': host,
        'base_commit': output('git', 'rev-parse', 'HEAD'),
        'dirty': bool(output('git', 'status', '--porcelain')),
        'rustc': output('rustc', '--version'),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--client-only', action='store_true', help='只构建和打包 metric 客户端')
    options = parser.parse_args()
    selection = ['-p', 'metric-cli'] if options.client_only else ['--workspace']
    messages = output('cargo', 'build', '--release', '--locked', *selection,
                      '--bins', '--message-format=json-render-diagnostics')
    binaries = {item['target']['name']: Path(item['executable'])
                for item in map(json.loads, messages.splitlines())
                if item.get('executable') and item['target']['name'] in BINARIES}
    if not options.client_only:
        messages = output('cargo', 'build', '--release', '--locked', '-p', 'metric-catalog',
                          '--example', UPGRADE, '--message-format=json-render-diagnostics')
        binaries.update({item['target']['name']: Path(item['executable'])
                         for item in map(json.loads, messages.splitlines())
                         if item.get('executable') and item['target']['name'] == UPGRADE})
    host = f'{platform.system().lower()}-{platform.machine()}'
    build = build_info(binaries, host)
    prefix = 'metric-cli' if options.client_only else 'metric'
    destination = ROOT / '.artifacts' / f'{prefix}-{host}.tar.gz'
    destination.parent.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=destination.parent) as directory:
        archive = Path(directory) / destination.name
        package(binaries, archive, build, client_only=options.client_only)
        archive.replace(destination)
    print(destination)


if __name__ == '__main__':
    main()
