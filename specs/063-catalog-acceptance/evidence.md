# 证据

## 验证记录

| 验收 | 命令（仓库根目录，默认特性） | 结果 |
|---|---|---|
| H6306 边界 | `cargo test --locked -p metric-cli --test catalog external_integrations_stay_optional` | 通过，0.01 s；门禁内运行 |
| H6302 独立部署升级恢复 | `cargo test --locked -p metric-cli --test catalog packaged_upgrade_and_restore -- --ignored --nocapture` | 通过，16.97 s |
| H6303 目录规模 | `cargo test --locked -p metric-cli --test catalog catalog_scale -- --ignored --nocapture` | 通过，1095.93 s（完整数据量） |
| H6304 故障隔离与恢复 | `cargo test --locked -p metric-cli --test catalog fault_isolation -- --ignored --nocapture` | 通过，90.67 s |
| H6305 审计与运行观测 | `cargo test --locked -p metric-cli --test catalog audit_and_status -- --ignored --nocapture` | 通过，91.67 s |
| H6301 端到端正确性 | `cargo test --locked -p metric-cli --test catalog stock_detail_end_to_end -- --ignored --nocapture` | 通过，连续三次：38.22 s、49.71 s、49.98 s |
| 门禁 | `/usr/local/opt/python@3.14/bin/python3.14 scripts/check.py` | 退出码 0；九阶段全部通过，`cargo test --workspace --all-features --locked` 通过 308 项、失败 0 项、忽略 51 项 |

除 H6306 外都需要外部环境，标了 `#[ignore]`，不在门禁内运行。H6304 在门禁通过后又重跑了一次（46.20 s），因为它的夹具函数在修 clippy 时改了参数写法；H6303 在那之后只改了类型别名，没有重跑完整数据量。验收命令用默认特性编译；门禁用 `--all-features`。本切片没有改产品代码（`crates/*/src` 无改动），改动只在验收测试、打包脚本与文档。

## 环境

| 组件 | 版本 |
|---|---|
| 主机 | macOS 15.7.7，x86_64，24 GB 内存 |
| Rust | rustc 1.98.1、cargo 1.98.1 |
| PostgreSQL | 14.17（Homebrew，`/usr/local/Cellar/postgresql@14/14.17/bin`），验收自建临时集群 |
| Docker | 29.9.3 |
| Doris | 镜像 `apache/doris:all-in-one-4.1.3`，摘要 `sha256:4d3aef8f4fe63f6e32b493b4fd7b2a682d19e2c800d1d812131e67aaba0d212a`，容器内 `doris-4.1.3-rc02-7126cf65d96` |
| 外部目录 | 仓库内脚本化的 Unity Catalog 测试服务加回环代理，不启动真实容器 |

## 实测行为

### 端到端正确性（H6301）

- 手算值与模型结果一致：三行样例按仓库求和为 `10 → 10`、`20 → 5`，未批准行不计入；期末口径各仓末日合计 `12`，金额 `12.60`，区域结果 `[["1","12","12.60"]]`。第二张表（登记来源，只含 bigint 列）的基础聚合为 `[["30","5","2"],["40","6","1"]]`。
- 同一服务进程内交替查询两张表上的两个模型 3 轮，CLI 与原始 HTTP 共 12 次查询，结果各自正确；`PEER` 与 `OTHER` 查询对方的模型得到 `NOT_FOUND`；12 个查询编号在审计里都有 `complete` / `success` 事件，发布号为 1。
- 后端审计日志（先读 FE 的 `fe.audit.log`，没有再查 `__internal_schema.audit_log`）里的语句与编译器 `emit_doris_for_table` 给出的 SQL 在空白规范化后相同，两张表各一条。
- 登记来源的模型不能带行过滤与 `ORDER BY`：`bigint_v1` 许可只接受一次扫描、直接投影、分组或全局聚合、`SUM`、`COUNT`、`COUNT(DISTINCT)` 与 `LIMIT`。验收最初给登记模型写了 `filter: approved = 1` 和 `ORDER BY warehouse`，发布预检返回 `POLICY_BLOCKED`；按许可改为不带过滤的基础聚合并在比较时按行排序。见"发现"第 1 条。

### 独立部署升级恢复（H6302）

- 服务包布局（`bin/catalog_upgrade`、四个 SQL、`SHA256SUMS`）校验通过，五个文件都是 `OK`。
- 格式 4 库上有模型、两个发布（其中一个已撤销）、审计事件和一条未结任务：未结任务存在时 `--check` 与 `--apply` 都以 `rejected` 拒绝，库保持格式 4，`metric.objects` 不存在。
- 核查任务后 `pg_dump`，把同一份备份恢复到两个空库。副本 A：`--check` 得 `checked`，`--apply` 得 `upgraded`，再 `--apply` 得 `already upgraded`；升级前后的发布历史、审计事件（去掉时间戳与耗时）和任务状态相同，重放同一创建请求的应答与升级前逐字相同，无执行权的身份仍被 `FORBIDDEN` 拒绝。副本 B 保持格式 4，旧状态相同并能继续写入（保存得到修订 2）。原库始终是格式 4。

### 目录规模（H6303）

数据量：1 万张表、每表 50 列；创建 1001 个模型，另有一个只能看到少量资产的账号。单次运行，不设阈值。

| 项目 | 实测 |
|---|---|
| 登记 1 万张表 | 333.94 s |
| 创建 1001 个模型 | 109.19 s，单个最慢 281.00 ms |
| 可见性配置 | 697,077 字节 |
| 列表语句数 | 页长 1、页长 100、末页都是 6 |
| 读取阶段后端连接数 | 0 |
| 准入后后端连接数 | 400 |
| 服务进程内存峰值 | `peak_rss_kib=60280`（约 58.9 MiB） |

