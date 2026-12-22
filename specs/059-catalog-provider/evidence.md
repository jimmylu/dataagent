# 验证记录

验证按 H5901 至 H5906 分开记录。规格保持 `draft`，D1—D6 与 E1—E24 待 owner 评审。

## 环境

- 工作区 `/Users/jimmylu/Documents/oppotunities/metric_view`，分支 `main`，实现基线 `70b2be1`（058）。
- macOS（Darwin 24.6.0），Intel Core i9-9880H，32 GiB 内存。`rustc 1.98.1`。PostgreSQL 14.17（Homebrew），每个集成验收用 `initdb` 起独立的临时实例，回环随机端口，目录格式 5，结束后停库并删除目录。
- 库所有者 `postgres` 负责升级、安装、授权与清理；被测代码以受限角色 `catalog_test` 连接，该角色对八张附加表没有 `DELETE` 与 `TRUNCATE`。
- 没有使用 Doris 或任何外部目录。本机已有的 `metric-lab-*` 容器未使用、未改动。
- 按 owner 指示以单条提交直接推送到 `origin/main`，未开 PR。远端 CI 在推送后才触发，其结果不在本文件记录范围内。

## 流程偏离

计划要求每项先写失败测试再实现。实际是适配接口、引擎与存储先写成，六项验收随后补上，所以除 H5906 外没有“实现前失败”的记录：

- H5901、H5903、H5905 没有观察到失败。H5902、H5904 首次运行失败，原因都在测试自身（H5904 一处场景没有先把全量时间回拨，引擎按策略走了增量），修正测试后通过，引擎未改。
- H5906 首次运行暴露了一个引擎缺陷并已修复：`wait_sync` 每次读取都要等实例行锁（最多 2 秒），切换事务持锁接近 5 秒预算时，等待者得到 `Unavailable`。现在连续三次不可用才放弃（E22）。
- 写验收期间另改了两处引擎行为：能力协商不计页配额（E18）、写终态时释放租约（E19）。

因此把关能力以下面的变异核对为准。

## 变异核对

逐项临时改动实现，运行对应验收，确认失败后还原。九项全部被拦下。

| 改动 | 验收 | 结果 |
|---|---|---|
| 可见性把 `expired` 实例也算可见 | H5901 | 失败：真值表多出 `(Expired, Active, false, true)` |
| 游标重复时不报 `cursor_loop`，直接结束列举 | H5902 | 失败：`lim_cursor_loop` 作业 `completed`，预期 `failed/cursor_loop` |
| 重试上限多放一次 | H5903 | 失败：`retry_exhausted` 作业 `completed`、重试 2 次，预期 `failed/transient`、1 次 |
| 确认删除不看计数重置 | H5904 | 失败：重置后的对象直接 `deleted/confirmed`，预期 `absent/missing` |
| 发现收缩时不加阻断 | H5904 | 失败：收缩的对象在提交前仍可见 |
| 同一作业允许无限次回退 | H5905 | 失败：第二次游标过期后作业 `completed`，预期 `failed/cursor_expired` |
| 执行者写入前不核对租约纪元与持有者 | H5905 | 第一次**未被拦下**，补“双活”场景后失败：旧执行者在接管者运行期间写入了暂存 |
| 锁等待超时不再归为 `lock_timeout` | H5906 | 失败：作业类别 `storage_unavailable` |
| 清理脚本不跳过运行中的作业 | H5906 | 失败：`sync_work` 清掉 26 行，预期 22 行 |

第七项说明：原有的“迟到写入”场景都在后继作业结束之后才放行旧执行者，此时作业已不是运行态，其他条件足以拒绝，纪元复核没有被单独检验。新增场景 `late_twin` 让接管者停在远端调用上、租约有效时放行旧执行者，核对附加表指纹不变、接管者随后完成且 5 个对象可见。

## H5901 `provider_contract`

