"""验证规格门禁能拒绝缺失和越界证据。"""
import contextlib
import importlib.util
import io
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import check


def load_checker():
    spec = importlib.util.spec_from_file_location('checker', Path(__file__).with_name('check_specs.py'))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class HarnessTests(unittest.TestCase):
    def test_compile_benchmark(self):
        import benchmark_compile
        self.assertEqual(benchmark_compile.percentile([3, 1, 2, 4], 50), 2)
        self.assertEqual(benchmark_compile.percentile([3, 1, 2, 4], 95), 4)
        benchmark_compile.verify(b'{"output_schema":[]}', {"output_schema": []})
        with self.assertRaises(ValueError):
            benchmark_compile.verify(b'{"error":"unavailable"}', {"output_schema": []})
        bodies = iter([b'{}', b'{ }'])
        with self.assertRaisesRegex(ValueError, '大小不稳定'):
            benchmark_compile.measure(lambda _: next(bodies), b'', {}, 2, 1)

    def test_gate_build_environment(self):
        keys = ['CARGO_INCREMENTAL', 'CARGO_PROFILE_DEV_DEBUG', 'CARGO_PROFILE_TEST_DEBUG']
        for actions in ['true', 'false']:
            with self.subTest(actions=actions), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                env = dict.fromkeys(keys, '1')
                env['GITHUB_ACTIONS'] = actions
                with (patch.object(check, 'ROOT', root), patch.dict(os.environ, env),
                      patch.object(check.subprocess, 'Popen') as popen,
                      contextlib.redirect_stdout(io.StringIO())):
                    process = popen.return_value.__enter__.return_value
                    process.stdout = []
                    process.wait.side_effect = [0, 0, 0, 0, 101]
                    self.assertEqual(check.main(), 101)
                    self.assertEqual(popen.call_count, 5)
                    command = popen.call_args
                    self.assertEqual(command.args[0], ['cargo', 'test', '--workspace', '--all-features', '--locked'])
                    for key in keys:
                        self.assertEqual(command.kwargs['env'][key], '0' if actions == 'true' else '1')
                        self.assertEqual(os.environ[key], '1')
                log = (root / '.artifacts' / 'check.log').read_text()
                self.assertIn('exit=101', log)
                self.assertIn('disk_free_bytes=', log)

    def check_mapping(self, status, pending, test_file='tests/future.rs', exists=False,
                      declared='H101', mapped='H101'):
        with tempfile.TemporaryDirectory() as directory:
            checker = load_checker()
            checker.ROOT = Path(directory)
            spec = checker.ROOT / 'specs' / '001'
            spec.mkdir(parents=True)
            for name in ['spec.md', 'plan.md', 'tasks.md', 'evidence.md']:
                (spec / name).write_text(declared)
            (spec / 'spec.toml').write_text(
                f'id="001"\nstatus="{status}"\n[[acceptance]]\nid="{mapped}"\n'
                f'pending={str(pending).lower()}\n'
                f'test_file="{test_file}"\ntest_name="future_contract"\n'
            )
            if exists:
                target = checker.ROOT / test_file
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_text('fn future_contract() {}')
            with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
                return checker.main()

    def test_four_digit_acceptance_ids_require_exact_mapping(self):
        self.assertFalse(self.check_mapping('ready', False, exists=True,
                                            declared='H1001', mapped='H1001'))
        self.assertTrue(self.check_mapping('ready', False, exists=True,
                                           declared='H101 H1001'))

    def test_draft_allows_explicit_pending_mapping(self):
        self.assertFalse(self.check_mapping('draft', True))

    def test_ready_and_implemented_reject_pending_mapping(self):
        for status in ['ready', 'implemented']:
            with self.subTest(status=status):
                self.assertTrue(self.check_mapping(status, True, exists=True))

    def test_draft_pending_mapping_cannot_escape_workspace(self):
        self.assertTrue(self.check_mapping('draft', True, test_file='../outside.rs'))

    def test_draft_still_checks_non_pending_mapping(self):
        self.assertTrue(self.check_mapping('draft', False))

    def test_gate_rejects_missing_specifications(self):
        with tempfile.TemporaryDirectory() as directory:
            checker = load_checker()
            checker.ROOT = Path(directory)
            with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
                self.assertTrue(checker.main())

    def test_gate_rejects_evidence_outside_workspace(self):
        with tempfile.TemporaryDirectory() as directory:
            checker = load_checker()
            checker.ROOT = Path(directory)
            spec = checker.ROOT / 'specs' / '001'
            spec.mkdir(parents=True)
            for name in ['spec.md', 'plan.md', 'tasks.md', 'evidence.md']:
                (spec / name).write_text('H001')
            (spec / 'spec.toml').write_text('id="001"\nstatus="ready"\n[[acceptance]]\nid="H001"\ntest_file="../outside.rs"\ntest_name="test"\n')
            with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
                self.assertTrue(checker.main())


if __name__ == '__main__':
    unittest.main()
