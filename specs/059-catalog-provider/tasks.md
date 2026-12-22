# 任务

实现基线 `70b2be1`。全部任务已完成，六项验收映射的 `pending` 已移除。规格状态为 `implemented`：D1—D6 由 owner 于 2026-12-22 按推荐批准；实现阶段的 E1—E24 中 E1、E2、E3、E5、E8 由 owner 于 2026-12-22 批准，其余 19 项由协调者代批。下列 `src/`、`tests/` 路径相对 `crates/metric-catalog/`。

流程偏离：计划要求每项先建失败测试再实现，实际是引擎先写成、验收后补，除 H5906 外没有先观察到失败。把关能力以 `evidence.md` 的变异核对为准。

| 任务 | 写入归属 | 验证 | 状态 |
|---|---|---|---|
| 基线：工作区测试与门禁现状记录 | 无 | `cargo test --workspace --all-features --locked` | [x] |
| 脚本服务、异步屏障与调用记录 | `crates/test-support/provider.rs` | H5901—H5906 通过 `#[path]` 引入，核对单线程暂停与恢复 | [x] |
| H5901 参数、能力、错误表、摘要、可见性真值表 | `src/tests.rs`、`src/tests/provider.rs`、`src/provider.rs`、`src/sync.rs` | `cargo test --locked -p metric-catalog --lib provider_contract` | [x] |
| 非 root 夹具、附加表及独立检查 | `tests/provider_sync.rs`、`crates/metric-catalog/external.sql`、`src/store/external.rs` | 按计划从空库到格式 4、所有者升级 5、附加安装、分角色授权，H5906 验幂等、缺项和无权 | [x] |
| 服务端注册与启动、等待、取消、状态、审计 | `src/lib.rs`、`src/store.rs`、`src/store/external.rs` | H5906 验空来源、默认关闭、`Forbidden`、跨工作区 `NotFound` 与状态指标 | [x] |
| H5902 页和对象预算、身份去重、冲突暂存 | `src/sync.rs`、`src/store/external.rs`、`tests/provider_sync.rs` | `cargo test --locked -p metric-catalog --test provider_sync sync_paging -- --ignored --test-threads=1` | [x] |
| H5903 有限重试、取消、过期、无半批 | 同上 | `cargo test --locked -p metric-catalog --test provider_sync sync_partial_failure -- --ignored --test-threads=1` | [x] |
| H5904 全量探测、两轮确认、增量删除、迁移表、撤权后失败与恢复 | 同上 | `cargo test --locked -p metric-catalog --test provider_sync sync_permission_change -- --ignored --test-threads=1` | [x] |
| H5905 同行锁、序号与纪元、宕机接管、小检查点、回退与迟到写入拒绝 | 同上 | `cargo test --locked -p metric-catalog --test provider_sync sync_resume -- --ignored --test-threads=1` | [x] |
| H5906 原子切换、两轮 50000 对象、超时分类、脱敏审计和清理 | 同上 | `cargo test --locked -p metric-catalog --test provider_sync sync_commit -- --ignored --test-threads=1` | [x] |
| 安装、授权、旧版回退与保留期文档 | `docs/operations.md`、`crates/metric-catalog/external-cleanup.sql` | 依计划演练删 `managed.sync` 后回退及 7/90 天边界清理，复查旧路径 | [x] |
| 既有回归及规模数据 | `specs/059-catalog-provider/evidence.md` | `cargo test --locked -p metric-catalog --lib` 和 `cargo test --locked -p metric-cli --test catalog`，另记忽略项实跑数、耗时和锁等待 | [x] |
| 门禁与证据 | `specs/059-catalog-provider/evidence.md` | `python3 scripts/check.py` | [x] |
| 非目标确认 | 无 | 不写本地对象、发布、绑定；不接真实外部目录；不改 054、057、058 合同 | [x] |
