# M9 统一元数据目录

**整体设计 v0.1 · 2026-12-17 · 052、053 已完成本机验证**

基线 `98378bb`（047b）。[路线图](../2026-12-13-semantic-compile-roadmap.md) · [当前能力](../../PROJECT.md) · [核对记录](evidence.md)

企业接入第二张业务表时，数据工程师应能通过 CLI 注册它，指标作者能在同一目录找到表和已有指标、查看字段、创建模型。发布者核验 Doris 绑定后，消费者就能查询新模型。对受支持的表和计算，这条路径无需修改 Rust 枚举、重新编译或为每张表重发服务镜像。

已落实 [052 领域规则](../../../specs/052-catalog-domain/spec.md)、[053 格式 5 注册](../../../specs/053-catalog-registry/spec.md)、[054 Doris 元数据采集](../../../specs/054-doris-metadata-discovery/spec.md)、[055 统一发现](../../../specs/055-unified-discovery/spec.md) 和 [056 会话命名空间与名称解析](../../../specs/056-catalog-name-resolution/spec.md)。模型作者可按表 UUID 和版本固定编译合同。新表的执行绑定、模式演化和外部目录适配仍为草案。独立安装只依赖已有 PostgreSQL 和 Doris。

## 1. 请评审的选择

| 决策记录 | 建议 | 对使用者的影响 |
|---|---|---|
| [ADR-001 对象身份与名称](../../decisions/001-catalog-identity.md) | 工作区内使用 `catalog.schema.object`，表和指标模型共用名称空间 | 原单段名称保留，同一 Schema 内两类资产不能重名 |
| [ADR-002 版本与迁移](../../decisions/002-catalog-storage.md) | PostgreSQL 共用资产、版本、字段和依赖索引，保留类型专属原文和历史发布 | 受管库停写迁移，已发布模型不会自动切换来源 |
| [ADR-003 发现与授权](../../decisions/003-catalog-access.md) | 发现、查看、引用、授权绑定、发布、执行分别判断 | 老账号升级后看不到新增物理表，原 `\d` 行为不变 |
| [ADR-004 Doris 执行准入](../../decisions/004-doris-binding.md) | 单工作区可注册多个来源，一次受管执行仍只用一个来源 | 新表先验证再获得执行许可，不能任意直查底表 |
| [ADR-005 外部目录](../../decisions/005-catalog-providers.md) | 外部目录只读同步，本地保存版本，先按本地授权部署 | 不引入外部在线查询依赖，不承诺外部撤权实时生效 |

建议先评审前三项。涉及企业外部权限实时生效的部署应先评审 ADR-005 的适用范围。057 涉及执行许可变化，实施前需用独立规格明确允许的计划、数据前提和负例。暂不扩展 M5、跨来源执行、物理明细查询、`SELECT *`、外部写回或 Web 管理端。M8 的 048—051 保留原编号并暂停。

## 2. 从库存表到可用指标

现有样例中，`stock` 是部署配置中的来源 ID，`inventory_snapshots` 是模型定义可引用的表名，`internal.readonly_lab.stock_detail` 是 Doris 物理位置。三者不能按字符串相等来关联。下表展示拟议流程，工作区 `shop` 来自身份，`production.inventory` 是新建的业务命名空间。

| 操作者 | 动作 | 可观察结果 |
|---|---|---|
| 管理员 | 在服务端登记只读连接 `doris_prod` 和允许采集的库表范围 | 客户端只使用连接别名，不接触密码 |
| 数据工程师 | 采集 `stock_detail`，以 `production.inventory.inventory_snapshots` 注册 | 返回表 ID、版本 `t1`、字段和可用性。重试同一请求不会重复创建 |
| 指标作者 | 列举该 Schema，查看字段，引用 `t1` 定义 `inventory_metrics` | 保存 `r1`，记录 `stock → quantity` 和过滤条件对 `approved` 的依赖 |
| 绑定管理员 | 验证表模型、列、粒度、连接路径和允许计划，批准绑定 `b7` | 绑定与 `t1` 对应。缺少证明时，模型可保存，发布失败 |
| 发布者 | 以期望发布号 0 提交 `r1 + b7` | 返回 `p1`，固定 `r1/t1/b7`。并发发布只有一方成功 |
| 消费者 | 查询 `p1` 上按仓库分组的 `MEASURE(stock)` | 获得模型公开结果和查询编号。不能通过目录看到未获授权的 `approved` |
| 数据工程师 | 再采集到 `quantity` 类型变化 | 显示新旧差异、受影响的 `stock` 和发布。`p1` 仍指向 `t1`，实表已不符时拒绝执行 |