- 命令：`cargo test --locked -p metric-catalog --lib provider_contract`，通过 1 项，不需要外部服务。
- 覆盖：实例参数校验（标识、范围、限额、主机、信任根、含凭据的 URL）、能力默认值与未声明增量、错误分类表的逐行处理、空页续读与末页停止、越界拒绝、部分可见无占位、摘要样例与字段换序、实例状态 × 引用状态 × 隔离位 × 指针的可见性真值表。

## H5902 `sync_paging`

- 命令：`cargo test --locked -p metric-catalog --test provider_sync sync_paging -- --ignored --test-threads=1`，通过 1 项，单独运行约 14 秒。
- 覆盖：空页、重叠根、重复页、无 ID 定位；调用数、重复数、每身份一条候选、每个可见引用一个指针；同轮异摘要只置冲突位，提交后 `review` 且无新指针，下一次一致全量恢复；游标循环、过大页与对象、累计页、字节、对象、探测超限各自的错误类别与旧水位；远端暂停时另一连接可以锁同一实例行并写目录。

## H5903 `sync_partial_failure`

- 命令：`cargo test --locked -p metric-catalog --test provider_sync sync_partial_failure -- --ignored --test-threads=1`，通过 1 项，单独运行约 20 秒。
- 覆盖：暂时错误重试成功与耗尽、限流、单次调用超时、作业截止、首次失败，逐项断言终态、类别、重试次数、调用的尝试序列、最短等待、租约释放、同键重放同结果且零调用；失败前已暂存 2 行（含 1 行冲突）而候选引用为 0，失败后指针与状态不变；运行中沿用上次终态；取消后在途范围被阻断，后续失败不解除，成功全量恢复；增量不延长全量有效期，到期后不可见并强制全量。

## H5904 `sync_permission_change`

- 命令：`cargo test --locked -p metric-catalog --test provider_sync sync_permission_change -- --ignored --test-threads=1`，通过 1 项，单独运行约 30 秒。
- 覆盖：迁移表逐格（沿用、推进、缺席、删除、再现、对象拒绝、详情未找到、子树拒绝）的状态、原因、计数、墓碑、阻断与可见性，五轮索引全部保留；缺席探测的六种结果；两次成功全量才删除，失败与增量不打断，再现与实例级隔离重置计数；增量零列举零探测，删除在提交前即遮挡；子树消失、字段收缩、根拒绝、凭据失效、身份替换、范围缩扩与升代、无 ID 重建、ID 能力变化，分别在后页失败或取消后读隔离位。
- 首尾比较本地表（对象、版本、发布、绑定等）的内容摘要相同，并断言服务角色对这些表没有写权限。

## H5905 `sync_resume`

- 命令：`cargo test --locked -p metric-catalog --test provider_sync sync_resume -- --ignored --test-threads=1`，通过 1 项，单独运行约 31 秒。
- 覆盖：活租约下四种启动均 `Conflict`；过期同键接管沿用作业号、纪元加一、截止不变、只读剩余页，结果与不中断的对照一致；在途调用被接管时加阻断并重开扫描；异键替代、同键异哈希、过期的期望代次、升代替代、截止后由系统回收；旧持有者在暂存、阻断、准备、封存、切换、失败终结、心跳七处迟到以及“双活”时均零写入；游标与水位各 4096 字节可用、4097 字节按畸形处理，检查点不超过 16 KiB；未声明增量、运行时不支持、游标过期的回退各一次，再次过期失败，失败后水位清空，状态与审计不含游标。
- “宕机”用所有者把租约拨到过去、再由另一个 `Directory`（相当于另一进程）接管来模拟，没有真的结束进程或运行时。

## H5906 `sync_commit`

