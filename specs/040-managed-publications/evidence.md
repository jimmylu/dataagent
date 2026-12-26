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

## H4004 受管路径超限返回 413（2026-12-22）

基线 `7d78496`。macOS 15.7.7 x86_64、Rust 1.98.1、本机临时 PostgreSQL 14.17、Docker 29.9.3、镜像 `apache/doris:all-in-one-4.1.3`，实测 `doris-4.1.3-rc02-7126cf65d96`。未增加依赖。

[063 目录验收](../063-catalog-acceptance/evidence.md) 的"发现"第 2 条记录：受管查询路径的读取器行数、字节超限被归为后端失败（502 `BACKEND_FAILED`，CLI 退出 1），独立查询路径同样的超限返回 502 `ROW_LIMIT` / `BYTE_LIMIT`（CLI 退出 1，见 [030](../030-doris-query-api/spec.md)）。owner 决定修复。`classify` 原先把 `DorisError::RowLimit` 和 `DorisError::ByteLimit` 落入 `_ => Error::Backend`；登记路径已把这两类映射为 `Error::TooLarge`，`Error::TooLarge` 映射为 413 `RESOURCE_LIMIT`。

### 失败证据

改动前基线：`cargo test --locked -p metric-api` 通过 12 项。

单元测试（实现前）：

```text
$ cargo test --locked -p metric-api --lib reader_limits_map_to_resource_limit
test catalog::managed::tests::reader_limits_map_to_resource_limit ... FAILED
thread '...' panicked at crates/metric-api/src/catalog/managed.rs:463:13:
assertion `left == right` failed
  left: Backend
 right: TooLarge
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 5 filtered out
```

受管验收测试 `audit_and_status`（`#[ignore]`，需要 PostgreSQL 和 Doris；期望已先改为退出 2、`RESOURCE_LIMIT`）：

- 第一次尝试在 30 分钟限时到点时仍在编译依赖（当时机器负载约 130），后台任务被终止；`cargo` 进程继续完成编译并进入测试，在夹具阶段失败：`Error: "Doris readiness deadline exceeded"`，151.51 s。这是环境问题，不是有效红灯。
- 负载回落后重试，得到有效红灯：

```text
$ cargo test --locked -p metric-cli --test catalog audit_and_status -- --ignored --nocapture
thread 'acceptance::observability::audit_and_status' panicked at crates/metric-cli/tests/catalog.rs:260:5:
assertion `left == right` failed
  left: Some(1)
 right: Some(2)
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 41 filtered out; finished in 749.46s
```

749.46 s 中约 10 分 45 秒是测试内首次构建 `metric-server` 和 `metric`。读取器 `max_rows` 为 1：单行查询成功，多行查询失败并留下失败事件。

### 实现

`crates/metric-api/src/catalog/managed.rs` 的 `classify` 增加一行 `DorisError::RowLimit | DorisError::ByteLimit => Error::TooLarge`。其他错误映射、权限规则、回滚逻辑和独立查询路径的 502 `ROW_LIMIT` / `BYTE_LIMIT`（CLI 退出 1，见 [030](../030-doris-query-api/spec.md)）均未改。

### 修复后结果

| 项目 | 命令（仓库根目录，默认特性） | 结果 |
|---|---|---|
| H4004 单元 | `cargo test --locked -p metric-api --lib reader_limits_map_to_resource_limit` | 通过 1 项 |
| metric-api 全量 | `cargo test --locked -p metric-api` | 通过 13 项，失败 0 项 |
| H4001 | `cargo test --locked -p metric-cli --test catalog managed_mode` | 通过 1 项，32.69 s |
| H4002 | `cargo test --locked -p metric-doris --lib preflight_all_queries` | 通过 1 项，0.05 s |
| H4003 | `cargo test --locked -p metric-cli --test catalog managed_inventory -- --ignored --nocapture` | 通过 1 项，66.86 s |
| 受管验收 | `cargo test --locked -p metric-cli --test catalog audit_and_status -- --ignored --nocapture` | 通过 1 项，121.04 s |