耗时（毫秒，p50 / p95 / p99）与每次请求的数据库语句数：

| 请求 | 暖样本（200 次） | 语句数 | 冷样本（10 次） |
|---|---|---|---|
| 列表首页 | 180.19 / 218.88 / 242.25 | 6 | 172.28 / 195.37 / 195.37 |
| 列表末页 | 103.54 / 113.27 / 149.51 | 6 | 100.01 / 116.38 / 116.38 |
| 详情 | 83.85 / 87.07 / 97.21 | 9 | 84.19 / 236.03 / 236.03 |
| 反向依赖 | 93.34 / 105.01 / 145.43 | 18 | 93.10 / 100.43 / 100.43 |
| 受管查询准入 | 355.54 / 519.18 / 998.46 | 46 | 374.68 / 473.65 / 473.65 |
| 临时 SQL 准入 | 343.03 / 397.09 / 444.41 | 46 | 441.96 / 671.42 / 671.42 |

准入用"只接受连接并立即关闭"的后端桩，所以准入请求以 502 `BACKEND_FAILED` 结束，语句数是目录侧到拒绝为止的往返数；每次准入都留下准入行，没有未结任务。冷样本是重启 PostgreSQL 与服务后的第一次请求。小数据量（200 张表、20 次暖样本、2 次冷样本）也整条通过，`peak_rss_kib=33460`。

### 故障隔离与恢复（H6304）

- 采集进程中止：同步停在对象列表阶段时杀掉服务进程，作业保持 `running`；重启后已提交快照与 3 条引用行不变，在途标记解除前不展示旧描述；租约到期后同一作业被接管并完成，对象重新展示，有 `takeover` 事件。
- 外部目录不可用：同步失败，类别 `transient`，索引保留旧对象，状态 `stale`，失败计数为 1。
- 撤权：不再可见的对象从索引移除，其余保留。
- 同步事件：每次作业都有记录，输出不含远端正文、对象名与凭据。
- 并发发布：恰有一个成功，另一个得到 `CONFLICT`。
- 查询中撤销：在途查询得到 `CANCELLED`，没有 `run` 事件。
- 旧绑定缺失：回滚得到 `BINDING_MISMATCH` 并留下事件。
- 上述每种情况都有对应的审计事件。

### 审计与运行观测（H6305）

- 读取器 `max_rows` 设为 1：单行查询成功，多行查询失败并留下失败事件；准入、完成、失败、撤销、恢复、发布各有事件，事件只在本工作区可见。
- 同步状态给出最近完整同步时间、结构漂移数（结构漂移同步后为 1）与错误类别；失败的同步不改写最近完整同步时间。
- 积压只在作业运行期间给出：让同步停在对象列表阶段时，状态里有 `running.id` 与 `queue`（实测 `queue` 为 1，`running.mode` 为 `full`，阶段为 `objects`，页数为 2）；作业完成后 `queue` 与 `running` 都是 `null`。
- 状态与审计输出不含令牌、用户 SQL 和对象全名。

## 发现

以下都是验收中观察到的产品行为，本切片按"不改 API 与 CLI 合同、不改权限规则"没有改产品代码。

1. **登记来源的许可不接受行过滤与排序。** `bigint_v1` 不接受模型定义的 `filter`、查询的 `WHERE` 和 `ORDER BY`，发布预检与查询都返回 `POLICY_BLOCKED`。需要按批准行过滤的模型只能用普通来源，或等许可扩展。建议 owner 评审是否扩展许可。
2. **受管路径的行数超限返回 502 `BACKEND_FAILED`。** 读取器的行数、字节超限在受管查询路径被归为后端失败（CLI 退出码 1），查询路径同样的超限返回 413 `ROW_LIMIT`。建议 owner 评审是否把受管路径改为 413 `RESOURCE_LIMIT`。
3. **回滚到已撤销的发布返回 `FORBIDDEN`。** 撤销检查在绑定核对之前，所以已撤销的发布不能作为回滚目标，也拿不到 `BINDING_MISMATCH`。验收的回滚目标改为未撤销的发布。
4. **登记的查询计划必须与读取器已批准清单里的计划相等。** 不在清单里的查询在发布预检或查询时返回 `POLICY_BLOCKED`，读取器在连接后端之前完成核对。
5. **未结任务由服务启动时的租约登记。** 运行中插入的未结任务不会被 `recover` 看到（`CONFLICT`），要重启服务后才是 `pending_review`。
6. **任务状态只对提交它的身份可见。** 其他身份得到 `NOT_FOUND`。
7. **Doris FE 的审计日志不是查询返回时立即可读。** 端到端验收有一次在查询全部成功后读不到登记来源那条语句；改成最多等 15 秒后连续三次通过。等待是否正好覆盖了落盘延迟没有单独验证。

## 未验证与限制

- 远端 CI 没有运行；全部构建与测试都在本机执行。
- 性能数字是一台开发机上的单次运行，不代表生产容量；没有设阈值。
- 没有验收真实的 Gravitino 与 Unity Catalog，没有接触 Databricks 托管版。
- 没有做时间点恢复与高可用演练。
- `namespaces.sql`、`discovery.sql`、`external.sql`、`external-cleanup.sql` 四个可选 SQL 不在服务包里，独立部署要用这些能力仍需源码。这是已知缺口，不在本切片修复。
- 验收需要本机的 `initdb`、`pg_ctl`、`psql`、`pg_dump`、`pg_restore`、`shasum`、`ps`；H6301、H6304、H6305 的受管部分另需 Docker 与 Doris 镜像。

## 待确认的决定

S1—S6 见 [spec.md](spec.md)。本切片按推荐项实现，状态保持 `draft`。
