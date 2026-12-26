# M10 决策评审包：058—063 的 45 项范围类决策

2026-12-21 · 供 owner 评审 · 不改动任何规格、状态或代码

058—063 六个切片状态均为 `draft`，共 69 项决策"按推荐项实现、待 owner 确认"。其中 45 项属范围类，由 owner 拍板；另 24 项（059 的 E1—E24）是实现阶段的选择，由协调者按项目规范代批。本包为 45 项提供评审材料，并在[附录](#附录059-的-e1e24)里指出 E1—E24 中不建议代批的三项。

下一阶段 M10 的主题是"从外部目录到可查询指标"：外部目录同步、互操作评估、导入、绑定、发布、查询串成一条用户可见的路径。导入是 058—063 都没有做的新功能，产品简报草稿见 [2026-12-21-m10-product-brief.md](../2026-12-21-m10-product-brief.md)。

## 文件

| 文件 | 内容 |
|---|---|
| [058-schema-evolution.md](058-schema-evolution.md) | E1—E6 |
| [059-catalog-provider.md](059-catalog-provider.md) | D1—D6，附录 E1—E24 中不建议代批的项 |
| [060-gravitino-integration.md](060-gravitino-integration.md) | G1—G11 |
| [061-unity-catalog-integration.md](061-unity-catalog-integration.md) | U1—U8 |
| [062-semantic-interoperability.md](062-semantic-interoperability.md) | S1—S8 |
| [063-catalog-acceptance.md](063-catalog-acceptance.md) | S1—S6 |
| [../2026-12-21-m10-product-brief.md](../2026-12-21-m10-product-brief.md) | M10 产品简报草稿 |

每项包含：编号、决策、当前推荐、影响、反对意见、不改会怎样、是否影响 M10 导入范围、难以回退、若改推荐会触及的 crate 与测试、依据。

## 分类口径

- **影响 M10 导入范围**：改推荐后，M10 导入要覆盖的对象、格式、来源、判定档位或授权边界是否随之变化。
  - `是`：直接改变导入覆盖的对象、格式、来源或判定档位。
  - `是（间接）`：改变导入链路的绑定、发布、查询、运维条件或授权边界，不改变导入覆盖的对象。
  - `否`：只影响导入之后的生命周期或验收方式。
- **难以回退**：按推荐项继续并在其上建设 M10 之后，再改要付出迁移或回溯成本。
- **待 A2**：结论依赖 A2（Metric View 1.1 是否有可执行参考、Databricks 托管版、Apache Ossie 有无可执行引擎、取得参考的成本与替代路径）。

## 汇总

| 切片 | 项数 | 是（直接） | 是（间接） | 否 | 难以回退 | 待 A2 |
|---|---|---|---|---|---|---|
| 058 | 6 | 0 | 0 | 6 | 0 | 0 |
| 059 | 6 | 0 | 2 | 4 | 2 | 0 |
| 060 | 11 | 3 | 4 | 4 | 0 | 1 |
| 061 | 8 | 4 | 3 | 1 | 1 | 2 |
| 062 | 8 | 7 | 1 | 0 | 2 | 3 |
| 063 | 6 | 0 | 0 | 6 | 0 | 0 |
| 合计 | 45 | 14 | 10 | 21 | 5 | 6 |

标为影响 M10 导入范围的共 24 项（直接 14、间接 10）。058 与 063 没有影响导入范围的项。

## 会改变 M10 导入范围或难以回退的项

按重要性排序，共 24 项。理由见对应文件。

| # | 编号 | 决策 | 当前推荐 | 影响 M10 导入范围 | 难以回退 | 待 A2 |
|---|---|---|---|---|---|---|
| 1 | 061 U6 | 外部 Metric View 的处理 | 只保存定义原文，不进本地模型、不发布 | 是 | 否 | |
| 2 | 062 S3 | 何时给草稿 | 仅 `equivalent` | 是 | 否 | |
| 3 | 062 S2 | 结论由什么支撑 | 只有两侧都执行过且结果相同才 `equivalent` | 是 | 否 | 待 A2 |
| 4 | 062 S1 | "无损"的判据 | 同行同值，类型族与 Decimal 标度相同，精度宽度不计 | 是 | 是 | |
| 5 | 062 S6 | 描述性元数据 | 列为 `dropped`，不单独形成档位 | 是 | 是 | |
| 6 | 062 S5 | 会话时区 | 依赖会话时区的写法一律拒绝 | 是 | 否 | |
| 7 | 062 S7 | Ossie 的评估范围 | 只评估 Gravitino 2.0.0 导出的 `0.2.0.dev0`，单数据集、无关系、`ANSI_SQL` | 是 | 否 | 待 A2 |
| 8 | 059 D2 | 存储方式 | 格式 5 内的可选附加表，不升格式 6 | 是（间接） | 是 | |
| 9 | 059 D3 | 054 是否实现同一接口 | 否，保持两套 | 是（间接） | 是 | |
| 10 | 061 U4 | 同步哪些表类型 | 三类映射，其余跳过且无计数 | 是 | 否 | |
| 11 | 062 S4 | 参考引擎与配置 | Apache Spark 4.3.0，ANSI 开启 | 是 | 否 | 待 A2 |
| 12 | 061 U3 | 身份方案 | 只接受 `stable_id`，即 `table_id` | 是（间接） | 是 | |
| 13 | 061 U1 | 锁定的目标版本 | 开源 0.8.0；托管版只记录差异 | 是 | 否 | 待 A2 |
| 14 | 061 U8 | 托管版端点 | 不放开公网地址策略 | 是 | 否 | 待 A2 |
| 15 | 060 G6 | 网络地址策略 | 默认回环，私网需开关，公网拒绝 | 是 | 否 | 待 A2 |
| 16 | 060 G5 | 接受的目录类型 | 只接受 `relational` 且 `jdbc-doris` | 是 | 否 | |
| 17 | 060 G4 | 接受的 Gravitino 版本 | 只接受 `2.0.x` | 是 | 否 | |
| 18 | 062 S8 | 是否提供入口 | 提供无状态的 HTTP、SDK、CLI 入口，不需要令牌 | 是（间接） | 否 | |
| 19 | 060 G3 | 外部描述的读取授权 | 新增 `managed.external`，默认关 | 是（间接） | 否 | |
| 20 | 061 U5 | 是否请求仅浏览对象 | 是，带 `include_browse=true` | 是（间接） | 否 | |
| 21 | 061 U7 | 定义的大小上限 | 128 KiB，超出只隔离该对象 | 是（间接） | 否 | |
| 22 | 060 G10 | 对象详情返回 501 或 400 | 按对象畸形隔离 | 是（间接） | 否 | |
| 23 | 060 G8 | 凭据形式 | 部署环境给出完整 `Authorization`，只接受 `Basic` 与 `Bearer` | 是（间接） | 否 | |
| 24 | 060 G7 | 明文 HTTP | 只允许回环地址字面量；其余 HTTPS、TLS 1.3 | 是（间接） | 否 | |

## 其余 21 项（按切片分组）

这些项不改变 M10 导入覆盖的对象。

| 切片 | 编号 | 决策 |
|---|---|---|
| 058 | E1 | 入口：独立只读接口，登记响应不带差异 |
| 058 | E2 | 隐藏依赖：不提示是否存在不可见的依赖模型 |
| 058 | E3 | 发布信息：能读定义的身份可见，不另要求 `publish` 或 `rollback` |
| 058 | E4 | 判定：复用 039，不新增 `compatible`，新增列也要复核 |
| 058 | E5 | 物理属性：只标 `physical`，不回显取值 |
| 058 | E6 | 上限：单次 32 个依赖版本，超出 413，不分页 |
| 059 | D1 | 交付边界：只到目录层，启动返回作业，等待与取消分离 |
| 059 | D4 | 缺席对象的删除确认：连续 2 次成功全量才记 `deleted` |
| 059 | D5 | 凭据失效或根范围被拒：全部引用立即隔离 |
| 059 | D6 | 测试服务形态：进程内脚本化，不启动回环 HTTP |
| 060 | G1 | 适配器放在新 crate `metric-providers` |
| 060 | G2 | 入口随 060 交付 |
| 060 | G9 | 端点与 Metalake 变化即升代 |
| 060 | G11 | 配置代次由部署配置给出 |
| 061 | U2 | 实例绑定端点与 `metastore_id` |
| 063 | S1 | 规模数据集：1 万张表、每表 50 列、1 千个模型 |
| 063 | S2 | 性能阈值：不设，只记录 |
| 063 | S3 | 升级工具随服务包交付 |
| 063 | S4 | 外部目录的故障模拟用脚本化 Unity Catalog |
| 063 | S5 | "采集进程中止"：停在对象列表阶段后杀掉服务进程 |
| 063 | S6 | 端到端环境：本地 PostgreSQL 加 Doris 容器 |

## 建议由 owner 逐项决定的前 10 项

| 编号 | 理由 |
|---|---|
| 061 U6 | 决定 M10 是否导入外部 Metric View；其余导入决策都以它为前提。 |
| 062 S3 | 草稿是唯一可导入的产物；"仅 `equivalent`"决定导入的起点。 |
| 062 S2 | 决定 `1.1` 与 Ossie 能否进入导入；目前两类都停在 `unverified`。待 A2。 |
| 062 S1 | 决定导入的接受标准；导入并发布后收紧要回溯已导入模型。 |
| 062 S6 | 描述丢失是否阻断导入必须由 M10 回答；导入时不保存就再也拿不回来。 |
| 062 S5 | 一律拒绝依赖会话时区的写法，会让大量真实定义无法导入。 |
| 062 S7 | 决定哪些 Ossie 文档能进入导入；符合范围的真实样本仍被判 `rejected`。待 A2。 |
| 059 D2 | 格式 5 附加表还是格式 6，是导入映射的存储基础，事后改要迁移。 |
| 059 D3 | 两套采集身份并存，决定导入是否要把两条路径并成一条。 |
| 061 U4 | 决定导入能覆盖哪些对象类型；被跳过的类型不可见且无计数。 |

紧随其后的是 062 S4（参考引擎）与 061 U3（身份方案）。

## 跨切片发现

45 项之外、但影响 owner 判断的事项，共 10 条。

1. **Ossie 定义不在同步索引里，"同步→评估"没有自动衔接。** 060 不同步 Gravitino 2.0 的指标对象，Gravitino 适配器的对象类型只有 `table`（`specs/060-gravitino-integration/spec.md:19,34`）。062 评估器不读 059—061 的同步结果，只接受调用者提交的原文（`specs/062-semantic-interoperability/spec.md:18,122-136`）。对 Ossie，调用者要从 Gravitino 另行导出文档；对 Metric View，要从 `metric catalog external` 取出 `definition` 再提交。
2. **外部字段类型到本地列合同没有映射规则。** 059 不做本地类型映射（`specs/059-catalog-provider/spec.md:137`）。Gravitino 经 `jdbc-doris` 报告的类型不可靠，实测 8 列与 Doris `DESC` 不一致（`specs/060-gravitino-integration/evidence.md:47-82`），060 不提供外部描述与本地登记表的在线对照（`specs/060-gravitino-integration/spec.md:226`）。Unity Catalog 的 `type_text` 是建表给什么读回什么（`specs/061-unity-catalog-integration/evidence.md:62`）。本地登记表的列合同来自 054 的 Doris 采集，只有可精确映射的类型进入编译合同（`docs/decisions/001-catalog-identity.md:14`）。
3. **登记来源的 `bigint_v1` 许可会挡住一部分已判等价的定义。** 该许可要求全列 BIGINT，路径固定为 `internal.readonly_lab/<表>`，拒绝模型 `filter`、查询 `WHERE` 与 `ORDER BY`（`specs/057-dynamic-source-binding/spec.md:11,28`；`crates/metric-doris/src/registered.rs:72-121,144-170`）。062 的等价样本 `unity/v01_equivalent.yaml` 的来源含 `decimal(12,2)`、`date`、`timestamp` 列，带 `filter` 与来源 `WHERE`（`crates/metric-interop/tests/fixtures/samples.json` 的 `orders` 目录）。063 的验收已遇到同一限制，并建议 owner 评审是否扩展许可（`specs/063-catalog-acceptance/evidence.md:35,92`）。
4. **服务包不含四个可选 SQL。** 服务包只带 `schema`、`upgrade-039`、`managed`、`governance`、`upgrade-042` 五个 SQL（`scripts/package_service.py:26-29`）；`namespaces.sql`、`discovery.sql`、`external.sql`、`external-cleanup.sql` 要用源码安装（`specs/063-catalog-acceptance/spec.md:23`；`docs/operations.md:241-260`）。独立部署要用外部目录同步以及 M10 导入，仍需源码。
5. **增量路径没有产品支持。** Gravitino 2.0.0 与 Unity Catalog 0.8.0 都没有变更读取接口（`specs/060-gravitino-integration/spec.md:22`；`specs/061-unity-catalog-integration/spec.md:22`），059 的 `changes_since` 保留但不会被真实适配器触发（`specs/059-catalog-provider/spec.md:132`）。每次同步都是全量，成本随目录规模线性增长；059 的 E15、E16、E21 目前是死路径。
6. **ADR-001—005 仍是提案。** `docs/README.md:47` 记五份 ADR 状态为提案；059 写明"ADR-005 评审若有改动，059 需同步修订"（`specs/059-catalog-provider/spec.md:40`）。ADR-005 的"不同来源的同名资产只有经过管理员明确映射才能关联"（`docs/decisions/005-catalog-providers.md:11`）正是 M10 导入要实现的事，规则尚未定稿。
7. **Gravitino 2.0.0 真实导出的两份 Ossie 样本当前都被判 `rejected`。** `order_metrics`（单数据集、无关系、含 `ANSI_SQL`）有 `time.session_zone` 与 `division.operator` 两条差异；`sales_model` 另有 `ossie.datasets` 与 `ossie.relationships`（`crates/metric-interop/tests/fixtures/samples.json`）。S7 范围内目前没有一份真实样本可导入。
8. **草稿的 `source` 是外部表名，不是本地引用。** `crates/metric-interop/tests/fixtures/unity/v01_equivalent.draft.yaml` 的 `source` 是 `SELECT region, qty, amount, day FROM main.shop.orders WHERE qty > 0`。本地模型引用表要求 UUID 与固定版本（`docs/PROJECT.md:11`；`specs/057-dynamic-source-binding/spec.md:7`）。草稿不能直接保存，导入要重写 `source`；外部表与本地登记表的对应关系没有定义。
9. **063 验收发现另外两条产品行为未修。** 受管路径的行数超限返回 502 `BACKEND_FAILED`，查询路径同样的超限返回 413；回滚到已撤销的发布返回 `FORBIDDEN`，拿不到 `BINDING_MISMATCH`。两条都建议 owner 评审，063 没有改产品代码（`specs/063-catalog-acceptance/evidence.md:90,93-94`）。
10. **同步有单页 4 MiB 的规模上限。** Gravitino 单个列表响应超过 4 MiB（约五万个标识符）时该 Schema 无法同步（`specs/060-gravitino-integration/spec.md:224`）；Unity Catalog 一页 50 张表的应答超过 4 MiB 时该 Schema 无法同步（`specs/061-unity-catalog-integration/spec.md:200`）。大目录在同步一步就会失败，M10 若要覆盖大目录需先处理。

## 附录：059 的 E1—E24

E1—E24 是实现阶段的选择，由协调者代批。其中三项不建议代批，理由见 [059 文件的附录](059-catalog-provider.md#附录e1e24-中不建议代批的项)：

| 编号 | 选择 | 不建议代批的理由 |
|---|---|---|
| E1 | 列表省略详情时不先遮挡 | 与正文"列表省略详情时先遮挡待查"直接冲突，改变旧描述的可见性语义 |
| E2 | 增加不经 `Session` 的 `Directory::external_refs` | 新增绕过授权的公开读取面，与正文非目标冲突 |
| E8 | 审计按阶段汇总成一条事件 | 与正文"每次尝试记脱敏计数"冲突，降低审计粒度 |

## 未确认

- 055 的列表是否也不提示隐藏对象（058 E2 的"与 055 一致"未在本次核对）。
- Unity Catalog 的版本探测方式：服务没有版本接口（061 U1）。
- 059 D1 提到的 HTTP 长轮询或流式通知是否在路线图上。
- M10 导入映射的存储位置：现有附加表不与本地对象表建外键（059 D2）。
