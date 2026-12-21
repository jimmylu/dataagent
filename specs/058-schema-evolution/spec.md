# 058 表结构演化的差异与影响

落实 [M9 整体设计](../../docs/plans/2026-12-16-m9-unified-catalog/README.md) 的 `schema-evolution`，关联 [ADR-002](../../docs/decisions/002-catalog-storage.md) 与 [ADR-003](../../docs/decisions/003-catalog-access.md)。054 刷新已能追加表版本，056、057 让模型、发布和绑定固定表版本，执行和预检核对 Doris 实表。缺口是表变更后无法回答改了什么、哪些模型字段和发布受影响，也没有演化场景下回放与回滚的验收。

本切片新增一个只读入口并补齐验收。不新增目录格式、表或迁移，不改变 054 登记合同与响应，不放宽任何执行许可。

## 接口

`GET /v1/catalog/objects/{target}/dependents`，仅格式 5 受管服务。`target` 为表 UUID、短名或三段全名，解析规则同 055 详情。查询参数各至多一次：

| 参数 | 含义 |
|---|---|
| `version` | 被依赖的表版本，正整数，默认最新登记版本 |
| `compare` | 对照的表版本，正整数且不等于 `version`。给出时返回差异与判定 |
| `model` | 只看一个模型，单段存储名 |

SDK 为 `CatalogRequest::Dependents`，CLI 为 `metric catalog dependents <目标> [--version n] [--compare m] [--model 名称]`，输出响应 JSON。

```json
{"object_id":"表 UUID","name":"local.default.sales","version":1,"latest":2,"compare":2,
 "table_changed":false,
 "changes":[{"column":"buyer","change":"removed","before":{"ordinal":2,"type":"int64","nullable":true}}],
 "dependents":[{"object_id":"模型 UUID","model":"buyer_metrics","revision":1,"head":true,
   "publications":[{"publication":1,"binding_version":7,"state":"current"}],
   "columns":["bucket","buyer"],"verdict":"breaking",
   "reasons":{"model":{"verdict":"breaking","reason":"invalid_model"}},
   "affected":[{"path":"measure/buyers","columns":["buyer"]},{"path":"query/regional","columns":["buyer"]}]}]}
```

- `changes` 按列名比较两版合同，顺序为旧版列序后接新增列。`change` 取 `added`、`removed`、`changed`。`changed` 附 `attributes`，取 `type`、`nullable`、`ordinal`、`physical` 的子集。`ordinal` 只看两版共有列的相对次序，删列不会让后续列全部报移动。原生类型、键和附加属性的变化只标 `physical`，不回显取值。`before`、`after` 只含 `ordinal`、`type`、`nullable`。`table_changed` 表示列以外的合同属性有变化。
- `dependents` 列出直接以 `edge=source` 固定 `version` 的模型版本，范围限于模型的最新保存版本和被任一发布固定的版本，按模型名和版本排序。已退役模型不列出。`publications` 按发布号降序最多 100 条，`state` 取 `current`（最新且未撤销）、`superseded`、`revoked`。`columns` 是该版本经定义、过滤、来源 SQL 和登记查询实际到达的本表列。
- 给出 `compare` 时，把该模型版本的来源换成对照版本的合同，按 039 的变更检查重新编译。`verdict` 取 `review` 或 `breaking`，表版本变化至少需要复核。`reasons` 沿用 039 的路径和原因；对照合同下模型无法通过校验时为 `{"model":{"verdict":"breaking","reason":"invalid_model"}}`。`affected` 列出到达了被删除或 `type`、`nullable`、`physical` 有变化的列的 `dimension/*`、`measure/*`、`model/filter`、`query/*` 路径，仅次序变化和新增列不计入。未给 `compare` 时省略 `compare`、`table_changed`、`changes`、`verdict`、`reasons`、`affected`。
- 判定只覆盖模型定义和登记查询，不覆盖临时 SQL。`review` 不代表可以继续执行：057 的绑定核对完整合同，实表变成新版本后，固定旧版本的发布一律被拒绝，直到新绑定和新发布就位。