- 命令：`cargo test --locked -p metric-catalog --test provider_sync sync_commit -- --ignored --test-threads=1 --nocapture`，通过 1 项，单独运行约 111 秒。临时库加 `log_min_duration_statement=0`、`log_lock_waits=on` 记录全部语句。
- 未安装：`check_external` 与登记返回 `Unavailable`，未登记实例的同步入口返回 `NotFound`，既有的 `upgrade_registry(false)` 结果与安装后相同。
- 安装检查：缺表、缺列、缺标记、标记版本为 2、缺 `UPDATE` 授权、缺索引六种情形下 `check_external` 与登记均 `Unavailable`，恢复后通过；未知标记版本上重跑安装脚本中止；重复安装前后附加表指纹相同。
- 原子切换：触发器让切换事务在写提交事件时出错，作业 `failed/storage_unavailable`；实例的已提交作业、序号与漂移数不变，旧指针仍可见，本轮发现的收缩阻断仍在，候选索引 3 行已封存但未被选中；同键重放返回原结果，零调用、零写入，提交事件仍只有 1 条。去掉触发器后下一次全量完成，第一轮的索引与观测仍在。
- 超时：切换语句被 `pg_sleep(7)` 拖过预算，作业 `failed/db_timeout`，耗时 4—7 秒，指针不变。另一连接持有实例行锁时，切换约 2 秒后放弃，作业 `failed/lock_timeout`；入口同样约 2 秒后返回 `Unavailable`，没有建立作业。状态里三类失败各计 1 次。
- 访问：另一工作区的全部入口 `NotFound`；同工作区其他操作者看不到别人的作业，没有审计权；只有 `audit` 的身份能看状态与事件，不能启动、等待、取消；没有授权的身份全部 `Forbidden`；非法键、别名、分页参数 `Invalid`。
- 审计：每次 2 行翻页拼接与一次取 100 行相同，序号从 1 连续；内容不含对象名、命名空间、注入的错误文本或字段类型；操作者只有 `owner` 与 `system`。
- 回退：停用后入口 `NotFound`，重新登记须给出当前代次，代次加一并在合格全量前 `untrusted`；配置里去掉 `managed` 后入口 `Forbidden`。

规模实测（上述环境，最终一次五项连跑时的输出；此前三次单独运行的结果在同一量级）：

| 项 | 结果 |
|---|---|
| 对象数、页大小 | 50000、1000，每个对象两个字段 |
| 初次全量 | 26.3 秒，51 页 |
| 全部换版本后再全量 | 33.1 秒，51 页 |
| 两轮语句数 | 9025 条 |
| 最慢语句 | 334.5 毫秒（预算 5000） |
| 最长事务 | 653.0 毫秒（预算 5000） |
| 锁等待（`log_lock_waits`，阈值 1 秒） | 0 次 |
| 切换事务语句数 | 20，与 3 个对象的实例相同 |

- 第二轮停在封存前时候选索引已有 50000 行，读者看到的 `(引用号, 观测号, 可见)` 与第一轮逐行相同；停在切换前时同样相同。切换后 50000 个引用号不变、观测号全部变大，第一轮的 50000 行索引与 50000 行观测仍在且载荷版本为 1。
- 测试进程内的脚本服务每次列举都克隆命名空间的全部条目，所以总耗时包含测试服务自身的开销，不能当作引擎吞吐。总数据量没有单独测量；按作业计数，1200 个同形对象的页字节数是 68593，即每个对象约 57 字节，50000 个约 3 MiB，远低于 256 MiB。

清理演练：

- 数据：实例 `clean` 有 1200 个对象、每页 500。`c1` 成功；`c2` 在切换处失败，留下 1200 行候选、1200 行暂存与任务；`c3` 第二页游标过期，重列后成功，留下废弃扫描的 500 行暂存；`c4` 成功。另一实例上有一个停在远端调用前的运行作业。所有者把 `c1`—`c3` 的结束时间拨到 7 天 1 分钟前，`c4` 拨到 6 天 23 小时 59 分钟前，运行作业的开始时间拨到 30 天前；`c1` 的事件拨到 90 天 1 分钟前，`c2` 的拨到 89 天 23 小时前。
- 执行 `external-cleanup.sql`：每批不超过 500 行；合计删除候选索引 1200 行、暂存观测 2900 行（`c2` 的 1200、`c3` 废弃扫描的 500、`c3` 最终扫描中未被选中的 1200）、任务 22 行，清空 3 个作业的检查点，删除 `c1` 的 6 条事件。
- 保留：`c1`、`c3` 的最终快照各 1200 行及 `c1` 的 1200 行观测；`c4` 与运行作业的任务和暂存行数不变；实例行、阻断表、其他实例的检查点摘要不变；清理前后 `external_refs` 的返回逐行相同；同键重放与 `wait_sync` 返回清理前的终态摘要；`c2` 的事件仍在。
- 临时索引 `external_refs_cleanup` 已删除，`check_external` 通过。再执行一次合计全为 0，附加表指纹不变。之后运行作业照常完成，`clean` 实例的下一次同步完成且指针不变。

