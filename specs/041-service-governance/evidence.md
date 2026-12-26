# 041 验收

基线 `9331fdd`。Darwin x86_64，Rust 1.98.1，临时 PostgreSQL 14.17，Docker Desktop 上的 `apache/doris:all-in-one-4.1.3`，实测 `doris-4.1.3-rc02-7126cf65d96`、UTC、超时 15 秒。无新增依赖。

## 基线和失败记录

- `cargo test --workspace --locked --all-features --test catalog -- managed_mode` 通过原命令基线。旧 `target/debug/metric model status --help` 退出 2，返回 `INVALID_REQUEST`。直接运行旧测试二进制的 `governance_commands` 因命令缺失失败。从仓库根直接运行 `workspace_access` 找不到相对路径，在 `crates/metric-cli` 下运行确认旧服务拒绝新配置。并行排队的 Cargo 命令在目录与 API 接口切换期间遇到 `admit`、`complete` 及错误枚举不匹配，接通两层后恢复。
- 首轮目录专项 9 通过、1 失败。8 个慢正文占住接收名额，DELETE 已返回 202，紧随其后的状态读取返回 503。通过 `RUST_BACKTRACE=1` 定位后，为状态和取消各保留 2 个名额。测试在释放慢正文前验证 `/healthz`、取消和状态，再等普通目录可响应后验证执行仍受配额限制。
- `cargo test --workspace --locked --all-features --test catalog -- --ignored controlled_queries` 首次追加两个未决任务的断言时缺少 `pending_review` 列表。补齐启动核查清单后，在目录专项通过。

## 专项记录

- H4101、H4102 验证命令入口、非法 ID、两个工作区同名同键创建、越权重放、缺来源、读取定义、审计可见性、二次启动及格式隔离。撤销事件表 INSERT 后创建失败，恢复权限后目录为空。审计投影未出现测试口令、令牌、SQL、定义或行值。
- H4103 复用 [040 库存输入与结果](../040-managed-publications/evidence.md)。查询状态与审计分别核对所有者、发布号和终态。固定发布 1 的区域 1 为 `12 / 12.60`，发布 2 为 `15 / 15.10`。终态写入失败返回 503，记录故障计数并阻断新执行。无核查权限时重启失败。
- H4104 临时 PostgreSQL 注入测试发布并由 TCP 监听器暂停握手。校验工作区越权取消、代取消、慢正文、配额 1、断连后进程中断、重启阻断和逐个核查。第二条未确认记录通过 SQL 构造。核查前后没有向旧连接发起控制或重放。`cargo test --workspace --locked --all-features --test query -- --include-ignored http_queries_local_doris query_lifecycle` 通过 2 项，另在 030 路径使用真实 Doris 连接验证断连清理、主动取消和控制连接失败。

- H4105 `model_access` 验证 `null`、非法名称与未知授权字段被拒绝。声明模型名称不会自动获得定义、审计、代取消、恢复或撤销权限。

## 最终验证

`cargo test --workspace --locked --all-features --test catalog -- --include-ignored --nocapture` 最终 10 项通过，0 失败，0 跳过。日志 `.artifacts/catalog-041-final.log`。在 H4103 中用 PostgreSQL 触发器暂停历史查询的准入，撤销发布 1 后放行。原请求返回 `CANCELLED`，对应 ID 没有 `run` 事件。后续历史查询与回滚至该发布均返回 `FORBIDDEN`。先前回滚产生的独立发布 3 保持可用。

`python3 scripts/check.py` 六阶段退出 0。Python 9 项通过，49 个规格零错误，格式、严格 Clippy、rustdoc 通过。Rust 259 项通过、0 失败、19 项默认跳过，日志 `.artifacts/check.log`。最后两项测试补充于 Clippy 阶段之后，已由全仓测试与最终目录专项运行。另行执行 `cargo fmt --all --check`、`python3.14 scripts/check_specs.py` 与 `git diff --check` 通过。

## 限制

未执行远端 CI、生产迁移、多机故障、Release 压测或跨版本矩阵。此轮验证控制正确性，不提供吞吐、p95 或峰值内存结论。一个目录库只运行一个受管进程，其他工作区不共享该进程的 Doris 绑定。核实后端终止由运维人员负责。身份配置变更需重启。格式 3 不回填旧事件，既有发布、准入和终态仍从原表读取。