**验收时换一张代码中没有的表。** 例如使用同库 `stock_detail_east`，绑定号也从 7 开始，放入可区分的样本。在同一进程交替查询两张表上的不同模型，检查结果、来源、权限、取消和审计。只通过库存内置样例无法证明新表已能独立接入。

## 3. 组件与边界

```mermaid
flowchart LR
    cli[metric-cli] --> sdk[metric-client]
    sdk -->|HTTP JSON| api[metric-api]
    api --> cat[metric-catalog]
    cat --> pg[(PostgreSQL)]
    cat -->|校验模型和依赖| compiler[metric-compiler]
    api -->|注册和同步作业| importer[元数据采集]
    importer -->|规范化后提交| cat
    importer -->|只读结构| db[(Doris)]
    importer -->|可选 REST| ext[Gravitino 或 Unity Catalog]
    api -->|按准入记录选择绑定| reader[metric-doris]
    reader -->|编译与生成 SQL| compiler
    reader -->|预检与查询| db
```

`metric-server` 组装服务端组件、受信连接、适配器和并发预算。CLI 继续只调用进程内 SDK。HTTP 入口负责身份、请求大小、超时和任务调度。`metric-catalog` 裁决名称、版本、访问、发布、血缘和审计。适配器只交付观测到的元数据，不直接修改目录表。编译器接收明确的表结构和解析后的对象引用，离线编译不访问目录、外部服务或业务数据。

| 基线代码 | 当前约束 | 演进位置 |
|---|---|---|
| [来源配置](../../../crates/metric-catalog/src/lib.rs)、[保存合同](../../../crates/metric-catalog/src/store.rs) | 启动加载来源，保存模型时才固定 `source_versions` | 053 映射已有来源，054 独立注册 |
| [快照](../../../crates/metric-catalog/src/snapshot.rs)、[依赖图](../../../crates/metric-catalog/src/store/graph.rs) | 版本快照包含有序表合同，声明上游另行复验 | 保存时生成字段索引和固定依赖，保留声明与推导的区别 |
| [发现](../../../crates/metric-catalog/src/store/managed/discovery.rs) | 按可执行发布查找，并恢复快照 | 055 增加授权后的轻量目录列表，保留旧入口 |
| [消费 SQL](../../../crates/metric-compiler/src/query.rs)、[准入](../../../crates/metric-catalog/src/store/managed/query.rs) | 单段 `FROM`，准入固定当前发布 | 056 解析结构化名称，在同一事务复核对象和发布 |
| [部署](../../../crates/metric-catalog/src/store/managed.rs)、[调度](../../../crates/metric-api/src/catalog/managed.rs) | 单一来源版本，reader 仅按绑定号索引 | 057 使用包含来源身份和版本的复合键 |
| [内置模型](../../../crates/metric-doris/src/models.rs)、[策略](../../../crates/metric-doris/src/policy.rs) | 内置清单提供表和许可，物理位置限定在 `internal.readonly_lab` | 057 引入受信表合同和分段物理定位，保留旧许可回归 |

先在 `metric-catalog` 内划分对象、解析、读写和适配接口。第二个独立实现需要共享类型时再评估抽取 `metric-catalog-core`。同步 I/O、阻塞式 Doris 元数据采集、CPU 编译和在线执行各有并发与时间预算。外部调用期间不持有目录写锁或数据库事务。

## 4. 存储与查询路径

共享表保存可检索的元数据，版本正文按对象类型分开。下面展示目标关系，所有主外键都在工作区内约束。迁移和权威数据位置见 [ADR-002](../../decisions/002-catalog-storage.md)。

```mermaid
erDiagram
    CATALOGS ||--o{ SCHEMAS : contains
    SCHEMAS ||--o{ OBJECTS : contains
    OBJECTS ||--o{ OBJECT_VERSIONS : versions
    OBJECT_VERSIONS ||--o{ OBJECT_FIELDS : describes
    OBJECT_VERSIONS ||--o| SOURCE_VERSIONS : table
    OBJECT_VERSIONS ||--o| REVISIONS : model
    OBJECT_VERSIONS ||--o{ DEPENDENCIES : downstream
    OBJECT_VERSIONS ||--o{ DEPENDENCIES : upstream
    SOURCE_VERSIONS ||--o{ BINDINGS : validates
    REVISIONS ||--o{ PUBLICATIONS : releases
    BINDINGS ||--o{ PUBLICATIONS : pins
    OBJECTS ||--o{ EXTERNAL_REFS : maps
```

