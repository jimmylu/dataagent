# 009 任务

- [x] T1 记录类型决策和验收，运行 `python3.14 scripts/check_specs.py`。
- [x] T2 复核基线和失败测试，运行 `cargo test --workspace --all-features --locked --no-fail-fast decimal_semantics`。
- [x] T3 实现类型标签与 Arrow 映射，核对 H901。
- [x] T4 实现类型化聚合与精确溢出检查，核对 H902、H905。
- [x] T5 实现显式舍入和精确比较，核对 H903、H904、H906。
- [x] T6 核对 H907 和本机 HTTP、CLI。
- [x] T7 运行 `python3 scripts/check.py` 并更新文档和证据。
