# 013 任务

- [x] T1 规格与基线，运行 `python3.14 scripts/check_specs.py`。
- [x] T2 验收失败，运行 `cargo test --workspace --all-features --locked --test doris_sql_emitter`。
- [x] T3 快照与阻断，验证 H1307。
- [x] T4 来源和参数，验证 H1301、H1302。
- [x] T5 类型化表达式与聚合，验证 H1303—H1305。
- [x] T6 排序、限制与稳定性，验证 H1306 和全部专项。
- [x] T7 文档、证据与 `python3 scripts/check.py`。
- [x] T8 依据 014 实测修复逐步受检算术和计数结果验证，验证 H1308、H1309。
