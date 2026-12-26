"""检查 `#[ignore]` 登记清单与源码标注一一对应；不执行任何测试。"""
from datetime import date
from pathlib import Path
import re
import sys
import tomllib

ROOT = Path(__file__).resolve().parents[1]
REGISTRY = ROOT / 'specs' / 'ignored-tests.toml'
UNVERIFIED = '未验证'
SKIP_DIRS = {'.git', '.artifacts', '.venv', 'def', 'node_modules', 'target'}
DATE = re.compile(r'^\d{4}-\d{2}-\d{2}$')
IGNORE_START = re.compile(r'^\s*#\[ignore\b')
ATTRIBUTE = re.compile(r'^\s*#\[ignore\b(.*)\]\s*$')
REASON_TEXT = re.compile(r'^\s*=\s*"([^"]*)"\s*$')
FUNCTION = re.compile(r'^\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+(\w+)')
MODULE = re.compile(r'^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;')
PATH_ATTRIBUTE = re.compile(r'^\s*#\[path\s*=\s*"([^"]*)"\]\s*$')
ENTRY_KEYS = {'file', 'module', 'test', 'reason', 'slice', 'last_verified', 'evidence'}
OPTIONAL_KEYS = {'result'}
RESULTS = {'通过', '失败', '环境阻塞'}
REASON_KEYS = {'id', 'attribute', 'label', 'group'}
GROUPS = {'postgresql', 'doris', 'postgresql-doris', 'external-images'}
ATTRIBUTE_LOOKAHEAD = 16
PATH_LOOKBACK = 4


def rust_files():
    for path in sorted(ROOT.rglob('*.rs')):
        if SKIP_DIRS & set(path.relative_to(ROOT).parts):
            continue
        yield path


def module_dir(path):
    """返回该文件声明子模块时的查找目录。"""
    if path.name == 'mod.rs' or path.name in {'lib.rs', 'main.rs'} or path.parent.name == 'tests':
        return path.parent
    return path.with_suffix('')


def scan_ignores():
    """返回 {(相对路径, 测试名): (行号, 属性原因文本或None)} 与解析失败的记录。"""
    found = {}
    unresolved = []
    for path in rust_files():
        lines = path.read_text(encoding='utf-8').splitlines()
        relative = path.relative_to(ROOT).as_posix()
        for index, line in enumerate(lines):
            if not IGNORE_START.match(line):
                continue
            attribute = ATTRIBUTE.match(line)
            if not attribute:
                unresolved.append(f'{relative}:{index + 1}: #[ignore] 属性行无法整行解析'
                                  f'（行尾注释或多行属性），不允许静默跳过')
                continue
            reason = REASON_TEXT.match(attribute.group(1))
            name = None
            for offset in range(index + 1, min(index + ATTRIBUTE_LOOKAHEAD, len(lines))):
                function = FUNCTION.match(lines[offset])
                if function:
                    name = function.group(1)
                    break
            if name is None:
                unresolved.append(f'{relative}:{index + 1}: 无法解析被忽略的测试名')
                continue
            key = (relative, name)
            if key in found:
                unresolved.append(f'{relative}:{index + 1}: 与第{found[key][0]}行重复标注同一测试')
                continue
            found[key] = (index + 1, reason.group(1) if reason else None)
    return found, unresolved


def module_declarations():
    """返回 {子模块文件: [(声明它的文件, 模块名)]}。"""
    parents = {}
    for path in rust_files():
        lines = path.read_text(encoding='utf-8').splitlines()
        for index, line in enumerate(lines):
            declaration = MODULE.match(line)
            if not declaration:
                continue
            override = None
            for offset in range(max(0, index - PATH_LOOKBACK), index):
                attribute = PATH_ATTRIBUTE.match(lines[offset])
                if attribute:
                    override = attribute.group(1)
            if override:
                child = path.parent / override
            else:
                base = module_dir(path)
                child = base / f'{declaration.group(1)}.rs'
                if not child.is_file():
                    alternative = base / declaration.group(1) / 'mod.rs'
                    child = alternative if alternative.is_file() else child
            if child.is_file():
                parents.setdefault(child.resolve(), []).append((path.resolve(), declaration.group(1)))
    return parents


def module_paths(relative, parents):
    """返回该文件在测试二进制里的全部模块路径候选。"""
    results = set()
    seen = set()

    def walk(path, prefix):
        if path in seen:
            return
        seen.add(path)
        declarations = parents.get(path)
        if not declarations:
            results.add('::'.join(prefix))
            return
        for parent, name in declarations:
            walk(parent, [name] + prefix)

    walk((ROOT / relative).resolve(), [])
    return results


def acceptance_map():
    """返回 {(测试文件, 测试名): {切片ID}}。"""
    mapping = {}
    for manifest in sorted((ROOT / 'specs').glob('*/spec.toml')):
        spec = tomllib.loads(manifest.read_text(encoding='utf-8'))
        for item in spec.get('acceptance', []):
            mapping.setdefault((item['test_file'], item['test_name']), set()).add(spec['id'])
    return mapping


