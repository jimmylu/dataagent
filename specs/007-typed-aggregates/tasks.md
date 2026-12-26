# 007 任务

- [x] T1 更新合同与验收映射，运行 `python3.14 scripts/check_specs.py`。
- [x] T2 建立基线与失败测试，运行 `cargo test --workspace --all-features --locked --no-fail-fast typed_aggregate`。
- [x] T3 统一聚合签名、绑定与输出类型，验证 H701、H702。
- [x] T4 验证精度、空集与行级错误，覆盖 H703、H704。
- [x] T5 验证作用域、诊断和预算，覆盖 H705、H706。
- [x] T6 对照生产零扫描与真实 HTTP、CLI，覆盖 H701、H707。
- [x] T7 运行 `python3 scripts/check.py`，记录结果并同步文档。
