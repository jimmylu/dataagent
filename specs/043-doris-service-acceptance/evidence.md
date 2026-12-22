# 043 验收记录

**本机功能验收通过，生产环境未放行。** 本轮只验收可信本机、回环 HTTP、单进程和固定构建的 Doris 只读服务。M5 搁置，待实际用户提出需求再评估。DataFusion 用于规划与测试对照，执行出错时不会自动切换引擎。

| 验收项 | 结果 |
|---|---|
| 独立服务 | 在源码目录外解包，验证编译、独立查询、受管服务、SIGTERM 和重启 |
| 语义与许可 | 111 个差分用例匹配。11 个模型、52 个许可计划通过 CLI 和 HTTP 回归 |
| 目录与治理 | Release 程序通过 14 项测试。三行库存演示和双并发短时冒烟通过 |
| Linux 与恢复 | 隔离容器内 systemd 托管通过。验证故障阻断、异常重启、目录与三行明细逻辑恢复，以及恢复后的百万行查询 |
| 上线条件 | 3 项停维导致严格依赖审查失败。目标主机、业务峰值、跨日长稳及生产容灾仍待核验 |

## 基线与环境

- 2026-12-15，Darwin x86_64、Rust 1.98.1、PostgreSQL 14.17、Docker Desktop、本机镜像 `apache/doris:all-in-one-4.1.3`。实际节点 `doris-4.1.3-rc02-7126cf65d96`，UTC，会话超时 15 秒。使用临时库、临时容器和合成明细。
- 042 已执行 `git push origin main`。`git ls-remote origin refs/heads/main` 核实 `6a45d58aa37bfd9dd8056fd7c1e198d09f6c521d`。`gh run view 49506610464 --json status,conclusion,headSha` 返回同提交的 `quality` 成功。043 在本地工作区验收，未提交、未推送，未运行 043 远端 CI。

## H4301 停机

用 Python `socket` 和 `subprocess` 对旧 `target/debug/metric serve --bind 127.0.0.1:0` 发出带 `Expect: 100-continue` 的编译请求，在 `100 Continue` 后发 SIGTERM。进程以 `-15` 结束，未返回最终响应。修复后运行 `cargo test --workspace --locked --all-features --test catalog -- sigterm_drains_request` 通过 1 项。测试在监听关闭后才发正文，核实返回 200、`output_schema` 与正常退出码 0。仅验证在途 HTTP 请求，服务管理器仍需设置停机上限。

## H4302 独立交付

`python3.14 scripts/test_harness.py HarnessTests.test_service_package` 初次因缺少 `package_service` 模块失败。实现后用 `cargo build --release --locked -p metric-cli` 和 `python3.14 scripts/package_service.py` 构建。第一次在隔离 Doris 中按运维手册建表，CLI 返回 `SCHEMA_MISMATCH`。新增打包回归断言复现 `approved` 可空性与库存合同冲突。修正手册为 `BIGINT NOT NULL`，`python3.14 scripts/test_harness.py` 10 项通过，重新打包。

```sh
archive=.artifacts/metric-darwin-x86_64.tar.gz
release_dir=$(mktemp -d /tmp/metric-043-XXXXXX)
tar -xzf "$archive" -C "$release_dir"
shasum -a 256 "$archive"
(cd "$release_dir" && shasum -a 256 -c SHA256SUMS && bin/metric --version && bin/metric compile --request examples/request.json)
```

