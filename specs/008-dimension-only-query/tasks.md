# 008 任务

- [x] T1 明确合同和映射，运行 `python3.14 scripts/check_specs.py`。
- [x] T2 记录 007 基线，运行 `cargo test --workspace --all-features --locked --no-fail-fast dimension_only` 验证旧行为。
- [x] T3 修改消费查询绑定，执行 H801、H802。
- [x] T4 核对 H803 过滤、排序、空集和未选度量。
- [x] T5 验证 H804、H805 错误边界。
- [x] T6 对照 H806 及真实 HTTP、CLI。
- [x] T7 运行 `python3 scripts/check.py`，记录证据并更新产品文档。