def main():
    errors = []
    if not REGISTRY.is_file():
        print(f'缺少登记清单 {REGISTRY.relative_to(ROOT)}', file=sys.stderr)
        return True
    registry = tomllib.loads(REGISTRY.read_text(encoding='utf-8'))
    if registry.get('schema') != 1:
        errors.append('清单 schema 必须为 1')

    reasons = {}
    attributes = {}
    for item in registry.get('reason', []):
        if set(item) != REASON_KEYS:
            errors.append(f'原因分类字段必须恰为 {sorted(REASON_KEYS)}：{item}')
            continue
        if not all(isinstance(item[key], str) and item[key] for key in REASON_KEYS):
            errors.append(f'原因分类字段必须是非空字符串：{item}')
            continue
        if item['group'] not in GROUPS:
            errors.append(f'原因分类 {item["id"]} 的采集分组 {item["group"]} 不在 {sorted(GROUPS)} 内')
        if item['id'] in reasons:
            errors.append(f'原因分类重复：{item["id"]}')
        if item['attribute'] in attributes:
            errors.append(f'属性文本重复：{item["attribute"]}')
        reasons[item['id']] = item
        attributes[item['attribute']] = item['id']
    if not reasons:
        errors.append('清单缺少受控的原因分类')

    code, unresolved = scan_ignores()
    errors.extend(unresolved)
    parents = module_declarations()
    mappings = acceptance_map()
    declared = {}
    for entry in registry.get('ignored_test', []):
        label = f'{entry.get("file", "?")}::{entry.get("test", "?")}'
        keys = set(entry)
        if keys - ENTRY_KEYS - OPTIONAL_KEYS or ENTRY_KEYS - keys:
            errors.append(f'{label}: 字段必须恰为 {sorted(ENTRY_KEYS)}（可另带 result）')
            continue
        if not all(isinstance(entry[key], str) for key in ENTRY_KEYS):
            errors.append(f'{label}: 字段必须都是字符串')
            continue
        verified = entry['last_verified']
        evidence = entry['evidence']
        result = entry.get('result')
        if result is not None and result not in RESULTS:
            errors.append(f'{label}: result 必须是 {sorted(RESULTS)} 之一')
        if verified != UNVERIFIED and result is None:
            errors.append(f'{label}: last_verified 不是「{UNVERIFIED}」时必须给出 result')
        if result == '环境阻塞' and verified != UNVERIFIED:
            errors.append(f'{label}: result 为环境阻塞时禁止填 last_verified')
        key = (entry['file'], entry['test'])
        if key in declared:
            errors.append(f'{label}: 清单重复登记')
        declared[key] = entry
        reason = reasons.get(entry['reason'])
        if reason is None:
            errors.append(f'{label}: 原因分类 {entry["reason"]} 不在受控枚举内')
        target = (ROOT / entry['file']).resolve()
        if not target.is_relative_to(ROOT.resolve()) or not target.is_file():
            errors.append(f'{label}: 测试文件不存在或越界')
            continue
        candidates = module_paths(entry['file'], parents)
        if entry['module'] not in candidates:
            errors.append(f'{label}: 模块路径 {entry["module"]!r} 与声明不符，候选 {sorted(candidates)}')
        if not (ROOT / 'specs' / entry['slice'] / 'spec.toml').is_file():
            errors.append(f'{label}: 切片 {entry["slice"]} 没有 spec.toml')
        owners = mappings.get(key)
        if owners and entry['slice'] not in owners:
            errors.append(f'{label}: 切片 {entry["slice"]} 不在验收映射 {sorted(owners)} 内')
        source = code.get(key)
        if source is None:
            errors.append(f'{label}: 清单有登记但源码没有 #[ignore]')
            continue
        if reason is not None and source[1] != reason['attribute']:
            errors.append(f'{label}: 源码属性文本 {source[1]!r} 与分类 {entry["reason"]} 的 {reason["attribute"]!r} 不一致')
        if source[1] is None:
            errors.append(f'{label}: 源码 #[ignore] 缺少原因文本')
        if verified != UNVERIFIED:
            if not DATE.match(verified):
                errors.append(f'{label}: 最后验证日期必须是 YYYY-MM-DD 或 {UNVERIFIED}')
            else:
                try:
                    date.fromisoformat(verified)
                except ValueError:
                    errors.append(f'{label}: 最后验证日期 {verified} 不是有效日期')
        if evidence != UNVERIFIED:
            proof = (ROOT / evidence).resolve()
            if not proof.is_relative_to(ROOT.resolve()) or not proof.is_file():
                errors.append(f'{label}: 证据链接 {evidence} 不存在或越界')
        if (verified == UNVERIFIED) != (evidence == UNVERIFIED):
            errors.append(f'{label}: 最后验证日期与证据链接必须同时为 {UNVERIFIED} 或同时给出')

    for key, (line, _) in sorted(code.items()):
        if key not in declared:
            errors.append(f'{key[0]}:{line}: 源码有 #[ignore] 但清单没有登记（测试 {key[1]}）')

    counts = {}
    for entry in declared.values():
        counts[entry['reason']] = counts.get(entry['reason'], 0) + 1
    for item in reasons.values():
        print(f'  {item["id"]}: {counts.get(item["id"], 0)} 条（{item["label"]}）')
    print(f'忽略测试登记: 源码 {len(code)} 处，清单 {len(declared)} 条，{len(reasons)} 类原因，{len(errors)} 个错误')
    for error in errors:
        print(error, file=sys.stderr)
    return bool(errors)


if __name__ == '__main__':
    raise SystemExit(main())