## 回归与门禁

- 五个忽略项连跑：`cargo test --locked -p metric-catalog --test provider_sync -- --ignored --test-threads=1 --nocapture`，5 项通过、0 失败，共 211.77 秒。这是格式化与 clippy 修正之后、提交之前的最后一次运行。
- `cargo test --locked -p metric-catalog --lib`：18 项通过（含 `provider_contract`）。
- `cargo clippy -p metric-catalog --all-targets --all-features --locked -- -D warnings`：无告警。修正了两处：测试脚本服务的 `Action::Reply` 改为装箱以消除枚举体积差异，一处 `.last()` 改为 `.next_back()`。
- `python3 scripts/check.py` 退出码 0，九个阶段全部 `exit=0`（`.artifacts/check.log`）：`test_harness.py`、`check_specs.py`、`cargo fmt --all --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --all-features --locked`、`cargo doc --workspace --no-deps --locked`、`check_split.py` 6 项、`check_tls.py` 6 项、`check_console.py` 9 项。
- 门禁里 `provider_sync` 的 5 项是忽略项（`0 passed; 5 ignored`），不由门禁执行，以上面的连跑为准。`metric-cli` 目录测试该次运行 9 项通过、23 项忽略，既有回归未变。
- 六条映射的 `pending` 已改为 `false`，规格保持 `draft`。本文件写完后单独重跑 `scripts/check_specs.py`：65 个切片，0 个错误。

## 设计阶段留档

以下三节是设计稿阶段（基线 `fefc539`、另一工作区）的记录，原样保留，不代表实现阶段重跑过。

### 设计依据

- `docs/plans/2026-12-16-m9-unified-catalog/README.md` 第 6 节与第 3、4 节。
- `docs/decisions/001-catalog-identity.md` 至 `005-catalog-providers.md`。五份都是提案状态。
- `docs/engineering/sdd.md`、`docs/PROJECT.md`。
- `specs/054-doris-metadata-discovery/`、`specs/057-dynamic-source-binding/` 的规格与验收映射。
- 058 设计稿的 `spec.md`、`plan.md`、`spec.toml`、`tasks.md`、`evidence.md`。
- `crates/metric-catalog/` 的 `schema.sql`、`registry.sql`、`registry-history.sql`、`namespaces.sql`、`discovery.sql`、`managed.sql`、`governance.sql`，以及 `src/lib.rs`、`src/store.rs`、`src/store/registration.rs`、`src/store/registry.rs`。
- `crates/metric-cli/tests/catalog.rs` 与 `catalog/governance.rs` 的临时 PostgreSQL 夹具。

### 现状复核

- `crates/metric-catalog/src/lib.rs` 的 `Directory::build` 设置 5000/2000 毫秒，`Grants` 拒绝未知字段。`Directory::new` 要求回环，`sources` 可空。全身份 `access` 检查在升级和 `check_managed`，并非 `new` 的通用要求。`src/store/managed.rs` 的 `Deployment::new` 需要来源和非空指纹。
- `src/store.rs` 的 `valid_key`、数据库错误转换与 `check_version`，`src/store/registry.rs` 的 `check_registry`、`upgrade_registry` 确认请求键规则、除 `MV053` 外的通用错误映射、固定表探测和 4→5 边界。`src/store/lifecycle.rs`、注册、发布与治理使用 39、42、41001，059 采用独立实例行锁。
- `docs/operations.md`、`examples/catalog_upgrade.rs` 与 CLI 夹具确认空库顺序及先授权后建表的风险。`src/tests.rs` 已按模块组织，`crates/test-support` 用路径引入。`scripts/check_specs.py` 比较数字 ID 集合并检查非待建测试名，不能验证运行行为。