### 注册与刷新

1. 校验操作者、目标 Schema、连接别名和物理定位。服务端检查标识符、访问范围与采集配额。只读元数据，禁止执行输入中的 SQL。
2. 采集列序、原生类型、精度、小数位、可空性、表模型和键，保留来源标识和观测时间。生成规范化结构摘要。未知类型显示原始类型并标记不可用于建模，禁止猜测映射。
3. 在短事务中复核预期版本、身份和权限。相同合同只追加观测记录。不同合同追加候选版本、字段、依赖影响和审计。只有明确选择后新模型才能引用候选。重复幂等键携带不同请求返回冲突。
4. 删列、改类型、粒度变化和来源身份变化均阻止自动切换。新增列也要复核完整执行合同。仅模型定义和来源版本的变更检查可用时，报告明确标注未覆盖的临时 SQL。

### 模型保存、发布与执行

1. 作者选择来源版本。目录校验引用权限，将逻辑名、顺序、表合同和不可变版本交给编译器。解析来源 SQL 时保留别名和作用域，不用字符串替换表名。
2. 保存整个模型和登记查询。字段依赖从绑定结果生成，包含过滤、分组、排序和派生度量。版本、依赖、幂等结果与审计原子提交。模型保存以最新保存版本为基线，发布比较当前发布。
3. 发布时在事务外完成计划和物理元数据预检。在工作区写锁内重新检查目标版本、当前发布、绑定指纹、依赖与撤销，再追加发布。预检期间发生变化则拒绝陈旧提交。
4. 查询准入在一致快照中固定对象、发布、模型版本、表版本、绑定和许可版本。执行前复核撤销和部署状态。读取该绑定的 Doris 实表合同，校验结果，沿用原有取消、终态和审计流程。禁止解析到最新外部快照后静默重试。
5. 回滚生成新发布号。旧绑定缺失、已失效或实表已不兼容时回滚失败。固定的定义版本无法冻结 Doris 数据行。

## 5. 用户入口与兼容性