- 本地归档 SHA-256 为 `0f1b86a5b378eb13a2dbea5779e8152697cc98f11796dafb11be168865e468b4`。13 个清单文件校验通过。`metric 0.1.0` 在仓库外输出可空 `total int64`。`otool -L` 只列出系统库。`BUILD.json` 记录 `dirty=true`，仅作本机验收包，未签名、未发布。
- `python3.14 .artifacts/043-handbook.py "$release_dir"` 为本轮临时验证脚本，未随仓库分发。修正脚本内 HTTP 模块名称冲突后，直接读取包内 DDL、授权和 jq 配置，在临时 PostgreSQL 与 Doris 中按[运维手册](../../docs/operations.md)和[集成手册](../../docs/integration.md)复验。独立 CLI 和 HTTP 均返回 `[["1","12","12.60"]]`。受管服务通过探活、编译、无令牌 401、无审计权限 403、创建、血缘、变更检查和发布。首次 `regional` 的完整 JSON 与示例一致。第二次发布 `leap` 得 `[["1","8","8.70"]]`。回滚后 SIGTERM 停服再启动，发布 3 指向版本 1，绑定 7，`regional` 恢复原值。审计包含回滚事件，活动数与失败数均为 0，无阻断和未决任务。
- `python3.14 scripts/benchmark_compile.py --binary "$release_dir/bin/metric" --samples 30` 在首包上跑 6 个编译输入，重新打包后 `cmp` 确认二进制相同。各输入的 p95 范围分别为 CLI 49.591—86.732 ms、单并发 HTTP 2.933—4.873 ms、四并发 HTTP 6.302—9.110 ms。后台有构建负载，只验证编译，不能据此承诺 Doris 查询时延。

## H4303 版本与治理

在仓库外解压后，从 `crates/metric-cli` 执行以下命令。`release_dir` 为解包目录的绝对路径。

```sh
METRIC_TEST_BIN="$release_dir/bin/metric" ../../target/debug/deps/catalog-8b320be2e7f242cf \
  --include-ignored --test-threads=1 --nocapture
```

`.artifacts/043-release-catalog.log` 记录 14 通过、0 失败、0 跳过。`managed_inventory` 用 12 行库存数据验证 DDL 与结构化创建同键重放，校验新增查询得到 `baseline=1`、`verdict=compatible`。核对并发发布、固定版本查询、回滚、越权、许可外拒绝、审计和故障阻断。该数据集与运维手册三行演示数据不同，区域 1 闰日截止应为 `15 / 15.10`。

`controlled_queries` 和 `ddl_lifecycle` 验证取消、撤销、在途保护及退役。`upgrade_backup` 用临时 PostgreSQL 演练备份恢复、升级中断回退和格式 4 重读。未设置 `METRIC_TEST_041_BIN`，历史双版本程序对照见 [042 记录](../042-asset-lifecycle/evidence.md)。

`python3.14 .artifacts/043-handbook.py "$release_dir" --load` 重建三行隔离样例。重启后以两个并发客户端向 `/v1/assets/queries/{id}` 提交 100 个不同 UUID，固定发布 3 和 `regional`。100 次均返回 200，ID、版本、绑定和结果行均符合预期。回环端到端 p50 为 336.54 ms，p95 为 432.14 ms，最大值为 476.69 ms。随后同步提交 8 个请求，配额 2 下本次 2 个成功，6 个返回 503 `CATALOG_UNAVAILABLE`。再次查询成功，活动数和审计故障归零，无待核查任务。见 `.artifacts/043-smoke.log`。这是本机短时冒烟，结果受后台构建、Docker 和小数据量影响。

## H4304 语义差分

使用已构建的测试程序，从 `crates/metric-compiler` 执行 `../../target/debug/deps/doris_execution_parity-1f41634c561f525a --ignored --test-threads=1 --nocapture`。`executes_doris_candidates` 通过。`.artifacts/043-doris_execution_parity.log` 记录 111 个 `MATCH`，其中 97 个返回结果，14 个按预期报除零或溢出。另验证超时及取消。严格比对适配后的列合同、值、顺序和错误。

| 路径 | 判定依据 |
|---|---|
| 原生能力 | 在固定构建上核对过滤、分组、计数、去重及排序等结果。只允许经核准的完整计划 |
| 生成与适配 | 使用自动生成 SQL 和绑定参数，覆盖整数运算、Decimal 精度、时区、窗口、固定粒度及最后快照。51 例原始协议缺少非空标记，按允许的位置逐行验证后恢复逻辑约束，计入上述成功用例 |
| 拒绝 | 未获准的计划、明细丢失、物理列或会话漂移均需拒绝。执行许可不因差分成功而自动扩大 |
| 未验证 | 未设置 `DORIS_STRICT_WIRE`，原始协议存在上述 51 处差异。未覆盖其他构建、集群拓扑或任意 SQL |