## 授权与错误

表需要 `access.objects` 对其 UUID 授予 `describe`，`version` 或 `compare` 不是最新登记版本时还需 `history`。依赖模型只在调用者能读取其定义时列出：`access.models` 包含它、`access.read` 为真、具备其全部来源的引用权且上游链接可见。其余模型静默省略，不返回数量或提示，空列表不代表没有依赖。需要完整影响时使用覆盖全部模型的身份。本接口不要求也不授予 `register`、`publish`、`execute`。

| 结果 | 条件 |
|---|---|
| 400 `INVALID_REQUEST` | 未知或重复参数，非正整数版本，`compare` 等于 `version`，非法目标或模型名 |
| 404 `NOT_FOUND` | 非格式 5、跨工作区、对象不存在、不是表、无 `describe`、版本不存在或无权查看该版本 |
| 413 `RESOURCE_LIMIT` | 依赖版本超过 32 个或响应超限，用 `model` 收窄 |
| 503 `CATALOG_UNAVAILABLE` | 合同或快照摘要不符、规划并发已满 |

读取在一个可重复读只读事务内完成，与并发刷新、保存和发布互不阻塞。

## 已批准的选择

以下各项 owner 于 2026-12-22 按推荐批准，规格状态转为 `implemented`。评审改变任何一项时调整实现和验收。

| 编号 | 决策点 | 建议 | 批准 |
|---|---|---|---|
| E1 | 入口 | 独立只读接口和 `metric catalog dependents`。登记响应保持 054 的精确回放，不附带差异 | owner 于 2026-12-22 按推荐批准 |
| E2 | 隐藏依赖 | 不提示是否存在不可见的依赖模型，与 055 一致。代价是低权限身份可能误判无影响 | owner 于 2026-12-22 按推荐批准 |
| E3 | 发布信息 | 能读取模型定义的身份可见发布号、绑定号和状态，不另要求 `publish` 或 `rollback` | owner 于 2026-12-22 按推荐批准 |
| E4 | 判定 | 复用 039，不新增 `compatible`。新增列也要复核 | owner 于 2026-12-22 按推荐批准 |
| E5 | 物理属性 | 只标 `physical`，不回显原生类型、键和附加属性 | owner 于 2026-12-22 按推荐批准 |
| E6 | 上限 | 单次 32 个依赖版本，超出返回 413，不做分页 | owner 于 2026-12-22 按推荐批准 |

## 非目标

- 同名重建后的身份变化仍返回 409，不提供接受新身份的入口。
- 不自动切换来源版本、保存模型、发布或通知。不持久化字段级依赖，每次从固定快照重算。
- 不新增执行策略，`bigint_v1` 范围不变。不提供控制台 `SHOW DEPENDENTS`、以指标视图为目标的查询和传递依赖，模型间影响沿用 `metric model check`。

## 验收

- H5801 离线验证差异分类和影响判定：增列、删列、类型与可空变化、相对次序、物理属性，以及字段、过滤、登记查询到列的追溯和 `review`、`breaking` 判定。
- H5802 临时 PostgreSQL 验证授权和可见性：无 `describe`、无 `history`、跨工作区、指标视图目标均为 404，不可读模型不出现也无提示；发布状态、`model` 过滤、32 上限和参数错误符合合同。
- H5803 CLI 注册非内置表并发布两个模型后删列。并发刷新只产生一个新版本。差异和影响指向受影响的度量、登记查询和当前发布。旧发布不切换到新版本，查询、历史回放和回滚到旧发布都被拒绝且当前发布不变。新版本、新绑定和新发布的结果与手算一致。移除旧绑定后回滚返回 `BINDING_MISMATCH`。
- H5804 CLI 提供 `catalog dependents` 帮助，本地拒绝非法目标、版本和模型名，不发起请求。
