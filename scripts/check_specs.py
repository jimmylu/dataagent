"""检查规格结构和测试映射，不替代测试执行或人工语义审查。"""
from pathlib import Path
import re
import sys
import tomllib

ROOT = Path(__file__).resolve().parents[1]


def main():
    errors = []
    manifests = sorted((ROOT / 'specs').glob('*/spec.toml'))
    if not manifests:
        errors.append('缺少规格')
    for path in manifests:
        spec = tomllib.loads(path.read_text())
        if spec.get('status') not in {'draft', 'ready', 'implemented'}:
            errors.append(f'{path}: 非法状态')
        for name in ['spec.md', 'plan.md', 'tasks.md', 'evidence.md']:
            if not (path.parent / name).is_file():
                errors.append(f'{path}: 缺少{name}')
        ids = set()
        for item in spec.get('acceptance', []):
            if item['id'] in ids:
                errors.append(f'{path}: 重复验收ID')
            ids.add(item['id'])
            target = (ROOT / item['test_file']).resolve()
            pending = item.get('pending', False)
            if not isinstance(pending, bool):
                errors.append(f'{path}: pending必须是布尔值')
            if not target.is_relative_to(ROOT.resolve()):
                errors.append(f'{path}: 测试文件越界')
            elif pending is True:
                if spec.get('status') != 'draft':
                    errors.append(f'{path}: 只有draft允许待建测试映射')
            elif not target.is_file():
                errors.append(f'{path}: 测试文件不存在')
            elif item['test_name'] not in target.read_text():
                errors.append(f'{path}: 找不到测试名{item["test_name"]}')
        declared = set(re.findall(r'\bH\d{3,}\b', (path.parent / 'spec.md').read_text()))
        if not ids or ids != declared:
            errors.append(f'{path}: 验收映射缺失或多余 {ids ^ declared}')
    for error in errors:
        print(error, file=sys.stderr)
    print(f'规格检查: {len(manifests)}个切片，{len(errors)}个错误')
    return bool(errors)


if __name__ == '__main__':
    raise SystemExit(main())
