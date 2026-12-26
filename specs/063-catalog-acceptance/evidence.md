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
2. **受管路径的行数超限返回 502 `BACKEND_FAILED`。** 读取器的行数、字节超限在受管查询路径被归为后端失败（CLI 退出码 1），查询路径同样的超限返回 413 `ROW_LIMIT`。建议 owner 评审是否把受管路径改为 413 `RESOURCE_LIMIT`。（后续：owner 于 2026-12-22 决定修复此项，已由 040 H4004 改为 413 `RESOURCE_LIMIT`、CLI 退出码 2；独立查询路径的 502 `ROW_LIMIT` / `BYTE_LIMIT` 不变。）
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

## owner 决定

S1—S6 见 [spec.md](spec.md)。本切片按推荐项实现；S1—S6 已由 owner 于 2026-12-22 按推荐批准，状态为 `implemented`。

## 追加：四个可选 SQL 随服务包交付（2026-12-22）

owner 决定把 `namespaces.sql`、`discovery.sql`、`external.sql`、`external-cleanup.sql` 纳入服务包，独立部署用外部目录不再需要源码。本节记录这次改动的验证。上文"未验证与限制"里"四个可选 SQL 不在服务包里"一条已被本次改动取代，其余历史记录不变；063 的状态字段没有改。

### 改动

- `scripts/package_service.py` 的 `FILES` 增加四个 SQL，仍放在包内 `sql/` 下；清单与 `SHA256SUMS` 的生成方式不变。四个 SQL 的内容没有改，`crates/` 下的 Rust 代码没有改。
- `scripts/test_harness.py` 的 `test_service_package` 增加断言：包内含 `sql/namespaces.sql`、`sql/discovery.sql`、`sql/external.sql`、`sql/external-cleanup.sql`，且 `SHA256SUMS` 中每一项与源码文件 `crates/metric-catalog/<名称>.sql` 的 SHA-256 一致。既有断言没有放宽或删除。
- 交付路径改为包内 `sql/<名称>.sql` 并并列源码路径：`docs/operations.md`（安装与核验、可选开启 Doris 表注册、配置业务命名空间、可选安装外部目录同步表、清理）、`README.md`、`specs/059-catalog-provider/spec.md` 与 `plan.md`；`specs/063-catalog-acceptance/spec.md` 的非目标、S3、H6302 与兼容段同步。

### 命令与结果

环境：macOS 15.7.7，x86_64；Python 3.12.5；rustc 1.98.1、cargo 1.98.1。命令都在仓库根目录执行。

| 步骤 | 命令 | 结果 |
|---|---|---|
| 基线 | `python3 scripts/test_harness.py` | 通过，15 项，0.169 s |
| 失败测试（实现前） | `python3 scripts/test_harness.py HarnessTests.test_service_package` | 失败，退出码 1，1 项 0.032 s |
| 实现后 | `python3 scripts/test_harness.py` | 通过，15 项，0.123 s |
| 提交后复跑 | `python3 scripts/test_harness.py` | 通过，15 项，0.143 s，退出码 0 |
| 规格检查 | `python3 scripts/check_specs.py` | `规格检查: 69个切片，0个错误`，退出码 0 |
| 端到端打包 | `python3 scripts/package_service.py` | 退出码 0，生成 `.artifacts/metric-darwin-x86_64.tar.gz`；见下 |

实现前的失败输出：

```
F
======================================================================
FAIL: test_service_package (__main__.HarnessTests.test_service_package)
----------------------------------------------------------------------
Traceback (most recent call last):
  File "/Users/jimmylu/orca/workspaces/metric_view/pkg-optional-sql/scripts/test_harness.py", line 143, in test_service_package
    self.assertIn(entry, names)
AssertionError: 'sql/namespaces.sql' not found in {'bin/catalog_upgrade', 'examples/request.json', 'examples/items.json', 'sql/governance.sql', 'sql/upgrade-039.sql', 'integration.md', 'examples/inventory_snapshots.json', 'bin/metric', 'sql/schema.sql', 'operations.md', 'BUILD.json', 'compose.yaml', 'sql/upgrade-042.sql', 'SHA256SUMS', 'bin/metric-server', 'metric.service', 'sql/managed.sql'}

----------------------------------------------------------------------
Ran 1 test in 0.032s

FAILED (failures=1)
```

### 端到端打包

