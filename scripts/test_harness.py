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
    def test_stock_backup(self):
        import systemd_drill

        row = "1\t10\t2024-02-28\t1\t3\t3.20"
        sample = '\n'.join([row] * 3)
        self.assertEqual(systemd_drill.stock_values(sample).count("'2024-02-28'"), 3)
        for invalid in [row, sample + ';', sample.replace('3.20', '3.201'), sample + '\n' + row]:
            with self.assertRaises(RuntimeError):
                systemd_drill.stock_values(invalid)

    def test_systemd_drill(self):
        import systemd_drill

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            with self.assertRaises(RuntimeError):
                systemd_drill.require_lab(root)
            for name in ['.dockerenv', 'run/metric-disposable', 'proc/1/comm', 'proc/net/route']:
                path = root / name
                path.parent.mkdir(exist_ok=True, parents=True)
                path.touch()
            (root / 'proc/1/comm').write_text('systemd\n')
            (root / 'proc/net/route').write_text('Iface Destination\neth0 00000000\n')
            with self.assertRaises(RuntimeError):
                systemd_drill.require_lab(root)
            (root / 'proc/net/route').write_text('Iface Destination\n')
            systemd_drill.require_lab(root)
            (root / 'etc/metric').mkdir(parents=True)
            (root / 'etc/metric/managed.env').touch()
            with self.assertRaises(RuntimeError):
                systemd_drill.require_lab(root)

    def test_advisory_policy(self):
        root = Path(__file__).resolve().parents[1]
        workflow = (root / '.github/workflows/security.yml').read_text()
        self.assertIn('cargo audit --file Cargo.lock --deny unsound\n', workflow)
        self.assertNotIn('--ignore', workflow)
        # 停维警告可见依赖 cargo-audit 的默认 informational_warnings；收窄该列表的配置会让三项警告从日志消失
        self.assertFalse((root / 'audit.toml').exists())
        self.assertFalse((root / '.cargo/audit.toml').exists())

    def test_managed_load(self):
        import managed_load

        expected = dict(model='inventory_metrics', query_name='regional', publication=3,
                        revision=1, binding_version=7, schema=[{'name': 'units'}], rows=[['12']])
        actual = dict(expected, query_id='first')
        self.assertTrue(managed_load.matches(expected, 'first', actual))
        for drift in [dict(rows=[['13']]), dict(schema=[]), dict(revision=2), dict(revision=True),
                      dict(binding_version=8), dict(publication=1), dict(query_id='other')]:
            self.assertFalse(managed_load.matches(expected, 'first', actual | drift))
        self.assertFalse(managed_load.success({}))
        self.assertFalse(managed_load.success({'ok': 3, '503': 1}))
        self.assertTrue(managed_load.success({'ok': 4}))
        self.assertEqual(managed_load.percentile({100: 95, 500: 5}, 95), 100)
        self.assertEqual(managed_load.percentile({100: 95, 500: 5}, 99), 500)
        with (patch.object(managed_load, 'query', return_value='503') as query,
              contextlib.redirect_stdout(io.StringIO())):
            self.assertFalse(managed_load.measure(8080, 'unused', expected, 1, 1, 1))
            query.assert_called_once()

    def test_client_package(self):
        import hashlib
        import tarfile
        import package_service

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            archive = root / 'client.tar.gz'
            binary = root / 'metric'
            binary.write_bytes(b'client')
            package_service.package({'metric': binary}, archive, {'version': 'test'}, client_only=True)
            with tarfile.open(archive) as bundle:
                files = {'bin/metric', 'BUILD.json', 'integration.md', 'examples/request.json',
                         'examples/inventory_snapshots.json', 'examples/items.json'}
                self.assertEqual(set(bundle.getnames()),
                                 files | {'SHA256SUMS', *package_service.LICENSES})
                self.assertTrue(bundle.getmember('bin/metric').mode & 0o111)
                checksums = {f'{hashlib.sha256(bundle.extractfile(name).read()).hexdigest()}  {name}'
                             for name in files | set(package_service.LICENSES)}
                self.assertEqual(set(bundle.extractfile('SHA256SUMS').read().decode().splitlines()), checksums)

    def test_service_package(self):
        import hashlib
        import json
        import tarfile
        import package_service

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            binaries = {}
            for name in ['metric', 'metric-server', 'catalog_upgrade']:
                binary = root / name
                binary.write_bytes(name.encode())
                binary.chmod(0o755)
                binaries[name] = binary
            (root / '.env').write_text('private')
            archive = root / 'service.tar.gz'
            package_service.package(binaries, archive, {'version': 'test'})
            with tarfile.open(archive) as bundle:
                names = set(bundle.getnames())
                self.assertEqual(names, {'bin/metric', 'bin/metric-server', 'bin/catalog_upgrade',
                                         'SHA256SUMS', 'BUILD.json', *package_service.LICENSES,
                                         *package_service.FILES})
                for name in binaries:
                    self.assertTrue(bundle.getmember(f'bin/{name}').mode & 0o111)
                    self.assertEqual(bundle.extractfile(f'bin/{name}').read(), name.encode())
                self.assertIn(b'/bin/metric-server --enable-catalog', bundle.extractfile('metric.service').read())
                self.assertIn('sql/upgrade-042.sql', names)
                self.assertIn('examples/inventory_snapshots.json', names)
                inventory = json.load(bundle.extractfile('examples/inventory_snapshots.json'))
                columns = []
                for column in inventory['catalog']['tables'][0]['columns']:
                    kind = column['type'].upper().replace('INT64', 'BIGINT')
                    nullable = 'NULL' if column['nullable'] else 'NOT NULL'
                    columns.append(f"{column['name']} {kind} {nullable}")
                handbook = ' '.join(bundle.extractfile('operations.md').read().decode().split())
                ddl = 'CREATE TABLE readonly_lab.stock_detail ( ' + ', '.join(columns) + ' )'
                self.assertTrue(ddl in handbook, f'库存建表示例应符合 {ddl}')
                manifest = bundle.extractfile('SHA256SUMS').read().decode().splitlines()
                expected = {f'{hashlib.sha256(bundle.extractfile(name).read()).hexdigest()}  {name}'
                            for name in names - {'SHA256SUMS'}}
                self.assertEqual(set(manifest), expected)
                for name in ('namespaces', 'discovery', 'external', 'external-cleanup'):
                    entry = f'sql/{name}.sql'
                    source = package_service.ROOT / 'crates/metric-catalog' / f'{name}.sql'
                    digest = hashlib.sha256(source.read_bytes()).hexdigest()
                    self.assertIn(entry, names)
                    self.assertIn(f'{digest}  {entry}', manifest)

    def test_build_info_lists_only_present_programs(self):
        import package_service

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            binaries = {}
            for name in ['metric', 'metric-server', 'catalog_upgrade']:
                binary = root / name
                binary.write_text(f'#!/bin/sh\necho "{name} 0.2.0"\n')
                binary.chmod(0o755)
                binaries[name] = binary
            # 客户端包只构建 metric：programs 不能要求 metric-server。
            client = package_service.build_info({'metric': binaries['metric']}, 'test-host')
            self.assertEqual(client['version'], 'metric 0.2.0')
            self.assertEqual(client['programs'], {'metric': 'metric 0.2.0'})
            self.assertEqual(client['host'], 'test-host')
            # 服务包三个程序都在，programs 仍是两个主程序。
            service = package_service.build_info(binaries, 'test-host')
            self.assertEqual(service['version'], 'metric 0.2.0')
            self.assertEqual(service['programs'], {'metric': 'metric 0.2.0',
                                                   'metric-server': 'metric-server 0.2.0'})
            for build in (client, service):
                self.assertEqual(set(build), {'version', 'programs', 'host', 'base_commit', 'dirty', 'rustc'})
                self.assertRegex(build['base_commit'], r'^[0-9a-f]{40}$')
                self.assertIsInstance(build['dirty'], bool)
                self.assertTrue(build['rustc'].startswith('rustc '))

    def test_package_licenses(self):
        import hashlib
        import tarfile
        import package_service

        expected = {}
        for name in ('LICENSE', 'THIRD_PARTY_LICENSES.md'):
            source = package_service.ROOT / name
            self.assertTrue(source.is_file(), f'仓库应包含 {name}')
            expected[name] = hashlib.sha256(source.read_bytes()).hexdigest()
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            binary = root / 'metric'
            binary.write_bytes(b'client')
            for client_only in (True, False):
                binaries = {'metric': binary}
                if not client_only:
                    binaries.update({'metric-server': binary, 'catalog_upgrade': binary})
                archive = root / ('client.tar.gz' if client_only else 'service.tar.gz')
                package_service.package(binaries, archive, {'version': 'test'}, client_only=client_only)
                with tarfile.open(archive) as bundle:
                    names = set(bundle.getnames())
                    manifest = bundle.extractfile('SHA256SUMS').read().decode().splitlines()
                    for name, digest in expected.items():
                        with self.subTest(client_only=client_only, name=name):
                            self.assertIn(name, names)
                            self.assertEqual(hashlib.sha256(bundle.extractfile(name).read()).hexdigest(), digest)
                            self.assertIn(f'{digest}  {name}', manifest)

    def test_label_exception_licenses(self):
        import label_exception_licenses

        text = """# 第三方许可清单

## 包与许可声明

| 包 | 版本 | 许可声明 |
|---|---|---|
| `alpha` | `1.0.0` | `Apache-2.0 WITH LLVM-exception` |
| `beta` | `2.0.0` | `MIT OR Apache-2.0` |

## 许可全文

### Apache-2.0：Apache License 2.0

适用包：`alpha 1.0.0`

来源：包内许可文件

```text
alpha text
```

### MIT：MIT License

适用包：`beta 2.0.0`

来源：包内许可文件

```text
beta text
```
"""
        updated = label_exception_licenses.relabel(text)
        self.assertIn('### Apache-2.0 WITH LLVM-exception：Apache License 2.0（含 LLVM-exception 例外条款）\n'
                      '\n适用包：`alpha 1.0.0`\n'
                      '\n声明为 `Apache-2.0 WITH LLVM-exception`；本段全文取自该包源目录的许可文件，含例外条款。\n'
                      '\n来源：包内许可文件\n', updated)
        self.assertNotIn('### Apache-2.0：', updated)
        self.assertIn('### MIT：MIT License\n\n适用包：`beta 2.0.0`\n', updated)
        self.assertEqual(updated.count('alpha text'), 1)
        self.assertEqual(updated.count('beta text'), 1)
        self.assertEqual(label_exception_licenses.relabel(updated), updated)
        mixed = text.replace('适用包：`alpha 1.0.0`', '适用包：`alpha 1.0.0`、`beta 2.0.0`')
        with self.assertRaisesRegex(RuntimeError, 'alpha 1.0.0'):
            label_exception_licenses.relabel(mixed)
        canonical = text.replace('适用包：`alpha 1.0.0`\n\n来源：包内许可文件',
                                 '适用包：`alpha 1.0.0`\n\n来源：SPDX 标准文本（包内没有对应许可文件）')
        with self.assertRaisesRegex(RuntimeError, 'alpha 1.0.0'):
            label_exception_licenses.relabel(canonical)
        with self.assertRaisesRegex(RuntimeError, 'alpha 1.0.0'):
            label_exception_licenses.relabel(text.replace('适用包：`alpha 1.0.0`', '适用包：`beta 2.0.0`'))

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
