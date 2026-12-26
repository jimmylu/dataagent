# 047b 验收记录

2026-12-16 基线 `6b5648d`。旧版本机 `metric -c 'select region,warehouse from inventory_metrics group by region,warehouse;' --format json` 返回 `POLICY_BLOCKED`，已构建的 `tests::approved_model_contracts` 通过。旧服务运行新增隔离库用例时，原句退出 2。

## 定位与复验

```bash
cargo test --locked --workspace --all-features --lib dynamic_plan_policy
PATH="$PWD/.artifacts/lab-tools/bin:$PATH" cargo zigbuild --locked --release -p metric-server --target x86_64-unknown-linux-gnu.2.35 -j 6
python3.14 scripts/check_compose.py target/x86_64-unknown-linux-gnu/release Delivery.test_console_inventory -v
```

首版动态策略通过离线准入，真实 PTY 仍收到 `POLICY_BLOCKED`。用 `lab_doris --column-type-info -vvv` 手写等价的嵌套分组 SELECT，发现 `warehouse BIGINT NOT NULL` 返回 `LONGLONG`，标记只有 `NUM`。在 `dynamic_plan_policy` 模拟第二列缺少非空标记，得到 `ColumnMismatch(1)`。修复后专项通过，实际 NULL 仍为 `UnexpectedNull`，换列仍拒绝。重新编译服务后隔离容器专项通过，用时 75.437 秒。

## 真实查询

Linux amd64，PostgreSQL 16，Doris 4.1.3 单 FE 和单 BE，UTC。使用 [运维手册](../../docs/operations.md) 库表、三行输入和 `inventory_snapshots.json`，发布 1、绑定 7。下列结果均由服务编译后执行，原 SQL 与断言见 [Compose 验收脚本](../../scripts/check_compose.py)。

- H4721 原 SQL 在 PTY 和 `metric -c` 中返回地区 1 的仓库 10 和 20。未提供排序时按集合核对。额外插入 `approved=0` 的地区 9、仓库 99 后仍然只有两组。空集保留 `region` 列。
- H4722 从 2 月 29 日起按仓库分组，按件数倒序取第一名，返回 `10,7,7.10,1`。全局平均金额为 `(3.20+7.10+5.50)/3`，得到 `decimal(16,6)` 的 `5.266667`，去重仓库数为 2。按日期过滤聚合后件数大于 3 得到 2 月 29 日的 5 和 3 月 1 日的 7。另加 4 月 10 日空区域、空金额行，空值筛选得到 `[null,null]`。期末截止日改为 4 月 3 日，追加 3 月 2 日快照后得到 `14,14.80`。
- H4723 同一截止日对仅有 `execute`、`sql` 的身份返回 422。无 SQL 权、越权传策略、隐藏列、多语句、撤销发布和重复编号均按合同拒绝。状态、审计、发布历史一致。
- H4724 动态排名拒绝。缺少模型过滤列的保真声明、明细粒度失真分别在离线测试得到 `MissingSourceFact`、`DataLoss`。未启用本地补偿，通用报告仍为 `Unverified`。
- H4725 真实查询同时包含可空 `region` 与非空 `warehouse`。协议修复只适用于物理表绑定下直接输出的分组列。

## 本机升级

`docker build --platform linux/amd64 --pull=false -t metric-server:047b -f deploy/Dockerfile target/x86_64-unknown-linux-gnu/release` 得到与隔离验收相同的镜像 `236ec2e60821`。备份原身份配置和 `env.sh`，确认无活动及待复核任务。仅为实验账号 `shop/tester` 增加 `managed.dynamic_sql`。运行 `lab_api stop metric-api`、`lab_api up -d --no-build --force-recreate metric-api`、`lab_wait_api`，更新本机镜像设置并保留原镜像。

本机 `metric` PTY 原句返回 `(1,20)` 和 `(1,10)`，`\status` 为 `success`。按两列升序查询得到相反顺序。手册中的按仓库和日期分组样例返回仓库 10 在 3 月 2 日的 18 件。本机保留原有 5 行明细，`metric -f ~/metric-lab/total.sql --format table` 仍为 23 件、24.10 元。发布 1、定义 1、绑定 7 未变。

## 最终检查

- `PATH="$PWD/.artifacts/lab-tools/bin:$PATH" cargo zigbuild --locked --release -p metric-cli --target x86_64-unknown-linux-gnu.2.35 -j 4` 成功。`python3.14 scripts/check_compose.py target/x86_64-unknown-linux-gnu/release -v` 两项通过，用时 192.055 秒。镜像回退用同一版服务代码和两种基础镜像，未演练本机旧版应用回退。
- `python3 scripts/check.py` 九个阶段均退出 0。Rust 通过 270 项、失败 0 项、默认忽略 22 项。进程拆分、TLS、控制台分别通过 6、6、7 项。`python3.14 scripts/check_specs.py` 检查 57 个切片。`git diff --check` 通过。
- 真实动态查询使用库存样例，未穷举所有模型组合。未运行远端 CI、生产负载或全量忽略测试。
