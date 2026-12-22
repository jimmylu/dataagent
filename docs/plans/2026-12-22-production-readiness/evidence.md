# 演练证据：本机 1/10 规模冒烟

日期：2026-12-22。本文件记录本任务实际执行的命令、结果与限制；未运行的项目单独列出。
目标主机步骤见 [target-host-acceptance.md](target-host-acceptance.md)，方案与盘点见 [README.md](README.md)。

原始结果文件在 `.artifacts/acceptance/metric-accept/`（已被 `.gitignore` 排除，不提交）：
`smoke-1qps.jsonl`、`soak-3qps/run.jsonl`、`sweep-4.5qps.jsonl`、`sweep-6qps.jsonl`、`burst-9qps.jsonl`、
`recovery-10m.jsonl`、`workload.json`。实验凭据、状态文件与服务日志已在演练结束后删除。

## 1. 环境

| 项 | 实际值 |
|---|---|
| 主机 | macOS Darwin 24.6.0，16 核；Docker Desktop 29.9.3，虚拟机内存 7.652 GiB |
| 受管服务 | 本 worktree 的 `cargo build --release --locked` 产物（宿主 Darwin 二进制）；本机无 zig/cargo-zigbuild，未构建 linux/amd64 包 |
| 进程 | 两个受管进程：store `127.0.0.1:19081`（PID 34660）、period `127.0.0.1:19082`（PID 34661） |
| 数据库 | 一次性 PostgreSQL 16（`postgres:16-alpine`，`127.0.0.1:19083`）与 Doris（`apache/doris:all-in-one-4.1.3`，`127.0.0.1:19084`），项目名 `metric-accept` |
| 规模 | 两张明细表，各 1000 万行（§2.1 的 1/10） |
| 主机负载 | 最后一轮负载与恢复演练期间 `uptime` 负载均值约 8—11 |

## 2. 全仓检查

```
python3 scripts/check.py
```

12:17—12:38 运行，退出码 0，日志 `/tmp/accept-logs/check.log`。九个步骤全部执行：`test_harness.py`、`check_specs.py`、
`cargo fmt --all --check`、`cargo clippy … -D warnings`、`cargo test --workspace --all-features --locked`、
`cargo doc --workspace --no-deps --locked`、`check_split.py`、`check_tls.py`（6 项通过）、`check_console.py`（9 项通过）。
日志中 46 行 `test result: ok`，无失败。

限制：检查在负载脚本最后一次修改（限速边界容差）之前运行；`scripts/acceptance/` 不在检查范围内。

## 3. 本机环境

```
python3 scripts/acceptance/lab.py --project metric-accept up --rows 10000000
```

12:25 完成，生成负载规格 `workload.json`（含独立 SQL 重算的期望结果）与恢复手册 `runbook.json`。
`lab.py` 只操作带 `metric.acceptance.project` 标签的容器，项目名不得以 `metric-lab` 开头；全程未触碰 `metric-lab-*` 容器。

## 4. 混合负载

最终版 `workload.py`，新建的 1000 万行环境。`--audit-cmd` 为 `python3 scripts/acceptance/lab.py --project metric-accept sample`。

| 运行 | 请求 | 成功 | 错误 | 不符 | p50 | p95 | p99 | max | 迟到 p95 | 判定 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|
| 1 QPS × 180 秒 | 180 | 180 | 0 | 0 | 211 | 278 | 346 | 354 | 10 | 通过 |
| 3 QPS × 600 秒（`soak.sh`） | 1800 | 1800 | 0 | 0 | 200 | 239 | 278 | 426 | 10 | 通过 |
| 4.5 QPS × 60 秒 | 270 | 270 | 0 | 0 | 202 | 252 | 274 | 326 | 9 | 通过 |
| 6 QPS × 60 秒 | 360 | 356 | 4 | 0 | 247 | 324 | 342 | 393 | 8 | 未通过（错误率 1.11%） |
| 9 QPS × 60 秒 | 540 | 375 | 165 | 0 | 266 | 327 | 382 | 449 | 8 | 未通过（错误率 30.56%） |

延迟单位为毫秒。全部错误都是 `http_503_CATALOG_UNAVAILABLE`；6 QPS 与 9 QPS 的判定上限为 0.5%。
9 QPS 实际完成 6.237 QPS。前三次运行对照 `targets.json`（`--enforce-targets`），后两次只对照错误率。

### 4.1 3 QPS × 10 分钟的命令

```
. .artifacts/acceptance/metric-accept/lab.env
sh scripts/acceptance/soak.sh start --dir .artifacts/acceptance/metric-accept/soak-3qps \
  --spec .artifacts/acceptance/metric-accept/workload.json --qps 3 --seconds 600 --concurrency 8 --window 60 \
  --service-pid 34660 --service-pid 34661 \
  --audit-cmd 'python3 scripts/acceptance/lab.py --project metric-accept sample' \
  --max-error-rate 0.001 --targets scripts/acceptance/targets.json --enforce-targets
```

12:41—12:51 运行，退出码 0。`soak.sh` 用 `nohup` 启动并写 PID 文件，agent 会话结束后仍继续运行。