### 评审处置

同题合并。以下均为规格或计划处置，验收编号指将来验证。偏离建议的选项及影响列在对应行。

| 编号 | 处理及落点 |
|---|---|
| F01、R11 | “错误分类”“全量迁移表”及 H5904 覆盖探测成功、拒绝、缺席与暂时错误耗尽，后者失败且不累计。 |
| F02、R4 | “阶段与检查点”及 H5904 区分全量和增量，增量删除立即隔离，不采纳计一次缺席，确认延至两次成功全量。 |
| F03、F11 | “回退”及 H5905 区分能力未声明、运行时不支持与过期。全量过期选择整轮重列一次，增加调用量以避免混合旧扫描。 |
| F04、R6 | “权限与身份变化”及 H5904 明列重现、复活、墓碑和再次越界，只有验证成功才可恢复。 |
| F05、F07、F28、R2、R3 | “作业”及 H5905 用实例行锁替代咨询锁，序号与每次接管递增的纪元分开，数据库时钟控制续期，所有迟到写入及终结均拒绝。 |
| F06、R7 | “提交”及 H5906 选择分批构建和切换指针，保留超时限制，代价是候选空间与本地复制。50000 对象待实测。 |
| F08、F19、R8 | “接口规则”“权限与身份变化”及 H5902、H5904 固定自身命名空间和身份方案，能力变化须重新登记，不按名称自动迁移，历史分开。 |
| F09、F30 | “实例与上下文”及 H5906 独立服务端注册、按别名调用，空来源不依赖受管部署。 |
| F10、R12、R13 | “作业”“入口、授权与审计”及 H5905 复合唯一、请求哈希、原行接管、锁内显式冲突，区分入口错误与已落库结果。 |
| F12、R1、R18 | “提交”及 H5902、H5903 分离私有候选与已提交状态，冲突不推进观测。后续全量内部一致再比较当前指针。 |
| F13、F18、R16、R24 | “权限与身份变化”及 H5904 持久化计数和重置依据。子树消失不能证明删除，不探测后代，区别配置移出范围。 |
| F14、F20、R23 | “失败与过期”及 H5901、H5903 按序号取终态，运行中重算到期，直接验证纯函数。 |
| F15、F35 | “实例与上下文”及 H5901、H5905 规定别名、主机、根、固定两轮、全配置摘要与服务端升代。 |
| F16、F17 | “预算”及 H5902 独立探测配额、共用字节和截止时间。不能只探测活跃项，否则无法二次确认。 |
| F21 | “入口、授权与审计”及 H5906 加入积压、漂移、拒绝和最近全量时间。绑定预检仍属既有执行路径。 |
| F22、F23、F24、R22 | `spec.toml`、计划第 1、6 步及任务表采用六个数字 ID 和表驱动，单测移到 `src/tests/provider.rs`，全部复用异步脚本，不改检查脚本。 |
| F25、R5 | “作业”及 H5903、H5905 区分显式取消、断开等待和宕机接管。 |
| F26、F27、F32、R19 | “存储”、计划“临时库与部署演练”及 H5906 落实所有者升级、附加授权、部分安装拒绝与旧配置回退。独立标记为新约定。 |
| F29、R17 | “入口、授权与审计”及 H5906 单独分页读审计，按动作聚合，终态暂存与事件分别至少保留 7 天和 90 天，已提交历史继续占空间。 |
| F31、R20 | “入口、授权与审计”与计划第 4、5 步拆分启动和等待，允许复用空闲连接。HTTP 调度与真实传输验证留给 060/061，本轮没有在线入口。 |
| F33、R15 | “即时隔离”及 H5904 以独立阻断覆盖旧描述，含字段收缩。失败不能恢复，避免批量改写当前引用，代价是未确认期间暂不可读。 |
| F34、R14 | “错误分类”及 H5901、H5903、H5904 区分八类适配错误与引擎取消，单对象畸形不拖累全实例。 |
| F36 | D5 影响栏明确沿用旧索引是备选，与提案冲突。 |
| F37、R21 | “设计依据”“规格检查结果”改正 ADR 文件名并记录可复现解释器。 |
| R9 | “摘要样例”及 H5901 明确规范化字节和 SHA-256，区分结构变化与版本变化。 |
| R10 | “恢复”及 H5905 分行队列与 16 KiB 检查点，避免每页重写队列。 |

