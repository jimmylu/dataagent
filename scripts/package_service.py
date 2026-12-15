"""构建本机 Release 服务，按明确清单生成独立交付包。"""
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
FILES = {
    'operations.md': 'docs/operations.md',
    'integration.md': 'docs/integration.md',
    'metric.service': 'deploy/metric.service',
    'examples/request.json': 'crates/metric-cli/tests/fixtures/request.json',
    'examples/inventory_snapshots.json': 'crates/metric-doris/src/models/inventory_snapshots.json',
    'examples/items.json': 'crates/metric-doris/src/items.json',
    **{f'sql/{name}.sql': f'crates/metric-catalog/{name}.sql'
       for name in ('schema', 'upgrade-039', 'managed', 'governance', 'upgrade-042')},
}


def package(binaries, archive, build):
    checksums = []
    with tarfile.open(archive, 'w:gz') as bundle:
        def add(name, content, executable=False):
            entry = tarfile.TarInfo(name)
            entry.size = len(content)
            entry.mode = 0o755 if executable else 0o644
            bundle.addfile(entry, io.BytesIO(content))
            checksums.append(f'{hashlib.sha256(content).hexdigest()}  {name}\n')

        for name in BINARIES:
            add(f'bin/{name}', binaries[name].read_bytes(), executable=True)
        add('BUILD.json', (json.dumps(build, indent=2) + '\n').encode())
        for name, source in FILES.items():
            add(name, (ROOT / source).read_bytes())
        add('SHA256SUMS', ''.join(checksums).encode())


def output(*command):
    return subprocess.check_output(command, cwd=ROOT, text=True).strip()


def main():
    messages = output('cargo', 'build', '--release', '--locked', '--workspace',
                      '--bins', '--message-format=json-render-diagnostics')
    binaries = {item['target']['name']: Path(item['executable'])
                for item in map(json.loads, messages.splitlines())
                if item.get('executable') and item['target']['name'] in BINARIES}
    host = f'{platform.system().lower()}-{platform.machine()}'
    build = {
        'version': output(binaries['metric'], '--version'),
        'programs': {name: output(binaries[name], '--version') for name in BINARIES},
        'host': host,
        'base_commit': output('git', 'rev-parse', 'HEAD'),
        'dirty': bool(output('git', 'status', '--porcelain')),
        'rustc': output('rustc', '--version'),
    }
    destination = ROOT / '.artifacts' / f'metric-{host}.tar.gz'
    destination.parent.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=destination.parent) as directory:
        archive = Path(directory) / destination.name
        package(binaries, archive, build)
        archive.replace(destination)
    print(destination)


if __name__ == '__main__':
    main()