## H4305 查询执行

在各 crate 目录直接运行已有测试程序。以下专项覆盖未变更的执行路径，交付包独立复验见 H4302、H4303。用 Cargo 重新构建和运行的命令见[贡献指南](../../CONTRIBUTING.md)。

```sh
(cd crates/metric-doris && ../../target/debug/deps/metric_doris-1f429d8f360bccb5 --ignored --test-threads=1 --nocapture)
(cd crates/metric-cli && ../../target/debug/deps/query-b4c73efc6357de2c --ignored --test-threads=1 --nocapture)
(cd crates/metric-cli && ../../target/debug/deps/query-b4c73efc6357de2c --ignored --test-threads=1 --nocapture ranking_queries)
```

- 只读、绑定、取消 3 项通过。查询首次 9 项通过，排名专项在等待临时 Doris 就绪 150 秒后超时，尚未进入结果比对。保持超时和断言不变，单独串行重跑排名专项通过。
- 两轮合并核对 49 个不同业务计划的 `CLI HTTP MATCH`，另验 `items` 的 3 个计划，覆盖 11 个模型、52 个许可计划。包含订单、广告、日历、滚动、排名、固定粒度、库存、空集、溢出、越界拒绝和会话恢复。日志为 `.artifacts/043-metric_doris.log`、`.artifacts/043-query.log` 和 `.artifacts/043-query-retry.log`。

## H4306 严格依赖审查

`cargo deny check advisories` 使用默认配置，退出 1。`cargo install cargo-audit --version 0.22.1 --locked --root "$PWD/.artifacts/audit-tool" -j 5` 后，独立拉取公告库超时，复用 cargo-deny 已更新的 RustSec 检出。`git log -1` 核实公告库提交 `e38d1f9528843c0beafa140dfd9f646e74728dec`，UTC 2026-12-15。以下审查退出 1，1,650 条公告对照 352 个依赖，报告 0 条已知漏洞和 3 条停维警告。日志见 `.artifacts/043-reaudit.log` 和 `.artifacts/043-strict.json`。

```sh
db="$HOME/.cargo/advisory-dbs/advisory-db-3157b0e258782691"
.artifacts/audit-tool/bin/cargo-audit audit --db "$db" --no-fetch --file Cargo.lock --deny warnings --json
for dep in chrono chrono-tz humantime; do
  cargo tree --offline --locked -p metric-cli -e normal -i "$dep"
done
cargo tree --offline --locked -p metric-cli -e features -i object_store
```

| 停维依赖 | RustSec | 引入路径与处置 |
|---|---|---|
| `chrono 0.4.45` | `RUSTSEC-2026-0543` | Arrow 59.3.2 和 DataFusion 55.2.0 引入。等待上游迁移或审查替代实现，复验时间、溢出及全部语义差分 |
| `chrono-tz 0.10.4` | `RUSTSEC-2026-0555` | 同一规划栈的时区能力引入。需覆盖地区时区、夏令时和跨日查询 |
| `humantime 2.4.0` | `RUSTSEC-2026-0542` | `object_store 0.13.2` 依赖。当前未启用使用该库的 `cloud` 配置，但依赖仍在正常构建图中 |

三项均无公告认可的直接修复版本。仅在 `.artifacts/probe56` 副本将三个精确版本改成 56.0.0，执行 `cargo update -p datafusion --precise 56.0.0`。Arrow 60.2.0、sqlparser 0.63.0、object_store 0.14.3 移除了 `humantime`。同库复审 359 个依赖，仍有两个时间库停维，0 条已知漏洞，退出 1。详见 `.artifacts/043-df56.json`。

