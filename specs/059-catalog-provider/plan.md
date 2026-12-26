# 实施计划

设计基线 `fefc539`，实现基线 `70b2be1`。以下七步已按 D1—D6 的推荐项完成。D1—D6 由 owner 于 2026-12-22 按推荐批准；`spec.md` 的 E1—E24 中 E1、E2、E3、E5、E8 由 owner 于 2026-12-22 批准，其余 19 项由协调者代批，规格状态为 `implemented`。058 只作合同输入，不合并 054 采集或修改既有发布与执行路径。

与原计划的出入：

- 第 1 步的“先失败后实现”没有做到，引擎先于验收写成，见 `tasks.md` 与 `evidence.md`。
- 第 4 步的引擎拆成 `src/sync.rs`（入口与类型）、`src/sync/executor.rs`（执行者）、`src/sync/transition.rs`（迁移纯函数），存储拆成 `src/store/external.rs` 与 `src/store/external/work.rs`。
- 集成测试按验收拆到 `tests/provider_sync/{paging,failure,permission,resume,commit}.rs`，夹具留在 `tests/provider_sync.rs`。
- 第 7 步另加 `crates/metric-catalog/external-cleanup.sql`，清理演练并入 H5906。
- “宕机”用过期租约加另一个 `Directory` 接管来模拟，没有结束运行时。

1. 基线与失败测试。先运行 `cargo test --workspace --all-features --locked`，准备第 6 步夹具。在 `src/tests.rs` 挂接 `src/tests/provider.rs`，另建 `tests/provider_sync.rs`。按六个映射逐项先写表驱动失败断言，排除夹具故障再实现。真实测试就位才移除相应 `pending`。
2. `metric-catalog` 适配接口。新增 `src/provider.rs`：实例与上下文校验、页与游标、能力、错误分类与对象模型。方法返回装箱 future 以保持 trait 对象安全，不新增依赖。
3. 附加表与启动校验。新增幂等 `external.sql` 与 `Directory::check_external`，独立检查格式 5、附加版本 1、结构和权限。部分安装 `Unavailable`，未注册实例不探测。旧格式检查和 053 工具不变。
4. 同步引擎放 `src/sync.rs`，存储放 `src/store/external.rs`。分离作业控制、适配器调用、可见性纯函数和带纪元条件的存储事务。复用现有 `tokio`、`sha2`、`serde_json` 和 `tokio-postgres`。作业可复用连接，心跳单独调度，远端等待期间无事务和锁。
5. 授权与入口。`Grants.sync` 默认 `false`。`Directory` 注册受信实例，`Session` 按别名启动，按作业号等待/取消，查状态与分页审计。空 `sources` 也能工作，不启动受管面。060/061 再处理异步 HTTP 调度与产品协议。
6. `crates/test-support` 不是 crate。`provider.rs` 用 `#[path]` 在两处测试引入，限目录公开合同、`tokio` 与标准库，单测通过别名复用本 crate。脚本记录请求及计数，使用 `oneshot` 异步屏障，单线程运行时可挂起而不阻塞第二连接。新集成测试只调用公开 API，以独立数据库连接观察、持锁与注入事务故障。用独立运行时结束模拟宕机，保留数据库，在另一运行时重启并按键接管。
7. `docs/operations.md` 补安装、授权、停用回退、审计和清理演练。运行 `python3 scripts/check.py`，将真实结果及未验证项写入证据。

## 临时库与部署演练

1. 沿用 `crates/metric-cli/tests/catalog.rs` 的非 root `initdb`、`pg_ctl`、`psql` 夹具，临时目录、回环随机端口、失败即停，结束停库并清理。库所有者升级，受限服务角色执行测试。`Directory::new` 使用回环，升级配置每个身份提供 `access`，另验空来源。
2. 空库按 `schema.sql` → `managed.sql` → `governance.sql` → `upgrade-042.sql` 到格式 4。由所有者用 `catalog_upgrade --check`、`catalog_upgrade --apply` 升到 5，夹具可调用同一公开 `upgrade_registry` 路径。格式 5 再执行应 `AlreadyApplied`，不能用升级工具初始化空库。
3. 所有者在格式 5 执行 `psql` 的 `\i sql/external.sql`（服务包内路径；源码为 `crates/metric-catalog/external.sql`），复跑验证幂等。服务角色需 `USAGE ON SCHEMA metric` 及现有格式探测表读取权。安装后单独 `GRANT SELECT` 给 `metric.sync_format`，`GRANT SELECT, INSERT` 给 `metric.sync_events`、`metric.sync_blocks`，`GRANT SELECT, INSERT, UPDATE` 给 `metric.provider_instances`、`metric.sync_runs`、`metric.sync_work`、`metric.external_observations`、`metric.external_refs`。不依赖安装前的全表授权。验证缺权拒绝与无 `DELETE`。
4. 升级二进制后按身份启用 `managed.sync`。回退先停新作业、排空或取消，停用注册，撤新增授权并从配置删除 `managed.sync`（旧 `Grants` 拒绝未知字段，写 `false` 也不行），保留格式 5 和附加表，验证旧路径可打开。所有者用 7/90 天边界数据演练分批清理，检查指针、幂等、在途作业和历史不受影响。