- 第一次运行在后台 40 分钟时限处被终止：第一次 `cargo build --release --locked --workspace --bins` 已完成（30 分 55 秒），第二次构建（`-p metric-catalog --example catalog_upgrade`）未完成，没有生成归档。用 60 分钟时限重跑，第一次构建命中缓存，第二次构建用时 11 分 07 秒，退出码 0。
- 归档来自干净提交 `4d42c1c`，`BUILD.json` 记录 `base_commit` 为该提交、`dirty` 为 `false`、`host` 为 `darwin-x86_64`。
- 归档清单含 `bin/metric`、`bin/metric-server`、`bin/catalog_upgrade`、`BUILD.json`、`integration.md`、`operations.md`、`metric.service`、`compose.yaml`、三个 `examples/`，以及 `sql/` 下九个 SQL：原有五个加 `namespaces.sql`、`discovery.sql`、`external.sql`、`external-cleanup.sql`。
- 解压后执行 `shasum -a 256 -c SHA256SUMS`，20 项全部 `OK`；`cmp` 逐一比较四个可选 SQL 与 `crates/metric-catalog/` 下的源码文件，四项都相同。归档没有提交进仓库。

### 未验证与限制

- 完整门禁 `python3 scripts/check.py` 没有运行，由验收官统一跑。
- H6302 的 Rust 验收测试 `packaged_upgrade_and_restore` 没有改（约束是不改 `crates/`）。它自建的包布局仍只有 `schema`、`managed`、`governance`、`upgrade-042` 四个 SQL，不核对四个可选 SQL；上文 H6302 实测行为里"四个 SQL"指的就是这四个。"服务包清单含四个可选 SQL 且校验和一致"由 `scripts/test_harness.py` 的 `test_service_package` 和上面的端到端打包验证，没有用真实包重跑 H6302。
- 四个可选 SQL 在真实 PostgreSQL 上的安装没有重新演练；文件内容未改。
- 远端 CI 没有运行。

## 追加：H6302 映射测试覆盖四个可选 SQL（2026-12-22）

评审指出 `packaged_upgrade_and_restore` 里对 `SHA256SUMS` 的计数断言（`== 5`）在真实包模式（`METRIC_TEST_SERVICE_PACKAGE`）下必然失败：真实包在四个可选 SQL 入包前是 16 项、入包后是 20 项。本次按评审把计数断言改成逐项断言。上一节"未验证与限制"里"H6302 的 Rust 验收测试不核对四个可选 SQL"一条已被本次改动取代，H6302 的验收文字与映射测试现在一致；`scripts/test_harness.py` 的断言保留。

### 改动

`crates/metric-cli/tests/catalog/acceptance/upgrade.rs` 的 `Package::prepare`：

- 两种模式都断言 `bin/catalog_upgrade` 与 `sql/schema.sql`、`sql/managed.sql`、`sql/governance.sql`、`sql/upgrade-042.sql` 各有一行 `: OK`。
- 真实包模式下再断言 `sql/namespaces.sql`、`sql/discovery.sql`、`sql/external.sql`、`sql/external-cleanup.sql` 各有一行 `: OK`。
- 两种模式都断言 `: OK` 的行数等于 `SHA256SUMS` 的行数。

### 命令与结果

环境同上一节。真实包是上一节生成的 `.artifacts/metric-darwin-x86_64.tar.gz`（基线 `4d42c1c`，`dirty` 为 `false`），解包到临时目录后传入；本次没有重新打包。

| 步骤 | 命令 | 结果 |
|---|---|---|
| 改动前，真实包模式 | `METRIC_TEST_SERVICE_PACKAGE=<解包目录> cargo test --locked -p metric-cli --test catalog packaged_upgrade_and_restore -- --ignored --nocapture` | 失败，退出码 101，1.72 s |
| 改动后，真实包模式 | 同上 | 通过，1 项，36.52 s，退出码 0 |
| 改动后，自组装模式 | `cargo test --locked -p metric-cli --test catalog packaged_upgrade_and_restore -- --ignored --nocapture` | 通过，1 项，1191.80 s，退出码 0；其中 19 分 21 秒是从工作区构建 debug 版 `catalog_upgrade` |
| 打包测试 | `python3 scripts/test_harness.py` | 通过，15 项，0.502 s，退出码 0 |
| 规格检查 | `python3 scripts/check_specs.py` | `规格检查: 69个切片，0个错误`，退出码 0 |
| 格式 | `cargo fmt --all --check` | 退出码 0 |