副本首次编译有四处接口变化。适配 `TableProvider` 的投影切片、两处排序方向枚举并拒绝 `USING`，删除旧日期类型匹配的 `array` 字段后，`CARGO_PROFILE_TEST_DEBUG=0 cargo test --workspace --locked --all-features -j 6` 在 `analysis_edge_cases` 失败。`fixed_overflow` 仍报告 9223372036854775808 超出 Int64，外层新增 `Context`。副本中单独精确匹配字段、转换类型和原始错误，保留原断言。主工作区保持已验收的 55.2.0 和原锁文件，未豁免公告。独立的 `dependency-security` 工作流启用 `--deny warnings`，使用本轮公告库仍会失败。

副本再跑 `CARGO_PROFILE_TEST_DEBUG=0 cargo test --workspace --locked --all-features --no-fail-fast -j 4`，`analysis_edge_cases` 通过。共 257 通过、5 失败、21 跳过。`sql_source` 的 CASE 和来源预算两例返回解析错误，聚合表达式和函数预算两例在原边界提前触发 AST 深度限制，`groups_case_variants_for_both_sources` 的首列可空性改变。详见 `.artifacts/043-df56-context.log`。未在副本继续真实库对照。升级须先保持原错误分类、预算和列合同，再重跑真实库差分、部署和容量测试。

## H4307 Linux 与 systemd

本机拉取 Rust 构建镜像因 DNS 超时失败。执行 `rustup target add x86_64-unknown-linux-gnu` 后在隔离 Python 环境使用 cargo-zigbuild 0.25.0、Zig 0.14.1，运行 `cargo zigbuild --locked --offline -p metric-cli --bin metric --target x86_64-unknown-linux-gnu.2.35 --release -j 10`。24 分 40 秒完成，日志 `.artifacts/043-linux-cross.log`。在容器内核实 `metric 0.1.0`，以 `scripts/package_service.py` 的 `package` 函数打包，显式记录交叉构建信息与 `dirty=true`。`shasum -a 256 .artifacts/metric-linux-x86_64.tar.gz` 得 `e409cbb35c2750ffdbe09d5aa30726427981ec66b41c4a3e3dcffb3ebd18ee2f`，仅作验收。

Docker Desktop 内以 Doris 4.1.3 镜像为基础，临时安装 Ubuntu 22.04 的 systemd 249、PostgreSQL 14.25 和 Python 3.10。容器内为 LinuxKit 7.0.14 x86_64，以 systemd 为 PID 1，独立 cgroup，`--network none`，无宿主目录和数据卷。为运行容器内的 systemd 临时增加 `SYS_ADMIN`，服务进程自身使用非 root 账户。未在生产主机安装。

按[贡献指南](../../CONTRIBUTING.md)解包运行 `sha256sum -c SHA256SUMS`，13 项通过。`systemd-analyze verify /etc/systemd/system/metric.service` 与原模板逐字节比对通过。`docker exec metric043-init python3 -u /root/drill.py` 验证 UID 999、配置 0600、8080 仅绑定 IPv4 回环、探活、创建发布和受管查询。`journalctl -u metric.service --no-pager` 核实异常重启一次及正常停止。最终 `systemctl show metric.service -p Result -p ActiveState` 返回 `success`、`inactive`。未演练宿主机断电或开机自启。

## H4308 百万行持续查询

`python3.14 .artifacts/043-handbook.py /tmp/metric-043-vdURMn --soak` 使用 H4302 的 Darwin Release、隔离 PostgreSQL 与固定 Doris。首轮临时脚本仍断言三行样例结果，修正为百万行手算值，重建隔离库并完整重跑。实际负载命令见[运维手册第 7 节](../../docs/operations.md)。核实 1,000,000 行、10,000 个仓库，固定 `regional` 发布 1、版本 1、绑定 7，逐次比对 UUID、完整列合同和 `[["1","20000","25000.00"]]`。