- 规格检查：`python3 scripts/check_specs.py` 报 69 个切片、0 个错误（实现后运行，退出码 0）。
- 格式与静态检查：`cargo fmt --all -- --check`、`git diff --check` 通过；`cargo clippy --locked -p metric-api --all-targets -- -D warnings` 无告警。
- 行为变化：受管路径的读取器行数或字节超限返回 413 `RESOURCE_LIMIT`，CLI 按 4xx 退出 2（原先 502、退出 1）。成功响应体超过 256 KiB 时 `execute` 产生的 `ByteLimit` 同样返回 413。连接、会话和结果校验等后端失败仍返回 502。

### 范围与限制

- 完整门禁 `python3 scripts/check.py` 未运行，由验收官统一执行；远端 CI 未运行。
- 字节超限只有单元测试覆盖，HTTP 级别的受管验收只覆盖行数超限。
- `audit_and_status` 的期望由 502 `BACKEND_FAILED`（退出 1）改为 413 `RESOURCE_LIMIT`（退出 2），断言数量和严格程度不变；`specs/063-catalog-acceptance/` 下的文件未改。
- 机器高负载期间编译缓慢，第一次尝试因此在夹具阶段失败，已如实记录。

### 评审后修订

Codex 评审确认代码正确，要求先改 040 的文字。本节在提交 `60bef6c` 之上追加。

- 040 的 spec.md 与 evidence.md 原写"独立查询路径的 413 `ROW_LIMIT` 不变"，与实现相反：独立查询路径的执行错误在 `crates/metric-api/src/query.rs` 的 `execution_error` 把 `RowLimit` 与 `ByteLimit` 落到 502，错误码是 `ROW_LIMIT` 或 `BYTE_LIMIT`，CLI 退出 1（`crates/metric-cli/tests/query/http.rs` 钉住）。三处改为"独立查询路径的 502 `ROW_LIMIT` / `BYTE_LIMIT`（CLI 退出 1）不变"，并引用 [030](../030-doris-query-api/spec.md)。查询路径未改。
- H4004 的验收文字、040 正文、`docs/integration.md` 和 `docs/operations.md` 补上"成功响应体超过 256 KiB 同样返回 413 `RESOURCE_LIMIT`"。`docs/operations.md` 的处置建议补两步：受管读取器在启动时构建，改限额要重启服务后才能按新绑定版本发布；对响应体 256 KiB 超限，提高 `max_rows` 或 `max_bytes` 无效，只能收紧查询或拆小结果。
- `crates/metric-api/src/catalog/managed.rs` 登记路径的内联 `DorisError::RowLimit | DorisError::ByteLimit => Error::TooLarge` 已删除，只保留 `Schema` 覆盖与 `other => classify(other)`；`classify` 已覆盖这两类，行为等价。
- `tasks.md` 补 H4004 一行。

修订后运行：`python3 scripts/check_specs.py` 报 69 个切片、0 个错误，退出码 0；`cargo test --locked -p metric-api --lib` 通过 6 项、失败 0 项；`cargo fmt --all -- --check` 与 `git diff --check` 通过。其余测试未重跑。

## 发布前验收（2026-12-22，T7）

发布前验收在 `main` `cd89963`（版本 0.2.0）上复核了 H4004 与发布说明相关的条目，没有改本切片的代码或文档。

- 完整门禁 `python3 scripts/check.py` 退出码 0，其中 `catalog::managed::tests::reader_limits_map_to_resource_limit` 通过。
- H6305（`cargo test --locked -p metric-cli --test catalog audit_and_status -- --ignored --nocapture`，退出码 0，34 s）在真实 Doris 上通过；它对受管路径行数超限的期望是 413 `RESOURCE_LIMIT`。
- 发布说明里关于 H4004 的两条与本文件一致：字节超限只有单元测试覆盖、HTTP 级别的受管验收只覆盖行数超限（本文件"未验证与限制"）；独立查询路径的 502 `ROW_LIMIT` / `BYTE_LIMIT`、CLI 退出 1 在 `crates/metric-api/src/query.rs:58-67` 与 `crates/metric-cli/tests/query/http.rs:300-301` 核对相符。
- 没有重跑字节超限的 HTTP 级受管验收，它仍只有单元测试覆盖。
