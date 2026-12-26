# 042 验收

基线 `2c72582`，Darwin x86_64、Rust 1.98.1、PostgreSQL 14.17、Docker Desktop。无新增依赖。`git ls-remote origin refs/heads/main` 核对基线已推送，`gh run view 49497949068 --json status,conclusion,headSha` 返回 041 的 `quality` 成功。

## 基线与失败记录

- `cargo test --workspace --all-features --locked --test catalog -- governance_commands` 通过 1 项。原 `target/debug/metric ddl --help` 报未知子命令，退出 2。新增 `cargo test --workspace --all-features --locked --test catalog -- ddl_command` 在旧入口失败，退出 101。接入解析器时 `cargo test --workspace --all-features --locked --lib -- ddl_syntax` 先因缺少 `definition_at` 和 `retire` 无法编译。
- `cargo test --workspace --all-features --locked --lib --test catalog -- --include-ignored ddl_ upgrade_backup controlled_queries --nocapture` 首轮五项通过。扩展目录专项后，首轮 12 项通过，`controlled_queries` 的临时 `pg_ctl` 未能启动，原日志不足以确定原因。测试改为 `initdb` 后再选端口并在失败时输出启动日志，后续启动成功。
- `cargo test --workspace --locked --all-features --test catalog -- --include-ignored --skip managed_inventory --nocapture` 的新增断言复现了退役后的 `totals` 仍出现在变更报告的问题。列表与下游检索共用活动模型筛选条件后，报告的 `downstream` 为空，历史血缘仍指向 `orders`。

## 验收映射

- H4201 `ddl_syntax` 验证 UTF-8、CRLF、分号、美元标签与正文末尾的部分标签往返。拒绝额外语句、物理表操作、级联和不闭合正文。
- H4202 `ddl_command` 验证命令行帮助及非法参数脱敏。临时服务另核对非法语句只返回 `INVALID_DDL` 与字节偏移 5。
- H4203 `ddl_lifecycle` 经 CLI 调用真实回环 HTTP。在另一工作区用 `SHOW CREATE` 重建，对照定义、来源、表结构和查询输出。核对同键跨入口重放、越权、基线冲突、退役竞争和重启后的隔离。撤销事件写权限后退役回滚，恢复后并发请求只有一个成功。退役后旧入口拒绝保存、检查、发布和新增依赖。
- H4204 `controlled_queries` 经本机 TCP 暂停握手，检查发布、在途与取消中的任务阻止退役。撤销并确认取消后允许退役，新执行返回 `NOT_FOUND`。`managed_inventory` 用目录 DDL 创建库存版本，`model create` 同键重放得到相同快照。实际 Doris `doris-4.1.3-rc02-7126cf65d96` 在 UTC 下验证固定发布，区域 1 的数量与金额分别为 `12 / 12.60` 和 `15 / 15.10`。
- H4205 `upgrade_backup` 在格式 2 创建库存快照，升级到 3 后写入事件。用 `pg_dump -Fc -n metric` 和 `pg_restore --exit-on-error` 恢复到同集群另一数据库。升级脚本在提交前断开，确认版本仍为 3 且退役表不存在。再执行完整升级并授予新表权限，复验原始快照与审计。

## 专项与限制

`cargo test --workspace --locked --all-features --test catalog -- --include-ignored --nocapture` 修复后 13 项通过，0 失败，0 跳过，日志 `.artifacts/catalog-042-final.log`。另用 `jq` 在库存样例上验证 README 的创建与替换请求转换。

追加待核查阻塞断言和双版本启动检查后，在基线 `2c72582` 的独立本机副本执行 `CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 cargo build --manifest-path "$base/Cargo.toml" --bin metric --offline --locked -j 6`。将 `METRIC_TEST_041_BIN` 设为该副本 `target/debug/metric` 的绝对路径，在 `crates/metric-cli` 运行 `../../target/debug/deps/catalog-8b320be2e7f242cf --include-ignored --nocapture`，13 项全部通过，日志 `.artifacts/catalog-042-legacy.log`。移除新增的 `retire` 配置项以共用身份配置。041 能在恢复出的格式 3 库读取既有审计，升级后拒绝启动。042 在格式 3 拒绝启动，升级后能读取原快照和审计。`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` 复查通过。

`python3 scripts/check.py` 六阶段全部退出 0。Python 9 项通过，50 个规格零错误，格式、严格 Clippy、rustdoc 通过。Rust 261 项通过，0 失败，21 项默认跳过，目录专项已单独启用，日志 `.artifacts/check.log`。另行执行 `cargo fmt --all --check`、`python3.14 scripts/check_specs.py` 和 `git diff --check` 通过。

查询准入的 PostgreSQL 共享锁使用独立连接，提交或退出后随连接释放。退役持有对应工作区排他锁，随后取 039 写锁，检查阻塞项并在同一事务写退役和审计。未验证连接池、多机故障、生产迁移、负载或跨数据库版本矩阵。未执行 042 远端 CI 或 M7 全业务验收。