| 客户端数 | 实测秒数 | 成功 | 失败 | QPS | p50 / p95 / p99 / 最大值，毫秒 |
|---|---:|---:|---:|---:|---|
| 1 | 60.358 | 93 | 0 | 1.541 | 621 / 875 / 1013 / 1013 |
| 2 | 1800.967 | 3766 | 0 | 2.091 | 946 / 1683 / 2289 / 4106 |

`.artifacts/043-soak-final.log` 中双并发 30 个窗口合计与 `total` 相符，窗口吞吐 1.083—4.200 QPS。窗口及汇总后采样的服务 RSS 为 16,088—21,012 KiB，最后 18,312 KiB。未见审计故障、阻断或待核查任务，结束时 `active=0`，随后再次核对查询与成功终态。测试与交叉编译、升级试验共用机器，包含建立连接和持久化审计的开销。该负载只有单个库存计划，不能据此确定峰值容量、长期内存趋势或业务 SLA。

在首次恢复的 Linux 实验环境中保留原样例表，重建百万行表，独立核实总行数和仓库数。通过 `docker exec -i -w /root metric043-init python3 -u -` 调用 `managed_load.measure`，30 秒分窗，使用恢复库与同一发布，结果如下。

| 客户端数 | 实测秒数 | 成功 | 失败 | QPS | p50 / p95 / p99 / 最大值，毫秒 |
|---|---:|---:|---:|---:|---|
| 1 | 60.264 | 123 | 0 | 2.041 | 462 / 654 / 951 / 1068 |
| 2 | 120.140 | 411 | 0 | 3.421 | 530 / 859 / 985 / 1228 |

`.artifacts/043-linux-load.log` 中 RSS 采样 37,284—44,780 KiB，文件描述符 11—16 个。服务无重启，结束后活动数和审计故障数均为零，无阻断、无未决任务。PostgreSQL 增加 534 个成功终态、1,602 条事件。两组容量测试在加强 JSON 类型比较前执行，旧比较器能区分版本值但会把布尔值与整数等同。`python3.14 scripts/test_harness.py HarnessTests.test_managed_load` 先复现问题，再改用排序后的 JSON 精确比较，补验分位数、无样本和首次 503 停止。没有把这组短测计入 Darwin 的持续时间。

## H4309 故障与恢复点

首轮 `.artifacts/043-linux-drill.log` 在三行库存库中撤销 `metric.completions` 插入权限，查询返回 503，确认 `blocked=true`、审计失败一次。恢复授权后通过 `systemctl kill --signal=SIGKILL --kill-who=main metric.service` 触发自动重启，未决任务仍阻断新查询。检查 `SHOW PROCESSLIST` 已无读取账号会话后，提交 `verified_stopped` 完成人工核查流程，首次核对通过的读距强杀 5.462 秒，含模板重启等待与自动化核查时间。

正常停服并导出三行明细，`pg_dump -Fc` 备份目录，重启后另外完成一笔查询。再次停服，用 `pg_restore --exit-on-error` 恢复至空库 `metric_copy`，保留原明细表并从快照写回新表。逐行核对明细、13 条完整审计事件、绑定指纹、发布历史、成功与已核查任务，验证恢复点后任务在源库成功、恢复库返回 404。撤流停服至恢复读和审计核验用时 1.409 秒。自开始目录备份到再次停服间隔 0.637 秒，恢复点后少 1 个任务和 3 条事件。该时间不代表业务 RPO。恢复期间沿用原集群、角色、配置和密钥。

加强 JSON 比对后在全新容器执行 `docker exec metric043-recheck python3 -u /root/drill.py`，强杀至核验读 5.515 秒，目录与样例恢复至核验读 1.429 秒。备份开始至再次停服 0.708 秒。恢复事件数和增量差异与首轮一致，最终 `active=0`、`blocked=false`、`audit_failures=0`、`pending_review=[]`，停机成功。见 `.artifacts/043-linux-recheck.log`。

