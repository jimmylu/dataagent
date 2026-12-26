# 任务

实现基线为 062 的提交。

| 任务 | 写入归属 | 验证 | 状态 |
|---|---|---|---|
| 规格与计划 | `specs/063-catalog-acceptance/` | `scripts/check_specs.py` | [x] |
| 服务包加入升级工具 | `scripts/package_service.py`、`scripts/test_harness.py` | `scripts/test_harness.py` 的 `test_service_package` | [x] |
| 升级工具取得方式文档 | `docs/operations.md`、`README.md` | 人工核对 | [x] |
| 验收公共夹具 | `crates/metric-cli/tests/catalog/acceptance.rs` | 编译 | [x] |
| H6306 边界 | `crates/metric-cli/tests/catalog/acceptance/boundary.rs` | `cargo test --locked -p metric-cli --test catalog external_integrations_stay_optional` | [x] |
| H6302 独立部署升级恢复 | `crates/metric-cli/tests/catalog/acceptance/upgrade.rs` | `cargo test --locked -p metric-cli --test catalog packaged_upgrade_and_restore -- --ignored --nocapture` || [x] |
| H6303 目录规模 | `crates/metric-cli/tests/catalog/acceptance/scale.rs` | `cargo test --locked -p metric-cli --test catalog catalog_scale -- --ignored --nocapture` || [x] |
| H6304 故障隔离与恢复 | `crates/metric-cli/tests/catalog/acceptance/isolation.rs` | `cargo test --locked -p metric-cli --test catalog fault_isolation -- --ignored --nocapture` || [x] |
| H6305 审计与运行观测 | `crates/metric-cli/tests/catalog/acceptance/observability.rs` | `cargo test --locked -p metric-cli --test catalog audit_and_status -- --ignored --nocapture` | [x] |
| H6301 端到端正确性 | `crates/metric-cli/tests/catalog/acceptance/end_to_end.rs` | `cargo test --locked -p metric-cli --test catalog stock_detail_end_to_end -- --ignored --nocapture` | [x] |
| 文档与证据 | `docs/operations.md`、`docs/PROJECT.md`、M9 README、`evidence.md` | `python3 scripts/check.py` | [x] |