### 原稿检查留档

| 检查 | 命令 | 结果 |
|---|---|---|
| 规格结构与验收映射 | `python3 scripts/check_specs.py` | 见下方“规格检查结果” |
| 工作区状态 | `git status --short` | 只有 `specs/059-catalog-provider/` 未跟踪 |
| 基线 | `git rev-parse HEAD` | `fefc539778beeae62a7b52d077e6eea7992b6860` |
| 既有半成品 | 在主仓库与两个工作区检索 `059`、`catalog-provider`、`CatalogProvider` | 没有 059 规格目录或适配接口代码 |

### 规格检查结果

原稿曾记录补齐 `evidence.md` 后通过，未注明原解释器。本轮 `python3 --version` 为 3.9.6，缺标准库 `tomllib`，改用 `/usr/local/bin/python3.11 --version`（Python 3.11.15）。

| 本轮命令或核对方式 | 结果 |
|---|---|
| `/usr/local/bin/python3.11 scripts/check_specs.py` | 退出 0，`规格检查: 64个切片，0个错误`。仅结构检查 |
| `/usr/local/bin/python3.11 -c` 用 `tomllib`、正则与集合比较规格、映射、任务及上表编号 | 六项一一对应，状态 `draft`，全部 `pending = true`，两组分别 37 和 24 项，合计 61 项无遗漏或重复 |
| `printf '%s'` 输出规范样例并用 `sha256sum` 计算，另用 Python `json.dumps` 和 `hashlib.sha256` 复算 | 与“摘要样例”一致，仅验证示例字节 |
| `git rev-parse HEAD`、`git status --short --untracked-files=all`、`git diff --name-only HEAD` | 基线未变，仅目标目录原五份未跟踪稿，无已跟踪变更 |
| `git diff --check`、`git diff --cached --check`，逐文件 `git diff --no-index --check -- /dev/null "$file"` | 前两项退出 0，五份未跟踪文件与空文件比较各退出 1（有差异），均无空白错误输出 |

## 未运行与限制

- 没有接入任何真实外部目录。Gravitino 与 Unity Catalog 的稳定 ID、版本标识、分页与增量能力没有核对，留给 060/061。HTTP 传输、TLS、凭据装载同样不在本切片。
- 没有产品入口：不能通过 HTTP、SDK 或 CLI 触发同步，`docs/operations.md` 的安装与清理步骤只经 H5906 的夹具演练过，没有在真实部署上执行。
- 规模只测了一种形态（50000 个两字段的小对象、单命名空间、单实例、本机 PostgreSQL 14），没有测大载荷、深层命名空间、多实例并发或其他 PostgreSQL 版本。
- 进程崩溃用过期租约模拟，没有做真实的进程终止或数据库重启。
- 已知局限见 `spec.md`“实现阶段的选择”末段（同进程重新登记后取消的唤醒延迟）。
- D1—D6、E1—E24 待 owner 评审，ADR-005 仍为提案。
- 远端 CI 未运行。

## 2026-12-22 决策落地

- owner 于 2026-12-22 按推荐批准 D1—D6，并批准 E1、E2、E3、E5、E8；其余 19 项 E 类由协调者代批。`spec.toml` 状态由 `draft` 改为 `implemented`。状态核对的依据是以上各节记录的实际命令与结果，本次没有重跑 H5901—H5906。
- 命令：`python3 scripts/check_specs.py`（Python 3.12.5），结果：`规格检查: 69个切片，0个错误`，退出码 0。
- 未运行：完整门禁 `python3 scripts/check.py` 由验收官统一运行，本次没有运行。