在第二轮的恢复库上重建并核实百万行明细，执行 `python3 /root/managed_load.py --port 8080 --expected /root/expected.json --clients 2 --seconds 60 --window 30`。60.239 秒完成 246 次，全部通过新版 JSON 比对，4.084 QPS，p95 为 650 ms，p99 为 757 ms，无重启或未决任务。停服后再次用 `pg_dump -Fc` 备份 `metric_copy` 并恢复至空库 `metric_restore`。共 249 条成功记录和 755 条审计事件，逐行对比发布、绑定、准入、终态、事件、定义、来源、退役和格式共 9 张表，全部一致。建库、恢复及对账共 1.324 秒，未计备份和服务启动。见 `.artifacts/043-linux-postload.log`。

## 全仓检查

`python3 scripts/check.py` 六阶段全部退出 0，日志 `.artifacts/check.log`。Python 14 项通过，51 个规格零错误，格式、严格 Clippy 和 rustdoc 通过。Rust 默认 262 项通过，0 失败，21 项跳过。前一轮 H4301—H4305 的专项日志覆盖目录 7 项、查询 10 项、Doris 库 3 项、执行差分 1 项，排名包含一次重试。本轮未重复运行这 21 项。新增 harness 测试覆盖审查策略、实验环境限制、负载结果校验和样例恢复。`python3.14 scripts/test_harness.py HarnessTests.test_stock_backup` 在实现前因缺少 `stock_values` 失败，随后通过。

本轮用 Python 按相对路径核对 README、贡献指南、两本手册、代码阅读指引、产品边界及本报告中的 362 处本地文件引用，使用 `bash -n` 验证 65 段命令并解析 3 段 JSON。`python3.14 scripts/check_specs.py` 和 `git diff --check` 复查通过。

## 生产放行前

1. 处置 H4306 三项停维，复跑严格审查。未获取生产环境、业务样本、峰值与恢复目标，未批准风险例外。
2. 从审查通过的干净提交构建目标平台包，核实来源与摘要，在交付机器上复跑专项和 systemd 演练，核实隔离、最小权限、凭据轮换、告警与开机恢复。
3. 按[运维手册](../../docs/operations.md)复核真实分布下的混合负载、峰值和突发流量。未运行 24 小时或更长期的测试。核实尾延迟、审计表和磁盘增长、数据库连接和进程资源趋势。`/readyz` 只声明编译能力。
4. 按目标规模在独立环境实测整机、密钥、角色、时间点恢复与明细恢复，逐项核实备份后的撤销和权限变化，再对照业务 RTO、RPO。未验证跨机高可用、真实业务库迁移或生产部署。单 FE、单 BE、单受管进程和回环访问均为当前约束。

## 风险例外与闸门调整（2026-12-22）

Owner 于 2026-12-22 批准发布前的书面风险例外，见 [ADR-006](../../docs/decisions/006-unmaintained-dependency-exception.md)。范围是 `RUSTSEC-2026-0543`（chrono 0.4.45）、`RUSTSEC-2026-0555`（chrono-tz 0.10.4）、`RUSTSEC-2026-0542`（humantime 2.4.0），依据为 `docs/research/2026-12-22-unmaintained-deps-recheck.md` 第 7 节 (c)（分支 `jimmylu/deps-recheck`，提交 `255c655`，尚未合并）。`.github/workflows/security.yml` 的审查命令从 `cargo audit --file Cargo.lock --deny warnings` 改为 `cargo audit --file Cargo.lock --deny unsound`，cargo-audit 仍固定 0.22.1，未加忽略项。本节是本机实测；CI 上的结论要等改动合并并推送后由 workflow 给出。

本机实测。cargo-audit 0.22.1 装在仓库外的 `/tmp` 独立目录，不作为项目依赖。公告库用本机已有检出 `~/.cargo/advisory-dbs/advisory-db-3157b0e258782691`，提交 `52ec8d597d85924860284d81c7d210cffe204b07`（2026-12-21），`--no-fetch` 不联网刷新。含依赖树的完整输出见 `.artifacts/043-exception-deny-{warnings,unsound,unmaintained}.log`，每份 715 行；三条命令的前 714 行逐字节相同，只有末行不同。下方逐条列出省略依赖树段落的输出。

