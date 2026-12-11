"""本地和CI共用门禁；保留实际命令与退出状态。"""
import os
from pathlib import Path
import subprocess
import sys
import shutil

if sys.version_info < (3, 11):
    for candidate in ('python3.14', 'python3.13', 'python3.12', 'python3.11'):
        interpreter = shutil.which(candidate)
        if interpreter:
            os.execv(interpreter, [interpreter, str(Path(__file__).resolve()), *sys.argv[1:]])
    raise SystemExit('需要Python 3.11+；请安装后重新运行。')

ROOT = Path(__file__).resolve().parents[1]


def main():
    commands = [
        [sys.executable, 'scripts/test_harness.py'],
        [sys.executable, 'scripts/check_specs.py'],
        ['cargo', 'fmt', '--all', '--check'],
        ['cargo', 'clippy', '--workspace', '--all-targets', '--all-features', '--locked', '--', '-D', 'warnings'],
        ['cargo', 'test', '--workspace', '--all-features', '--locked'],
        ['cargo', 'doc', '--workspace', '--no-deps', '--locked'],
    ]
    output = ROOT / '.artifacts'
    output.mkdir(exist_ok=True)
    env = {**os.environ, 'RUSTDOCFLAGS': '-D warnings', 'CARGO_TERM_COLOR': 'never'}
    with (output / 'check.log').open('w') as log:
        for command in commands:
            title = '$ ' + ' '.join(command)
            print(title, flush=True)
            log.write(title + '\n')
            with subprocess.Popen(command, cwd=ROOT, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True) as process:
                for line in process.stdout:
                    print(line, end='')
                    log.write(line)
                code = process.wait()
            log.write(f'exit={code}\n')
            log.flush()
            if code:
                return code
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
