# 040 验收记录

基线 `18685bb`。Darwin x86_64、Rust 1.98.1、本机临时 PostgreSQL 14.17、Docker 镜像 `apache/doris:all-in-one-4.1.3`，实测 `doris-4.1.3-rc02-7126cf65d96`、UTC、Doris 超时 15 秒。未增加依赖。

## 失败证据与专项

- H4001 旧 `target/debug/metric model publish --help` 返回 `INVALID_REQUEST`。`cargo test --workspace --locked --all-features --test catalog -- managed_mode` 在缺少命令时退出 101。增加显式开关和子命令后通过。目录未启用时禁止受管模式。
- H4002 新增 `preflight_all_queries` 后首次库测试报 `BoundReader` 缺少 `preflight`，并发编译还遇到建设中的 `publish` 模块缺失。补齐后 `cargo test --workspace --locked --all-features --lib -- restricts_source_binding checks_plans_and_lineage preflight_all_queries` 通过 3 项。空清单、第二条越界和明细损失分别返回 `InvalidRequest`、`UnverifiedCombination`、`DataLoss`，未进入连接步骤。
- H4003 `cargo test --workspace --locked --all-features --test catalog -- --include-ignored --nocapture` 最终 7 项通过。测试使用回环 CLI、HTTP 及独立临时库。库存样本、手算和 DataFusion 来自[期末库存夹具](../../crates/test-support/oracle/closing.rs)，原始定义与有序列见[库存输入](../../crates/metric-doris/src/models/inventory_snapshots.json)。沿用 [037 自动 SQL 和参数](../037-semi-additive/results.txt) 的 `closing_regions` 与 `closing_leap`，绑定实际物理表 `internal.readonly_lab.stock_detail`。只执行自动改写，无手写业务 SQL、通用下推或本地补偿。

## 真实执行结果

最后一轮观测见 [results.jsonl](results.jsonl)。输入 `approved=1`，日期从 2024-02-28 起，截止日不含。先在区域和仓库内取末日，再汇总同日明细，金额 `decimal(22,2)`。逐列核对有序 schema、NULL 和每一行字符串。

| 发布 / 版本 / 绑定 | 截止日 | 区域 1 | 区域 2 | NULL 区域 |
|---|---|---|---|---|
| 1 / 1 / 7 | 03-03 | 12、12.60 | NULL、NULL | 2、-1.25 |
| 2 / 2 / 7 | 03-01 | 15、15.10 | 9、9.00 | 2、-1.25 |

- 首发重放返回同一记录。两个请求同时以发布 1 为基线，只有一个成功追加发布 2。重复查询 ID、调用方 SQL、缺权限、历史越权、未许可日期、破坏性删除、未复核的查询修改和缺失绑定均拒绝。
- 临时 PostgreSQL 触发器在准入插入前用序列同步。查询已解析发布 2，等待回滚提交为发布 3 后再继续，仍返回发布 2 的闰日结果。新请求无法执行已撤下的发布 2。发布 3 指向版本 1，记录移除 `leap`。
- 重启后同号绑定更换物理表被拒，恢复原配置可查发布 3。撤销准入 INSERT 权限时无结果。删除临时物理表后发布和查询均拒绝，发布号保持 3。撤销终态 INSERT 权限使服务阻断，即使恢复授权也不自动解阻，重启核对未完成任务失败。

## 共同门禁

`python3 scripts/check.py` 六阶段退出 0，日志 `.artifacts/check.log`。Python 9 项通过，48 个切片规格零错误，格式、严格 Clippy、rustdoc 通过。Rust 257 项通过，0 项失败，17 项默认跳过，其中三个目录集成测试已在专项显式通过。`git diff --check` 和新增文件行尾检查通过。用 `jq` 核对 README 的创建请求和结果文件中的三份响应。

## 范围

未运行远端 CI、跨库版本矩阵、压测或生产部署。仅对库存模型运行受管路径。全部内置许可仍由已有离线测试覆盖。未做并发 DDL 的原子性保证。主动取消、状态查询、细粒度模型授权、拒绝事件和运维恢复流程留给 041。