```sh
cargo install cargo-audit --version 0.22.1 --locked --root /tmp/cargo-audit-risk-exception
db="$HOME/.cargo/advisory-dbs/advisory-db-3157b0e258782691"
/tmp/cargo-audit-risk-exception/bin/cargo-audit audit --db "$db" --no-fetch --file Cargo.lock --deny warnings
/tmp/cargo-audit-risk-exception/bin/cargo-audit audit --db "$db" --no-fetch --file Cargo.lock --deny unsound
/tmp/cargo-audit-risk-exception/bin/cargo-audit audit --db "$db" --no-fetch --file Cargo.lock --deny unmaintained
```

| 命令 | 退出码 | 停维警告 | 末行 |
|---|---|---|---|
| (a) `--deny warnings`，改动前 | 1 | 3 条：chrono、chrono-tz、humantime | `error: 3 denied warnings found!` |
| (b) `--deny unsound`，改动后 | 0 | 3 条仍逐条打印 | `warning: 3 allowed warnings found` |
| (c) `--deny unmaintained` | 1 | 3 条 | `error: 3 denied warnings found!` |

(a) `--deny warnings`，退出码 1：

```
      Loaded 1667 security advisories (from /Users/jimmylu/.cargo/advisory-dbs/advisory-db-3157b0e258782691)
    Scanning Cargo.lock for vulnerabilities (401 crate dependencies)
Crate:     chrono
Version:   0.4.45
Warning:   unmaintained
Title:     chrono is unmaintained
Date:      2026-09-14
ID:        RUSTSEC-2026-0543
URL:       https://rustsec.org/advisories/RUSTSEC-2026-0543
Crate:     chrono-tz
Version:   0.10.4
Warning:   unmaintained
Title:     chrono-tz is unmaintained
Date:      2026-09-14
ID:        RUSTSEC-2026-0555
URL:       https://rustsec.org/advisories/RUSTSEC-2026-0555
Crate:     humantime
Version:   2.4.0
Warning:   unmaintained
Title:     humantime is unmaintained
Date:      2026-09-14
ID:        RUSTSEC-2026-0542
URL:       https://rustsec.org/advisories/RUSTSEC-2026-0542
error: 3 denied warnings found!
```

(b) `--deny unsound`，退出码 0：

```
      Loaded 1667 security advisories (from /Users/jimmylu/.cargo/advisory-dbs/advisory-db-3157b0e258782691)
    Scanning Cargo.lock for vulnerabilities (401 crate dependencies)
Crate:     chrono
Version:   0.4.45
Warning:   unmaintained
Title:     chrono is unmaintained
Date:      2026-09-14
ID:        RUSTSEC-2026-0543
URL:       https://rustsec.org/advisories/RUSTSEC-2026-0543
Crate:     chrono-tz
Version:   0.10.4
Warning:   unmaintained
Title:     chrono-tz is unmaintained
Date:      2026-09-14
ID:        RUSTSEC-2026-0555
URL:       https://rustsec.org/advisories/RUSTSEC-2026-0555
Crate:     humantime
Version:   2.4.0
Warning:   unmaintained
Title:     humantime is unmaintained
Date:      2026-09-14
ID:        RUSTSEC-2026-0542
URL:       https://rustsec.org/advisories/RUSTSEC-2026-0542
warning: 3 allowed warnings found
```

(c) `--deny unmaintained`，退出码 1：