改动前真实包模式的失败输出：

```
running 1 test

thread 'acceptance::upgrade::packaged_upgrade_and_restore' (24416795) panicked at crates/metric-cli/tests/catalog/acceptance/upgrade.rs:59:9:
assertion `left == right` failed
  left: 20
 right: 5
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test acceptance::upgrade::packaged_upgrade_and_restore ... FAILED

failures:

failures:
    acceptance::upgrade::packaged_upgrade_and_restore

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 41 filtered out; finished in 1.72s

error: test failed, to rerun pass `-p metric-cli --test catalog`
```

改动后真实包模式的输出：

```
test acceptance::upgrade::packaged_upgrade_and_restore ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 41 filtered out; finished in 36.52s
```

改动后自组装模式的输出：

```
test acceptance::upgrade::packaged_upgrade_and_restore ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 41 filtered out; finished in 1191.80s
```

### 未验证与限制

- 完整门禁 `python3 scripts/check.py` 与 `cargo clippy` 没有运行，由验收官统一跑。
- 真实包模式验证的是清单与校验和；升级与恢复流程在两种模式下都通过，真实包里的升级工具是 Release 二进制，自组装模式用的是 debug 二进制。
- 远端 CI 没有运行。

## 发布前验收（2026-12-22，T7）

发布前验收在 `main` `cd89963`（版本 0.2.0）的工作树 `jimmylu/release-acceptance` 上重跑本切片的五个验收，没有改本切片的测试、产品代码或文档。环境：macOS 15.7.7，x86_64；PostgreSQL 14.17；Docker 29.9.3；Doris 镜像 `apache/doris:all-in-one-4.1.3`（容器内 `doris-4.1.3-rc02-7126cf65d96`）。

| 验收 | 命令（仓库根目录，默认特性） | 退出码 | 耗时 | 结果 |
|---|---|---|---|---|
| H6302 独立部署升级恢复（真实包） | `METRIC_TEST_SERVICE_PACKAGE=<解包目录> cargo test --locked -p metric-cli --test catalog packaged_upgrade_and_restore -- --ignored --nocapture` | 0 | 58 s（测试 20.54 s） | 通过 |
| H6303 目录规模 | `cargo test --locked -p metric-cli --test catalog catalog_scale -- --ignored --nocapture` | 0 | 1445 s（测试 1444.54 s） | 通过，完整数据量 |
| H6304 故障隔离与恢复 | `cargo test --locked -p metric-cli --test catalog fault_isolation -- --ignored --nocapture` | 0 | 34 s（测试 32.21 s） | 通过 |
| H6305 审计与运行观测 | `cargo test --locked -p metric-cli --test catalog audit_and_status -- --ignored --nocapture` | 0 | 34 s（测试 33.67 s） | 通过 |
| H6301 端到端正确性 | `cargo test --locked -p metric-cli --test catalog stock_detail_end_to_end -- --ignored --nocapture` | 0、0、0 | 48 s、50 s、49 s（测试 46.80 / 49.04 / 48.71 s） | 连续三次通过 |
| H6306 边界 | `python3 scripts/check.py` 内的 `cargo test --workspace --all-features --locked` | 0 | — | 通过 |

- H6302 用的真实包是本次验收在干净工作区用 `python3 scripts/package_service.py` 生成的服务包（`base_commit` `cd899633ad5337166805fc933a6667d190df42d4`，`dirty` `false`），解包到新的空目录；`SHA256SUMS` 22 项全部 `OK`，含四个可选 SQL。
- H6303 实测：登记 1 万张表 361.37 s；创建 1001 个模型 118.52 s，单个最慢 210.38 ms；可见性配置 697,105 字节；列表语句数页长 1、页长 100、末页都是 6；准入后后端连接数 400；`peak_rss_kib=65344`。数字是单次运行，不设阈值。
- 测试自建临时 PostgreSQL（`/tmp/metric-<uuid>`、随机端口）和匿名 Doris 容器（`docker run --rm -d -p 127.0.0.1::9030`），与同机另一个验收项目和更早的 `metric-lab-*` 容器没有共用端口、名称或网络；结束后没有残留容器和临时目录。
- 同一次验收里 `python3 scripts/package_service.py --client-only` 失败（`scripts/package_service.py:78` 的 `KeyError: 'metric-server'`），不影响本切片这五个验收，记录在 [发布准备证据](../../docs/plans/2026-12-22-release-readiness/evidence.md)。
