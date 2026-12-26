# 计划

## 模块与写入归属

| 模块 | 文件 | 职责 |
|---|---|---|
| 验收模块根 | `crates/metric-cli/tests/catalog/acceptance.rs` | 声明子模块；公共夹具：临时 PostgreSQL（可带语句日志）、升级工具定位、格式 5 准备、脚本化 Unity 服务 |
| 端到端 | `crates/metric-cli/tests/catalog/acceptance/end_to_end.rs` | H6301 |
| 升级恢复 | `crates/metric-cli/tests/catalog/acceptance/upgrade.rs` | H6302 |
| 规模 | `crates/metric-cli/tests/catalog/acceptance/scale.rs` | H6303 |
| 故障隔离 | `crates/metric-cli/tests/catalog/acceptance/isolation.rs` | H6304 |
| 审计与观测 | `crates/metric-cli/tests/catalog/acceptance/observability.rs` | H6305 |
| 边界 | `crates/metric-cli/tests/catalog/acceptance/boundary.rs` | H6306，门禁内运行 |
| 打包 | `scripts/package_service.py`、`scripts/test_harness.py` | 服务包加入 `bin/catalog_upgrade` |
| 文档 | `docs/operations.md`、`README.md`、`docs/PROJECT.md`、M9 README | 升级工具取得方式、验收章节与入口 |

## 依赖

- 不新增 crate 依赖。复用 `crates/test-support/{doris,oracle,http,unity}.rs`，经 `#[path]` 引入，与既有目录测试一致。
- 外部程序：`initdb`、`pg_ctl`、`psql`、`pg_dump`、`pg_restore`、`shasum`、`ps`；H6301 另需 `docker` 与 `apache/doris:all-in-one-4.1.3`。
- 升级工具：`METRIC_TEST_UPGRADE_BIN` 给出时直接使用，否则用 `cargo build --locked -p metric-catalog --example catalog_upgrade` 定位，与 `server_command()` 定位 `metric-server` 的做法相同。

## 调研确认的事实

1. 服务包只含五个 SQL，`cargo build --bins` 不构建示例程序，文档要求源码与 cargo；独立部署无法升到格式 5。`registry.sql` 与 `registry-history.sql` 已嵌入工具，包内不需要。
2. 升级工具拒绝未结任务（`admitted`、`running`、`cancelling`、`pending_review`），也拒绝格式 2、3 的库；停服后运行，连接角色须是 `metric` 模式的所有者。
3. 同步是服务进程内的后台任务，提交前只写候选索引，读者按 `provider_instances` 的已提交指针读旧快照；杀掉进程后作业保持 `running`，租约最长 90 秒。
4. 目录读取的可见集合是身份的 `access.objects`，没有"全部可见"的默认值；1 万张表要把全部对象 UUID 写进配置，配置经 `METRIC_CATALOG_CONFIG_FILE` 传入（上限 1 MiB）。
5. 列表是一条 `objects.sql`，取 `limit + 1` 行；游标在进程内，300 秒过期。详情再加一条 `object_fields` 查询；反向依赖的语句数随依赖数增长，上限 32 个依赖。
6. 受管部署只有一个普通来源，第二个来源必须是格式 5 的登记来源；登记来源的 `bigint_v1` 许可只接受 bigint 列，路径固定为 `internal/readonly_lab/<表>`。
7. 服务端只接受 `gravitino` 与 `unity` 两种外部目录 kind；脚本化 Unity 服务可按原始请求目标注入失败、按表撤权。

## 设计

- 公共夹具自包含，不改既有测试文件。需要外部环境的用例标 `#[ignore]` 并写明依赖；H6306 不标 `#[ignore]`。
- H6301：`stock_detail` 用普通来源（三行样例加一行未批准），`stock_detail_east` 用登记来源（只含 bigint 列）。交替执行两个模型，核对 CLI、原始 HTTP、手算值，并从 Doris FE 审计日志读出实际 SQL 与编译器给出的 SQL 比较。
- H6302：把工具与四个 SQL 放进服务包布局目录（给出 `METRIC_TEST_SERVICE_PACKAGE` 时用解包目录），校验 `SHA256SUMS`；在备份副本上升级，在另一空库上恢复旧状态。
- H6303：表对象用 SQL 批量写入 `metric.source_versions`（触发器建索引），模型经 API 逐个创建。冷样本 = 重启 PostgreSQL 与服务后的第一次请求，暖样本 = 同一进程内重复请求。结构性断言只有列表语句数与页长无关、少量资产账号的可见集合、没有外部请求；耗时与内存只打印。
- H6304、H6305：脚本化 Unity 服务加一个带延迟应答的自建处理函数，用于让同步停在对象列表阶段。

## 验证

| 验收 | 命令 |
|---|---|
| H6301 | `cargo test --locked -p metric-cli --test catalog stock_detail_end_to_end -- --ignored --nocapture` |
| H6302 | `cargo test --locked -p metric-cli --test catalog packaged_upgrade_and_restore -- --ignored --nocapture`；门禁内 `scripts/test_harness.py` 的 `test_service_package` |
| H6303 | `cargo test --locked -p metric-cli --test catalog catalog_scale -- --ignored --nocapture` |
| H6304 | `cargo test --locked -p metric-cli --test catalog fault_isolation -- --ignored --nocapture` |
| H6305 | `cargo test --locked -p metric-cli --test catalog audit_and_status -- --ignored --nocapture` |
| H6306 | `cargo test --locked -p metric-cli --test catalog external_integrations_stay_optional` |
| 门禁 | `python3 scripts/check.py` |