格式 5 的原有对象位于 `local.default`。[管理员安装别名视图](../../operations.md#配置业务命名空间)后，可把其他命名空间中的业务名映射到已注册的对象 UUID。别名沿用原对象的权限与发布。两个部门若要分别发布同名模型，需为它们分配不同的存储名和 UUID。以下为配置后的示意，实际语法见[集成手册](../../integration.md#切换目录和-schema)。

```text
metric> SHOW OBJECTS IN production.inventory;
inventory_snapshots    TABLE          t1    registered
inventory_metrics      METRIC_VIEW    r1    published p1
metric> DESCRIBE production.inventory.inventory_metrics;
region       DIMENSION
warehouse    DIMENSION
snapshot_day DIMENSION
stock        MEASURE
balance      MEASURE
mean_balance MEASURE
locations    MEASURE
```

| 入口 | HTTP 或 SDK | 关键合同 |
|---|---|---|
| `metric catalog register` | `POST /v1/catalog/tables` | 逻辑名、受信连接别名、分段物理名、预期版本和 `Idempotency-Key`。成功返回 ID、版本和校验结果 |
| `SHOW CATALOGS`、`SHOW SCHEMAS` | `GET /v1/catalog/catalogs`、`GET /v1/catalog/schemas` | 仅列有权浏览的范围 |
| `SHOW OBJECTS`、`SHOW TABLES`、`SHOW METRIC VIEWS` | `GET /v1/catalog/objects` | 同一分页接口按 Catalog、Schema、类型筛选。返回类型、名称、可见版本、状态和下一页游标 |
| `DESCRIBE` | `GET /v1/catalog/objects/{target}` | 支持 UUID、短名和全名。可选固定版本，省略时遵循读者可见版本 |
| `metric catalog dependents` | `GET /v1/catalog/objects/{target}/dependents` | 以表为目标，返回经授权的直接依赖、两版差异及影响范围，不泄露隐藏对象。控制台 `SHOW DEPENDENTS` 未提供，见 [058](../../../specs/058-schema-evolution/spec.md) |
| `USE CATALOG`、`USE SCHEMA` | SDK 保存已验证的会话默认值 | 后续请求显式提交上下文，服务端逐次校验。脚本可以直接使用全名 |
| 临时 SQL | `POST /v2/assets/sql/{id}` | `namespace` 和 `sql` 一起提交，按完整名称解析已发布模型 |

精确描述和查询准入直接解析对象，无需枚举权。`/v1/assets/sql`、`\d` 和 `\run` 继续使用原模型短名。新版 CLI 的交互与批处理均通过 v2 提交临时 SQL。旧端点保持对未知字段的拒绝。

错误分类沿用现有 HTTP 约定。无效标识符、错误游标返回 400，无权使用某类操作返回 403，不可见对象与不存在对象统一 404，名称或预期版本冲突返回 409，不支持的合同和执行许可返回 422。外部故障、容量不足或超时分别映射到 502、503、504。客户端只收到可操作的错误类别和追踪标识。

## 6. 切片顺序与验收

每项进入实施前依照 [SDD](../../engineering/sdd.md) 建立独立规格、失败测试、映射和证据。以下为可观察的评审目标，没有对应的通过声明。

| 拟议切片 | 前置 | 交付与关键验收 |
|---|---|---|
| [052 `catalog-domain`](../../../specs/052-catalog-domain/evidence.md) | ADR-001 | 强类型对象、版本和名称解析规则。跨工作区同名隔离，同 Schema 跨类型重名拒绝，旧短名稳定 |
| [053 `catalog-registry`](../../../specs/053-catalog-registry/evidence.md) | 052 | 内置注册事务和格式 4 迁移。重复执行、迁移中断、权限映射、快照摘要及已撤销发布回归 |
| 054 `doris-metadata-discovery` | 053 | 只读采集注册。未绑定也能描述，未知类型、越界路径、同名重建和并发注册有明确结果 |
| 055 `unified-discovery` | 054 | API、SDK、交互和批处理返回同一授权集合。跨页不泄露，旧 `\d` 不扩权 |
| 056 `catalog-name-resolution` | 055 | 会话默认值和管理员配置的业务别名。两个 Schema 同名模型互不干扰，按 `reference` 权限固定表 UUID 和版本后可离线重编译 |
| 057 `dynamic-source-binding` | 056、独立许可评审 | 不改代码接入第二张表，两个来源共享绑定号也不串表。缺证、过期、未授权、跨表计划均不执行业务查询 |
| [058 `schema-evolution`](../../../specs/058-schema-evolution/evidence.md) | 057 | 变更影响、历史回放、并发刷新与回滚。删列能追溯受影响发布，旧模型不静默切换 |
| [059 `catalog-provider`](../../../specs/059-catalog-provider/evidence.md) | 058 | 提取适配接口，用测试服务模拟重复页、部分失败、权限变化和断点恢复 |
| [060 `gravitino-integration`](../../../specs/060-gravitino-integration/evidence.md) | 059，按需 | 只读接入，核对 Metalake 映射、类型和 Doris 实例兼容性 |
| [061 `unity-catalog-integration`](../../../specs/061-unity-catalog-integration/evidence.md) | 059，按需 | 只读接入，验证表类型、分页、授权和无法导入的模型 |
| [062 `semantic-interoperability`](../../../specs/062-semantic-interoperability/evidence.md) | 有真实交换样本，按需 | 对比外部指标、Ossie 与本地 YAML 的语义差异，产出支持矩阵和拒绝样本 |
| [063 `catalog-acceptance`](../../../specs/063-catalog-acceptance/evidence.md) | 058 及选用的适配器 | 独立部署升级恢复、目录规模、故障隔离、审计和端到端验收。未选的外部集成不阻塞内置路径 |

### 验收数据与运维信号

- **正确性**。使用[三行库存样例](../../operations.md)和独立第二张表。按仓库求和应得到 `10 → 10`、`20 → 5`。原库存模型另验期末口径，各仓末日为 `7` 和 `5`，区域合计 `12`。新表首轮只验证获批的基础聚合。另加未批准行验证过滤，第二张表使用不同数值。核对 CLI、HTTP、手算和真实发射的 Doris SQL。
- **隔离与恢复**。模拟采集进程中止、外部目录不可达、撤权、发布竞争、查询中撤销以及旧绑定缺失。检查成功、拒绝、取消、待复核任务和审计关联。迁移演练须在备份副本上执行。
- **规模**。建议初始数据集为 1 万张表、每表 50 列、1 千个模型，另设少量可见资产的账号。记录列表首末页、详情、反向依赖、准入的冷暖缓存 p50/p95/p99、数据库往返和内存峰值。列表不得逐项重编译或逐项访问外部系统。性能阈值待业务容量和部署资源确认。
- **运行观测**。记录每个适配器最近完整同步时间、积压、错误类别、结构漂移数、拒绝原因及绑定预检耗时。避免指标标签携带对象全名、用户 SQL、令牌和查询编号。目录验收不能替代 M8 生产长稳与灾备验收。
