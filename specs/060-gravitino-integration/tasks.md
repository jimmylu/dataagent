# 任务

实现基线 `084dc95`。

| 任务 | 写入归属 | 验证 | 状态 |
|---|---|---|---|
| 真实服务探测与规格 | `specs/060-gravitino-integration/` | `scripts/check_specs.py` | [x] |
| H6001 类型文本与对照 | `crates/metric-providers/src/gravitino/types.rs` | `cargo test --locked -p metric-providers gravitino_types` | [x] |
| 回环脚本 HTTP 服务 | `crates/test-support/http.rs`、`crates/test-support/gravitino.rs` | 被 H6002、H6003、H6005 引入 | [x] |
| H6002 传输规则 | `crates/metric-providers/src/transport.rs`、`crates/metric-tls/src/lib.rs`、`crates/metric-providers/tests/transport.rs` | `cargo test --locked -p metric-providers --test transport` | [x] |
| H6003 Gravitino 适配器 | `crates/metric-providers/src/gravitino.rs`、`crates/metric-providers/tests/gravitino.rs` | `cargo test --locked -p metric-providers --test gravitino` | [x] |
| H6004 部署配置 | `crates/metric-providers/src/config.rs`、`crates/metric-catalog/src/provider.rs`（`binding`） | `cargo test --locked -p metric-providers provider_config` | [x] |
| 目录层入口与授权 | `crates/metric-catalog/src/sync.rs`、`src/lib.rs`、`src/store/external.rs` | H6005 | [x] |
| HTTP、SDK、CLI、服务端装配 | `crates/metric-api/src/catalog/external.rs`、`crates/metric-client/src/model.rs`、`crates/metric-cli/src/model.rs`、`crates/metric-server/src/providers.rs` | H6005 | [x] |
| H6005 全链路（脚本化远端） | `crates/metric-cli/tests/catalog/governance/external.rs` | `cargo test --locked -p metric-cli --test catalog external_entries -- --ignored` | [x] |
| H6006 真实 Gravitino 与 Doris | `crates/metric-cli/tests/catalog/governance/external.rs` | `cargo test --locked -p metric-cli --test catalog gravitino_live -- --ignored` | [x] |
| 文档与证据 | `docs/integration.md`、`docs/operations.md`、`docs/PROJECT.md`、M9 README、`evidence.md` | `python3 scripts/check.py` | [x] |
