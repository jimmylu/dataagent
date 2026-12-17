# 任务

实现基线为 060 的提交。

| 任务 | 写入归属 | 验证 | 状态 |
|---|---|---|---|
| 真实服务探测与规格 | `specs/061-unity-catalog-integration/` | `scripts/check_specs.py` | [x] |
| H6101 表描述到记录 | `crates/metric-providers/src/unity/record.rs` | `cargo test --locked -p metric-providers unity_records` | [x] |
| H6102 传输层协议区分与查询参数 | `crates/metric-providers/src/transport.rs`、`crates/metric-providers/tests/transport.rs` | `cargo test --locked -p metric-providers --test transport` | [x] |
| 脚本化 Unity Catalog 响应 | `crates/test-support/unity.rs` | 被 H6103、H6105 引入 | [x] |
| H6103 Unity Catalog 适配器 | `crates/metric-providers/src/unity.rs`、`crates/metric-providers/tests/unity.rs` | `cargo test --locked -p metric-providers --test unity` | [x] |
| H6104 部署配置 | `crates/metric-providers/src/config.rs` | `cargo test --locked -p metric-providers unity_config provider_config` | [x] |
| 外部描述投影 | `crates/metric-api/src/catalog/external.rs` | H6105；H6005 的键集合断言不变 | [x] |
| H6105 全链路（脚本化远端） | `crates/metric-cli/tests/catalog/governance/external/unity.rs` | `cargo test --locked -p metric-cli --test catalog unity_entries -- --ignored` | [x] |
| H6106 真实 Unity Catalog | 同上 | `cargo test --locked -p metric-cli --test catalog unity_live -- --ignored` | [x] |
| 文档与证据 | `docs/integration.md`、`docs/operations.md`、`docs/PROJECT.md`、M9 README、`evidence.md` | `python3 scripts/check.py` | [x] |