```
      Loaded 1667 security advisories (from /Users/jimmylu/.cargo/advisory-dbs/advisory-db-3157b0e258782691)
    Scanning Cargo.lock for vulnerabilities (401 crate dependencies)
Crate:     chrono
Version:   0.4.45
Warning:   unmaintained
Title:     chrono is unmaintained
Date:      2026-09-14
ID:        RUSTSEC-2026-0543
URL:       https://rustsec.org/advisories/RUSTSEC-2026-0543
Crate:     chrono-tz
Version:   0.10.4
Warning:   unmaintained
Title:     chrono-tz is unmaintained
Date:      2026-09-14
ID:        RUSTSEC-2026-0555
URL:       https://rustsec.org/advisories/RUSTSEC-2026-0555
Crate:     humantime
Version:   2.4.0
Warning:   unmaintained
Title:     humantime is unmaintained
Date:      2026-09-14
ID:        RUSTSEC-2026-0542
URL:       https://rustsec.org/advisories/RUSTSEC-2026-0542
error: 3 denied warnings found!
```

三条命令都对照 1,667 条公告和 401 个依赖，0 条已知漏洞。(b) 证明停维警告放行但仍逐条可见，(c) 证明闸门没有失效。

限制：

- 本机实测；CI 上的结论要等改动合并并推送后由 workflow 给出。工作流命令不带 `--db` 与 `--no-fetch`，在 runner 上自行拉取公告库，本机结果用的是 2026-12-21 的本机检出。
- 0.22.1 的 `--deny` 没有单独的 notice 项，`cargo-audit audit --help` 写的是 `exit with an error on: warnings (any), unmaintained, unsound, yanked`。`--deny unsound` 下 notice 与 yanked 警告也不导致失败。
- 未修改 `Cargo.toml`、`Cargo.lock`、`crates/`，未升级依赖，未打标签、未推送、未合并。`specs/043-doris-service-acceptance/spec.md` H4306 仍写"停维项仍须导致严格审查失败"，本轮未改 spec。
- `.artifacts/043-exception-deny-*.log` 是本机日志，未随仓库提交。

本节首轮 `python3 scripts/check.py` 的结果不能作为门禁结论：它在 00:58:35 启动，`security.yml` 的改动在 00:59:08 才落盘，第一步 `test_harness.py` 跑的是改动前的文件，之后没有任何一步重跑它。改动后的实际状态是 `test_advisory_policy` 失败（15 项中 1 项），原断言要求 workflow 含 `cargo audit --file Cargo.lock --deny warnings`。已把断言改为 `--deny unsound`，保留 `--ignore` 断言，并加断言仓库里不存在 `audit.toml` 与 `.cargo/audit.toml`。

在 `test_harness.py`（09:02:28）与 ADR-006（09:02:41）改动落盘后重跑 `python3 scripts/check.py`，日志见 `.artifacts/check.log`。每一步的实际退出码：

| 步骤 | 退出码 | 结果 |
|---|---|---|
| `python3 scripts/test_harness.py` | 0 | 15 项通过 |
| `python3 scripts/check_specs.py` | 0 | 69 个切片，0 个错误 |
| `cargo fmt --all --check` | 0 | 通过 |
| `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | 0 | 通过 |
| `cargo test --workspace --all-features --locked` | 0 | 308 通过、0 失败、51 跳过 |
| `cargo doc --workspace --no-deps --locked` | 0 | 通过 |
| `python3 scripts/check_split.py` | 0 | 6 项通过 |
| `python3 scripts/check_tls.py` | 0 | 6 项通过 |
| `python3 scripts/check_console.py` | 0 | 9 项通过 |

本段追加后重跑 `python3 scripts/test_harness.py` 与 `python3 scripts/check_specs.py`，退出码均为 0；`git diff --check` 通过。

## 规格文字对齐（2026-12-22）

上一节末尾写"`spec.md` H4306 仍写'停维项仍须导致严格审查失败'，本轮未改 spec"。发布定稿时按 owner 已批准的 ADR-006 对齐：H4306 保留"停维项仍须导致严格审查失败，禁止忽略或自行批准风险"，并补上例外期间的执行方式；`tasks.md` 的"消除停维风险并通过严格审查"补注发布前由书面风险例外替代。上一节其余历史记录不改。

上一节引用的 `docs/research/2026-12-22-unmaintained-deps-recheck.md` 当时在分支 `jimmylu/deps-recheck`（提交 `255c655`），现已合入 `main`，路径不变。
