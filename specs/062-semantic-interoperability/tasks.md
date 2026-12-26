# 任务

实现基线为 061 的提交。

| 任务 | 写入归属 | 验证 | 状态 |
|---|---|---|---|
| Gravitino 2.0.0 语义模型接口探测与样本导出 | `crates/metric-interop/tests/fixtures/gravitino/`、`evidence.md` | 证据中的探测记录 | [x] |
| 差分用例与 Spark 4.3.0 参考结果 | `validation/interop/` | `validation/README.md` 的重跑命令 | [x] |
| 规格 | `specs/062-semantic-interoperability/` | `scripts/check_specs.py` | [x] |
| H6201 差分对照 | `crates/metric-interop/tests/differential.rs` | `cargo test --locked -p metric-interop --test differential reference_differential` | [x] |
| 文档读取 | `crates/metric-interop/src/document.rs` | `cargo test --locked -p metric-interop --lib reads_restricted_tree` | [x] |
| 规则目录与表达式规则 | `crates/metric-interop/src/{rules,expression}.rs` | `cargo test --locked -p metric-interop --lib classifies` | [x] |
| H6202 Metric View 评估与差分一致 | `crates/metric-interop/src/unity.rs`、`tests/differential.rs` | `cargo test --locked -p metric-interop --test differential assessment_matches_differential` | [x] |
| H6203 Metric View 结构样本 | `crates/metric-interop/tests/samples.rs`、`tests/fixtures/unity/` | `cargo test --locked -p metric-interop --test samples metric_view_samples` | [x] |
| H6204 Ossie 评估 | `crates/metric-interop/src/ossie.rs`、`tests/fixtures/{ossie,gravitino}/` | `cargo test --locked -p metric-interop --test samples ossie_samples` | [x] |
| H6205 规则目录与支持矩阵 | `crates/metric-interop/tests/catalog.rs`、`docs/semantic-interop.md` | `cargo test --locked -p metric-interop --test catalog` | [x] |
| H6206 HTTP 入口 | `crates/metric-api/src/lib.rs`、`crates/metric-api/tests/assess.rs`、`crates/metric-api/src/tests.rs` | `cargo test --locked -p metric-api --test assess`、`--lib assess_shares_compiler_capacity` | [x] |
| H6207 SDK 与 CLI | `crates/metric-client/src/lib.rs`、`crates/metric-cli/src/{main.rs,input.rs}`、`crates/metric-cli/tests/assess.rs` | `cargo test --locked -p metric-cli --test assess` | [x] |
| 文档与证据 | `docs/semantic-interop.md`、`docs/integration.md`、`docs/PROJECT.md`、`validation/README.md`、M9 README、`evidence.md` | `python3 scripts/check.py` | [x] |