## 模块与数据流

- 启动以同一实例行锁串行登记、幂等检查与接管。每次执行者写入核对当前作业、序号、代次、租约纪元、数据库时间与运行态。
- 调用前记录在途位置，撤权立即独立遮挡。分页后短事务写私有暂存、分行工作与小检查点。增量失效有界重开，只有成功全量探测推进缺席，连续两次才确认删除。
- 准备完整候选索引，封存后短事务切换指针、水位与终态。失败不解除隔离，验证通过的全量才覆盖阻断。单测直接验证状态、阻断位和指针的可见性组合。
- 不涉及 `metric-api`、`metric-client`、`metric-cli`、`metric-server`、`metric-doris`。

## 写入归属

| 文件 | 任务 | 说明 |
|---|---|---|
| `crates/metric-catalog/src/provider.rs` | 2 | 新增 |
| `crates/metric-catalog/src/tests.rs`、`src/tests/provider.rs` | 1 | 挂接单测与脚本服务 |
| `crates/metric-catalog/external.sql` | 3 | 新增 |
| `crates/metric-catalog/src/store/external.rs` | 4 | 新增 |
| `crates/metric-catalog/src/sync.rs` | 4 | 新增 |
| `crates/metric-catalog/src/lib.rs`、`src/store.rs` | 3、5 | 模块声明、注册、授权与独立检查 |
| `crates/test-support/provider.rs` | 6 | 新增 |
| `crates/metric-catalog/tests/provider_sync.rs` | 1、6 | 新增 |
| `docs/operations.md` | 7 | 安装、授权、回退、清理 |

并行时按上表分文件，`lib.rs` 与 `store.rs` 由集成者统一合并。不修改 `metric-cli` 的现有夹具与测试。

## 风险

- 接口过早定形：两个目标产品的稳定 ID、版本标识、分页与增量能力都要实测（ADR-005）。能力协商与“未声明即不支持”吸收差异；`changes_since` 可能最终没有产品支持，保留方法但不使用。
- 可见性没有读取入口，容易在 060/061 被绕过：判定必须是模块内纯函数并被测试直接覆盖，060/061 的入口只能调用它。
- 失败分类决定旧索引能否展示：分类错误会导致“不能证明权限有效仍展示”或“网络抖动即全部不可见”。分类表与测试场景一一对应。
- 按 `spec.md` 的 50000 对象方案实测两轮，记录连接数、页大小、最慢语句、事务及锁等待。5 秒语句和事务、2 秒锁预算不能靠放宽配置通过。存储层先识别超时再走通用错误转换。
- 以数据库时钟和双执行者交错验证 90 秒租约、20 秒心跳、同键增纪元和异键替代。故障注入区分取消、宕机、隔离后失败和提交响应丢失。
- 4 MiB 页、256 KiB 对象和 16 KiB 检查点分别测边界。候选索引随历史增长，增量仍有本地复制成本，记录占用。不能为回收空间删除已提交历史。
- 附加表与格式 5 的关系：若 owner 选择格式 6（D2），第 3 步与启动校验需重做。

## 验证方式

- 离线单元测试覆盖接口合同。
- 临时 PostgreSQL 覆盖分页、部分失败、权限变化、断点恢复与提交；标记 `#[ignore = "requires temporary PostgreSQL"]`，串行执行。
- 显式运行 `cargo test --locked -p metric-catalog --test provider_sync -- --ignored --test-threads=1`，核实五个测试均实际执行，通用门禁不能替代忽略项。
- 回归：现有 `metric-catalog` 单元测试与 `metric-cli` 目录测试全绿，证明未配置实例的部署行为不变。
- `python3 scripts/check.py` 作为本地门禁；未运行的远端与生产项在证据中标注。