1 QPS × 3 分钟用同一组参数，改为 `--qps 1 --seconds 180`，直接运行 `workload.py`，12:38—12:41，退出码 0。
4.5、6 QPS 短测为 `--concurrency 16 --window 30 --max-error-rate 0.005`；9 QPS 另加 `--enforce-targets`。

### 4.2 混合比例（3 QPS × 10 分钟）

| 类 | 成功数 | 占比 | 目标 | p95（毫秒） |
|---|---:|---:|---:|---:|
| 单模型聚合 | 1424 | 79.1% | 80% | 233 |
| 多维分组过滤 | 279 | 15.5% | 15% | 218 |
| 排名（窗口类） | 59 | 3.3% | 5%（窗口、排名、同比环比合计） | 244 |
| 同比环比 | 38 | 2.1% | 同上 | 331 |

窗口、排名、同比环比合计 97 次，5.4%。1 QPS 短测样本小：149 / 24 / 4 / 3。

### 4.3 审计、磁盘与进程 RSS

| 运行 | 审计事件 | 完成 | 准入 | 目录库增长（字节） | 磁盘余量变化（KiB） | store RSS | period RSS |
|---|---:|---:|---:|---:|---:|---|---|
| 1 QPS × 180 秒 | +540 | +180 | +180 | +409,600 | −6,920 | 10,600 → 15,076 KiB（+42.23%） | 11,012 → 13,344 KiB（+21.18%） |
| 3 QPS × 600 秒 | +5400 | +1800 | +1800 | +2,793,472 | −47,636 | 16,180 → 18,855 KiB（+16.53%） | 13,705 → 14,580 KiB（+6.38%） |
| 4.5 QPS × 60 秒 | +810 | +270 | +270 | +368,640 | −8,996 | 19,640 → 19,852 KiB（+1.08%） | 14,836 → 14,984 KiB（+1.00%） |
| 6 QPS × 60 秒 | +1072 | +356 | +356 | +720,896 | −13,052 | 19,852 → 19,956 KiB（+0.52%） | 14,984 → 15,060 KiB（+0.51%） |
| 9 QPS × 60 秒 | +1290 | +375 | +375 | +524,288 | −10,424 | 18,796 → 19,900 KiB（+5.87%） | 14,552 → 14,900 KiB（+2.39%） |

每个成功请求产生 3 条审计事件、1 条完成记录、1 条准入记录；被拒绝的请求不产生完成与准入记录。
RSS 为首尾各最多 5 个采样的均值（3 QPS 运行为各 3 个采样，其余为各 1 个采样）。

限制：store 进程在 1 QPS 短测中增长 42.23%，超过长稳判据的 10%。这是进程冷启动后的爬升：
同一进程在随后的运行里从 16,180 KiB 升到 18,855 KiB，再到 19,956 KiB，增幅逐次变小。
10—20 分钟的样本不能判断 24 小时是否达标，该项须由长稳运行判定。

### 4.4 配额边界

两个受管进程、每个进程配额 2 时，4.5 QPS 无拒绝，6 QPS 出现 4 次拒绝，9 QPS（本机 1/10 的突发）拒绝率 30.56%，
成功请求的延迟仍在目标内。结论：本机配置在 4.5—6 QPS 之间开始出现 503，达不到 9 QPS。

### 4.5 被取代的早期运行

以下几次在限速器修正前、且主机负载均值 45—127（有外部 rustc 进程）时运行，两个因素未分离，不能单独归因：

| 运行 | 请求 | 成功 | 错误 | p50 | p95 | p99 | 判定 |
|---|---:|---:|---:|---:|---:|---:|---|
| 3 QPS × 600 秒（12:02） | 1795 | 1652 | 143（7.97%） | 563 | 837 | 1785 | 未通过 |
| 3 QPS × 600 秒（12:13） | 1801 | 1374 | 427（23.71%） | 646 | 1347 | 1876 | 未通过 |
| 1 QPS × 180 秒（12:17） | — | — | 0 | 482 | 741 | 977 | 通过 |

另有一次重启前的 3 QPS × 10 分钟运行，拒绝率 4.94%，结果文件未留存。

## 5. 恢复演练

```
python3 scripts/acceptance/recovery_drill.py --runbook .artifacts/acceptance/metric-accept/runbook.json \
  --confirm-disposable --output .artifacts/acceptance/metric-accept/recovery-10m.jsonl
```

11:51 完成，退出码 0，五个场景全部达标。RTO 从故障注入开始到恢复后第一次核验查询成功；RPO 取备份完成到故障发生的窗口，
时间点恢复取最后重放事务到故障的窗口。

