"""`scripts/check_ignored_tests.py` 的反向场景自测：不允许静默通过的写法必须报错。"""
import contextlib
import importlib.util
import io
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent / 'check_ignored_tests.py'
SPEC = importlib.util.spec_from_file_location('check_ignored_tests', SCRIPT)
MODULE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MODULE)

REGISTERED_SOURCE = '''#[test]
#[ignore = "requires demo"]
fn registered_case() {}
'''

TRAILING_COMMENT_SOURCE = REGISTERED_SOURCE + '''
#[test]
#[ignore = "requires demo"] // 行尾注释
fn trailing_comment_case() {}
'''

MULTILINE_SOURCE = REGISTERED_SOURCE + '''
#[test]
#[ignore =
    "requires demo"]
fn multiline_case() {}
'''


def registry(result=None, last_verified='未验证', evidence='未验证'):
    lines = [
        'schema = 1',
        '',
        '[[reason]]',
        'id = "demo-reason"',
        'attribute = "requires demo"',
        'label = "演示"',
        'group = "postgresql"',
        '',
        '[[ignored_test]]',
        'file = "crates/demo/tests/demo.rs"',
        'module = ""',
        'test = "registered_case"',
        'reason = "demo-reason"',
        'slice = "001-demo"',
        f'last_verified = "{last_verified}"',
        f'evidence = "{evidence}"',
    ]
    if result is not None:
        lines.append(f'result = "{result}"')
    return '\n'.join(lines) + '\n'


def run(source=REGISTERED_SOURCE, manifest=None):
    """在临时仓库根上跑一次校验，返回 (是否失败, stdout, stderr)。"""
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        (root / 'specs' / '001-demo').mkdir(parents=True)
        (root / 'specs' / '001-demo' / 'spec.toml').write_text('id = "001-demo"\n', encoding='utf-8')
        (root / 'specs' / 'ignored-tests.toml').write_text(manifest or registry(), encoding='utf-8')
        target = root / 'crates' / 'demo' / 'tests'
        target.mkdir(parents=True)
        (target / 'demo.rs').write_text(source, encoding='utf-8')
        MODULE.ROOT = root
        MODULE.REGISTRY = root / 'specs' / 'ignored-tests.toml'
        out = io.StringIO()
        err = io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            failed = MODULE.main()
        return failed, out.getvalue(), err.getvalue()


class CheckIgnoredTestsTests(unittest.TestCase):
    def test_registered_source_passes(self):
        failed, _, err = run()
        self.assertFalse(failed, err)

    def test_trailing_comment_must_fail(self):
        failed, _, err = run(TRAILING_COMMENT_SOURCE)
        self.assertTrue(failed)
        self.assertIn('无法整行解析', err)
        self.assertIn('crates/demo/tests/demo.rs:6:', err)

    def test_multiline_attribute_must_fail(self):
        failed, _, err = run(MULTILINE_SOURCE)
        self.assertTrue(failed)
        self.assertIn('无法整行解析', err)
        self.assertIn('crates/demo/tests/demo.rs:6:', err)

    def test_verified_without_result_must_fail(self):
        failed, _, err = run(manifest=registry(last_verified='2026-12-01',
                                               evidence='specs/001-demo/evidence.md'))
        self.assertTrue(failed)
        self.assertIn('必须给出 result', err)

    def test_environment_blocked_with_date_must_fail(self):
        failed, _, err = run(manifest=registry(result='环境阻塞', last_verified='2026-12-01',
                                               evidence='specs/001-demo/evidence.md'))
        self.assertTrue(failed)
        self.assertIn('禁止填 last_verified', err)

    def test_unknown_result_must_fail(self):
        failed, _, err = run(manifest=registry(result='大概通过'))
        self.assertTrue(failed)
        self.assertIn('result 必须是', err)


if __name__ == '__main__':
    unittest.main()
