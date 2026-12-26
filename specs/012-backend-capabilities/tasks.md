# 012 任务

- [x] T1 规划。核对 011 基线、实际计划与历史探针，写明候选方式、证据等级、输入前提和验收映射。用 `python3.14 scripts/check_specs.py` 检查草案。
- [x] T2 失败测试。先在 `crates/metric-compiler/tests/backend_capabilities.rs` 建立 H1201、H1203 和 H1205。运行 `cargo test -p metric-compiler --locked --test backend_capabilities`，区分缺接口、夹具错误和行为失败。后续每项同样先补对应失败断言。
- [x] T3 计划依赖。为 H1201、H1202 实现只读入口、来源映射、JOIN 与依赖遍历。运行 T2 专项，核对零扫描、排序稳定性和无关列。
- [x] T4 运算语义。为 H1203、H1204 关联行级、聚合及聚合后信息，核对精度与共享聚合。运行 T2 专项及 `cargo test -p metric-compiler --locked --test sql_source`。
- [x] T5 后端判断。为 H1205—H1207 实现 Doris 提示、数据前提和策略归并。运行 T2 专项及 `cargo test -p metric-compiler --locked --lib backend::tests`，逐例检查归并矩阵。
- [x] T6 入口与执行回归。为 H1208 执行同一内存计划，对照 `cargo test -p metric-cli --locked --test compile` 与 `cargo test -p metric-api --locked`。用 T2 专项复核全部集成断言。实际测试全部建立后移除 `pending`，转 `ready`。
- [x] T7 验收。运行 `python3 scripts/check.py`，核对所有映射及未验证路径，更新项目边界、路线图和验收证据。通过后才转 `implemented`。