| 场景 | RTO 实测（秒） | RTO 目标（秒） | RPO 实测（秒） | RPO 目标（秒） | 丢失核对 |
|---|---:|---:|---:|---:|---|
| 整机恢复 | 155.898 | 7200 | 目录库 77.262；明细 1.55 | ≤ 900；≤ 86400 | 备份后审计事件 14 → 11，少 3 |
| 密钥恢复与轮换 | 3.093 | 3600 | 0.0 | 0 | — |
| 角色与权限恢复 | 4.208 | 3600 | 0.856 | ≤ 900 | 表级授权 18 → 18，少 0 |
| 目录库时间点恢复 | 9.143 | 3600 | 7.635 | ≤ 900 | 目标时间点审计事件 37 → 37，少 0；之后 41 → 37，少 4 |
| 明细恢复 | 25.59 | 14400 | 1.823 | ≤ 86400 | 备份后新增明细行 10,001,000 → 10,000,000，少 1000 |

耗时最长的步骤：整机恢复的 `restore` 149.275 秒、`backup_detail` 75.711 秒（两张表各 20 个分块，各 1000 万行）；
明细恢复的 `backup_detail` 87.247 秒、`restore` 23.494 秒；时间点恢复的 `restore` 4.731 秒。
每个场景都核对了备份之后的撤销与授权变化，并在恢复后重新施加。

限制：这是本机 1/10 规模、单 FE 单 BE、实验凭据、一次性容器上的结果；备份方式是 `pg_basebackup` 加 WAL 归档、
`pg_dumpall -g` 与分块 TSV 导出，不代表目标主机的备份方式与全规模耗时。

### 5.1 演练中发现并修正的脚本缺陷

| 现象 | 原因 | 修正 |
|---|---|---|
| 1000 万行明细导出失败：`MEM_LIMIT_EXCEEDED`（外部 `metric-lab-doris` 占用约 2.3 GiB，可用内存约 387 MB） | 整表一次导出 | `lab.py backup-detail` 按首列范围分块、失败重试、逐块核对行数 |
| 角色恢复失败：`role "metric_service_period" already exists` | 整机恢复后重放 `pg_dumpall -g`，其中 `CREATE ROLE postgres;` 在新集群必然冲突 | 去掉该行，其余角色改为幂等创建；已验证可重复重放 |
| 时间点恢复失败：`recovery ended before configured recovery target was reached`，随后归档命令一直失败 | 恢复出的集群沿用时间线 1 的段名，旧归档目录里有同名 WAL 段 | `start_postgres` 先清空归档目录；停库前等待切换后的 WAL 段归档；恢复失败时立即报错并附日志 |

## 6. 限速自测

```
python3 scripts/acceptance/workload.py --spec /tmp/accept-logs/stub-spec.json --qps 5 --seconds 30 \
  --hourly-burst 30@5 --burst-every 10 --concurrency 32 --window 5 --max-error-rate 0.001 \
  --output /tmp/accept-logs/stub-run5.jsonl
```

对本地桩服务运行：400 个请求全部发出并成功，六个窗口依次为 26 / 25 / 150 / 25 / 150 / 24，判定通过。
修正前的版本在同样的参数下只发出 192 个（预排到结束时刻之后）或 396 个（浮点边界使首次突发晚一个周期）。

同时修正：`total` 记录改为全程汇总（原先是最后一个窗口）；RSS 增长改用首尾各最多 5 个采样的均值。

限制：桩服务与规格在 `/tmp/accept-logs/`，未纳入仓库。

## 7. 拆除

```
python3 scripts/acceptance/lab.py --project metric-accept down
```

退出码 0。复查无 `metric-accept` 容器、卷、网络，本任务的两个 `metric-server` 进程已结束。
随后删除 `lab.env`、`secrets.json`、`state.json`、`runbook.json`、服务日志与 `soak-3qps` 的 PID 文件和运行日志；
保留的结果文件中检索两个实验令牌，命中 0 处。

拆除时主机上有一个不属于本任务的 `metric-server` 进程（`release-acceptance` 工作树的调试二进制），未触碰。
`metric-lab-*` 三个容器在主机重启后处于 `Exited (255)`，全程未触碰。

## 8. 未运行的命令与原因

| 项 | 原因 |
|---|---|
| 24 小时长稳（`soak.sh`，平均 5 QPS，每小时 30 QPS × 1 分钟） | 任务约束不执行；脚本的脱离运行只用 3 QPS × 10 分钟验证 |
| 日常峰值 10 QPS × 1 小时、突发 30 QPS × 5 分钟 | 全规模项；本机 9 QPS 已出现 30.56% 拒绝 |
| 真实分布的数据与负载 | 需要 owner 提供目标规模与分布 |
| 目标平台（linux/amd64）构建、交付机器复跑 043 专项与 systemd 演练 | 需要构建机与交付机器；本机无交叉编译工具 |
| 目标主机部署、放量检查、负载与恢复验收 | 远端部署与外部写操作，需单独授权 |
| 真实凭据轮换与密钥管理工具对接 | 不接入真实凭据 |
| `scripts/benchmark_compile.py` 复测计划开销 | 本任务未重跑；043 evidence 记录的编译 p95 为 CLI 49.591—86.732 ms、HTTP 2.933—9.110 ms，在 100 ms 目标内 |
| `scripts/systemd_drill.py`、`scripts/check_compose.py`、`scripts/check_database_network.py` | 只读核对，未运行、未修改 |
| 跨机高可用 | 043 evidence 已列为当前约束之外 |
