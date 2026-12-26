"""把 cargo-about 输出里单一许可带 WITH 例外的段落改标为带例外的标识。

cargo-about 按基础许可标识给全文段落命名。声明为 `<基础许可> WITH <例外>` 的包，
段落全文已经取自包内许可文件（含例外条款），这里只改段落标题并补一行说明，不改全文。
用法：`python3 scripts/label_exception_licenses.py THIRD_PARTY_LICENSES.md`。
"""
from pathlib import Path
import re
import sys

ROW = re.compile(r'^\| `([^`]+)` \| `([^`]+)` \| `([^`]*)` \|$', re.M)
HEADING = re.compile(r'^### (.+?)：(.+)$')
SINGLE = re.compile(r'^([A-Za-z0-9.\-+]+) WITH ([A-Za-z0-9.\-+]+)$')
SOURCE = '来源：包内许可文件'


def relabel(text):
    """返回改标后的清单文本；遇到无法安全改标的情形抛 RuntimeError。"""
    exceptions = {}
    for name, version, declared in ROW.findall(text):
        match = SINGLE.match(declared)
        if match:
            exceptions[(name, version)] = match.groups()
    if not exceptions:
        return text
    lines = text.split('\n')
    labeled = set()
    index = 0
    while index < len(lines):
        heading = HEADING.match(lines[index])
        following = next((line for line in lines[index + 1:index + 3] if line), '')
        if not heading or not following.startswith('适用包：'):
            index += 1
            continue
        identifier, name = heading.groups()
        end = index + 1
        while end < len(lines) and not (HEADING.match(lines[end]) and lines[end + 1:end + 3] and
                                        next((line for line in lines[end + 1:end + 3] if line), '')
                                        .startswith('适用包：')):
            end += 1
        block = lines[index:end]
        packages = [tuple(item.split(' ', 1)) for item in re.findall(r'`([^`]+)`', following)]
        labeled.update(item for item in packages
                       if item in exceptions and ' WITH '.join(exceptions[item]) == identifier)
        marked = [item for item in packages if exceptions.get(item, (None,))[0] == identifier]
        if marked:
            if len(marked) != len(packages):
                raise RuntimeError(f'{" ".join(marked[0])} 与其他包共用 {identifier} 段落，需人工处理')
            if SOURCE not in block:
                raise RuntimeError(f'{" ".join(marked[0])} 的 {identifier} 段落不是包内许可文件，需人工处理')
            exception = exceptions[marked[0]][1]
            lines[index] = f'### {identifier} WITH {exception}：{name}（含 {exception} 例外条款）'
            lines.insert(index + block.index(following) + 1,
                         f'\n声明为 `{identifier} WITH {exception}`；本段全文取自该包源目录的许可文件，含例外条款。')
            labeled.update(marked)
            end += 1
        index = end
    missing = set(exceptions) - labeled
    if missing:
        raise RuntimeError('以下包没有可改标的段落：' + '、'.join(' '.join(item) for item in sorted(missing)))
    return '\n'.join(lines)


def main():
    path = Path(sys.argv[1])
    text = path.read_text()
    updated = relabel(text)
    if updated != text:
        path.write_text(updated)


if __name__ == '__main__':
    try:
        main()
    except (RuntimeError, IndexError) as error:
        print(error, file=sys.stderr)
        raise SystemExit(1)
