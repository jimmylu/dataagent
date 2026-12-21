# 061 Unity Catalog 只读接入

落实 [ADR-005](../../docs/decisions/005-catalog-providers.md)（2026-12-22 已接受）对 Unity Catalog 的验证范围，承接 [M9 整体设计](../../docs/plans/2026-12-16-m9-unified-catalog/README.md) 第 6 节的 061 `unity-catalog-integration`（前置 059）。059 的接口、引擎与存储，060 的传输层、部署配置与产品入口当作输入，不重新设计。

本切片交付第二个真实适配器：按部署配置组装 Unity Catalog 实例，经 HTTP 只读同步表、视图与 Metric View 的描述到本地索引，并用真实的开源 Unity Catalog 0.8.0 核对表类型、分页、授权与 Metric View 的处理。外部 Metric View 只发现和描述，不导入。

## 范围

1. `metric-providers` 增加 `unity` 模块：`CatalogProvider` 实现与表描述到 `ObjectRecord` 的映射。
2. 传输层按协议区分两处：请求可带查询参数；成功应答的外形（Gravitino 带 `code`，Unity Catalog 不带）。其余规则不变。
3. 部署配置接受 `kind` 为 `unity` 的实例，以 `metastore` 绑定远端元存储。
4. 外部描述的 HTTP 投影补充稳定 ID、版本、定义、依赖与部分可见标记；SDK 与 CLI 入口不变。
5. 真实服务核对：记录产品版本、接口版本、测试身份权限、映射差异和未验证项。

## 非目标

- 不写回 Unity Catalog，不建表、不删表、不改授权。适配器只发 `GET`。
- 不把外部对象关联、导入或引用为本地 `TABLE`、`METRIC_VIEW`，不建立绑定，不发布，不参与查询准入。外部 Metric View 的定义只保存原文，不解析、不校验、不转换（062 评估语义差异）。
- 不读取函数、Volume、注册模型、外部位置、凭据，不读取表属性、存储位置、所有者、注释、行过滤与列掩码。
- 不申请表凭据，不访问表数据，不调用 Delta、Iceberg 接口。
- 不实现令牌交换、OAuth 登录与刷新；不实现调用者身份映射或在线授权。
- 不做增量同步：Unity Catalog 的表接口没有变更读取。
- 不接入托管版（Databricks）的专有表类型与字段；托管版只按公开文档核对差异，未实测。
- 不改变 059 的作业、检查点、隔离与提交语义；不改变 060 已有入口的路由、授权与 Gravitino 行为。

## 实测依据

2026-12-18 在本机用 `unitycatalog/unitycatalog:v0.8.0`（镜像摘要 `sha256:20499238…40957831`，2026-12-10 发布）探测，授权后端为默认的 Casbin。接口以该版本的 `api/all.yaml`（SHA-256 `ebb7419f…b4d88c51`）为准。完整记录见 [evidence.md](evidence.md)。

| 观察 | 设计上的处理 |
|---|---|
| 没有版本查询接口；`GET /metastore_summary` 返回 `metastore_id`，同样需要认证 | 不做版本协商。实例以元存储 ID 绑定，协商时核对 |
| 成功应答没有 `code`，错误体是 `{"error_code","details","message"}` | 成功只要求 200 与 JSON 对象；仍只看状态码，不保存错误正文 |
| 表列表项就是完整的表描述：字段、`table_id`、`updated_at`、`view_definition`、`view_dependencies` | 列表项直接成为完整记录，不必逐个读详情 |
| 列表按名称升序，`page_token` 是上一页最后一个名称，任意字符串都被接受；末页 `next_page_token` 为 `null` | 远端令牌原样作为游标。不依赖其含义，循环由引擎检测 |
| `max_results` 为 0 或缺省时一页至多 100 张表；接口描述写上限 50 | 请求 `min(page_size, 50)` |
| `table_id` 在删表重建后改变；改所有者后不变而 `updated_at` 变 | `identity_mode` 为 `stable_id`；`updated_at` 作为版本 |
| `table_type` 可建出 `EXTERNAL`、`VIEW`、`METRIC_VIEW`，预置数据里有 `MANAGED`；`MATERIALIZED_VIEW`、`STREAMING_TABLE` 建表返回 400 | 只声明实测过的三种对象类型，其余类型跳过 |
| `VIEW` 的定义是 SQL，`METRIC_VIEW` 的定义是 YAML，原文读回逐字节相同 | 定义按原文保存，不解析 |
| 名称不得含句点、空格、斜杠、控制字符与非 ASCII，至多 255 字符；大小写保留且区分 | 详情路径 `tables/{catalog.schema.table}` 是一个路径段。含句点或斜杠的名称按畸形处理 |
| 无权对象在列表中被过滤，详情 403；没有任何授权的身份看到空列表而不是 403 | 列表缺席不等于删除。引擎对缺席的旧身份逐个探测，403 记为拒绝，404 记为缺席 |
| 只有目录 `BROWSE` 的身份：不带 `include_browse=true` 时列表为空；带上后对象 `browse_only` 为真，有字段与 `table_id`，没有定义、依赖、存储位置和属性 | 请求一律带 `include_browse=true`。仅浏览对象记为部分可见，定义与依赖标为未知 |
| 只有 `BROWSE` 的身份读 Catalog 描述：不带 `include_browse=true` 是 403，带上后 200 且 `browse_only` 为真；没有任何授权的身份两种写法都是 403 | 协商读 Catalog 时同样带 `include_browse=true`，仅浏览的 Catalog 可以通过。没有任何授权的身份在协商位置被阻断，不会把“全部看不到”当成“全部缺席” |
| Schema 上的 `READ METADATA`（加上级用途授权）可读完整描述含定义，无需 `SELECT` | 推荐给同步账号的最小授权 |
| 未登记的用户一律 403；过期或无效令牌 401 | 协商位置的 403 与 401 阻断实例 |
| 字段 `position` 从 0 起，服务端按它排序返回；`nullable` 缺省为真；列名可含空格 | 位置加 1 后保存，与 060 一致从 1 起 |

## 已确认的决定

以下各项 owner 于 2026-12-22 按推荐批准。正文与验收按推荐项展开并已按推荐项实现，规格状态转为 `implemented`。

| 编号 | 决定 | 推荐 | 影响 | 批准 |
|---|---|---|---|---|
| U1 | 锁定的目标版本 | 开源 0.8.0 的 `/api/2.1/unity-catalog`；托管版以 2026-12-18 的公开文档为准，只记录差异 | 服务没有版本接口，无法在线拒绝其他版本。升级远端后须重跑真实核对 | owner 于 2026-12-22 按推荐批准 |
| U2 | 实例绑定什么 | 端点与 `metastore_id`，协商时核对，不符即 `unsupported` | 端点被指到另一个元存储时不会把两边的对象混在一起。运维需先查出元存储 ID | owner 于 2026-12-22 按推荐批准 |
| U3 | 身份方案 | 只接受 `stable_id`，稳定 ID 为 `table_id`。导入启动时生效：维持 `table_id`，由人决定；已导入对象不自动替换、不自动退役，标记“来源身份已缺席”，由人显式选择替换或并存 | 删表重建表现为旧身份缺席、新身份出现，不会被当成同一对象。远端没有按 ID 读取的接口，探测仍按名称读取再核对 ID | owner 于 2026-12-22 按推荐批准 |
| U4 | 同步哪些表类型 | `MANAGED`、`EXTERNAL` 记为 `table`，`VIEW` 记为 `view`，`METRIC_VIEW` 记为 `metric_view`；其余类型跳过 | 未实测的类型不猜测。物化视图、流表与托管版专有类型在本地不可见，也没有计数 | owner 于 2026-12-22 按推荐批准 |
| U5 | 是否请求仅浏览对象 | 是，带 `include_browse=true` | 仅有 `BROWSE` 的同步账号能发现对象但读不到定义。部分可见的对象每次同步多一次详情读取 | owner 于 2026-12-22 按推荐批准 |
| U6 | 外部 Metric View 的处理 | 只保存定义原文并经外部描述入口读取；不进入本地模型列表，不发布 | 与 ADR-005 一致。导入与语义校验留给 062 之后 | owner 于 2026-12-22 按推荐批准 |
| U7 | 定义的大小上限 | 128 KiB，超出则只隔离该对象 | 保证任何可见对象都能放进一页外部描述。超大的视图定义读不到 | owner 于 2026-12-22 按推荐批准 |
| U8 | 托管版端点 | 不放开公网地址策略（060 G6），托管版只能经私网端点访问且未实测 | 公网上的 Databricks 工作区连不上。放开需要单独的出站策略决定 | owner 于 2026-12-22 按推荐批准 |

## 映射

一个实例绑定一个元存储。`scope` 的每个根是 `[catalog]` 或 `[catalog, schema]`，至多 16 个不同的目录。

| 本地 | Unity Catalog |
|---|---|
| 实例 | 端点 + 元存储 ID |
| 命名空间 `[c]` | Catalog `c`，只列其 Schema，自身没有对象 |
| 命名空间 `[c, s]` | Schema `s`，没有子命名空间 |
| 对象类型 | 见下表 |
| 稳定 ID | `table_id` |
| 版本 | `updated_at` 的十进制文本 |
| 字段 | 列：`name`、`type_text`、`nullable`（缺省为真）、`position + 1` |
| 定义 | `view_definition` 原文；`table` 没有定义，记为空文本 |
| 依赖 | `view_dependencies` 中表与函数的全名，按句点拆成三段；`table` 记为空列表 |

| `table_type` | 对象类型 | 定义 |
|---|---|---|
| `MANAGED`、`EXTERNAL` | `table` | 无 |
| `VIEW` | `view` | SQL 原文 |
| `METRIC_VIEW` | `metric_view` | YAML 原文 |
| `MATERIALIZED_VIEW`、`STREAMING_TABLE`、托管版的 `FOREIGN` 与两种 `SHALLOW_CLONE`、其他 | 跳过 | — |

### 能力协商

依次读取元存储摘要与每个范围根所属的 Catalog（带 `include_browse=true`），全部在一次调用时限内完成。

| 检查 | 不满足时 |
|---|---|
| `metastore_id` 等于配置的 `metastore` | `unsupported` |
| Catalog 存在且返回的名称相符 | 不存在 `not_found`，名称不符 `malformed` |

仅浏览的 Catalog 可以通过协商，其下的对象按部分可见处理。通过后声明：类型 `table`、`view`、`metric_view`，可列举、可分页、有详情、有稳定 ID、有版本、有定义，无增量。任何一步的 401、403、404 按传输规则返回，引擎在协商位置一律阻断实例。

### 列举

- `list_namespaces([c])` 读 `schemas?catalog_name=c`；`[c, s]` 返回空页；更深返回 `not_found`。不带父命名空间的调用返回 `unsupported`。
- `list_objects([c, s])` 读 `tables?catalog_name=c&schema_name=s`；`[c]` 返回空页。
- 每次请求带 `max_results=min(page_size, 50)` 与 `include_browse=true`，有游标时带 `page_token`。游标必须是 1—4096 字节的 UTF-8 文本，否则 `cursor_expired`。
- 应答的 `next_page_token` 为 `null` 或缺失表示末页；为空串或超过 4096 字节是 `malformed`。空页带后续令牌是合法的。
- Schema 项的 `catalog_name`、表项的 `catalog_name` 与 `schema_name` 必须与请求相符，名称必须可用，否则整页 `malformed`。
- 表类型不在映射表内的项被跳过。跳过后一页可以为空。

### 表描述到记录

列表项与详情用同一个映射。结果有三种：

| 情况 | 结果 |
|---|---|
| `name`、`table_id`、`table_type` 任一缺失或不是文本，`name` 含句点、斜杠、控制字符或超过 255 字节，`table_id` 为空或超过 255 字节 | 整页（或该详情）`malformed` |
| 字段数组缺失或某列无法表达；定义超过 128 KiB；依赖的全名不是三段；规范化后的描述超过 059 的单对象上限 256 KiB | 对象缺陷，见下 |
| 其余 | 完整或部分可见的记录 |

- 完全可见（`browse_only` 不为真）：`table` 的定义为空文本、依赖为空列表。`view` 与 `metric_view` 的定义取 `view_definition`，为 `null` 或缺失时标为未知；依赖取 `view_dependencies`，缺失时标为未知。
- 仅浏览（`browse_only` 为真）：`visibility` 为部分可见，定义与依赖一律标为未知，字段照常。
- 列的 `name` 为 1—255 字节且无控制字符，`type_text` 为 1—1024 字节且无控制字符，`position` 为 0 到 9999 的整数，`nullable` 为布尔或缺省；否则该列无法表达。
- 版本：`updated_at` 为非负整数时取其十进制文本，否则没有版本。

对象缺陷只隔离该对象：列表里它以“字段、定义、依赖均未知”的摘要出现，引擎随后读取详情；详情位置的同一缺陷返回 `malformed`，按 059 只遮挡该对象。远端修复后的下一次同步恢复可见。

完全可见的对象降为仅浏览属于 059 的“可见内容收缩”：当次同步后该对象进入复核而不可见，下一次全量读到相同内容才以部分可见出现。

### 详情

- `get_object` 接受三种对象类型，命名空间必须是 `[c, s]`，其他返回 `not_found`。
- 读 `tables/{c.s.name}?include_browse=true`。返回的 `catalog_name`、`schema_name`、`name` 必须与请求相符，否则 `malformed`。
- 返回的 `table_id` 与请求的稳定 ID 不同，或映射后的对象类型不同（含被跳过的类型）：`not_found`。同名的另一个对象不是被探测的对象。

## 传输规则

沿用 060 的全部规则，只有两处按协议区分：

| 项 | Gravitino | Unity Catalog |
|---|---|---|
| `Accept` | `application/vnd.gravitino.v1+json` | `application/json` |
| 成功应答 | 200、JSON 对象且 `code` 为 0 | 200、JSON 对象 |

- 请求可带查询参数。键与值按 `application/x-www-form-urlencoded` 编码，键为固定的 ASCII 名称；值含控制字符时不发请求，返回 `malformed`。
- Unity Catalog 的路径前缀固定为 `api/2.1/unity-catalog`，接在端点的基路径之后。
- 状态码映射、正文上限、时限、凭据、信任根、不跟随重定向、不走代理与 060 相同。凭据只接受 `Bearer`。

## 部署配置

`METRIC_PROVIDERS_CONFIG` 的每个实例按 `instance.kind` 取 `gravitino` 或 `unity`。Gravitino 实例的写法与行为不变。

```json
{"providers":[{
  "workspace":"shop",
  "endpoint":"https://unity.internal:8443",
  "metastore":"f227aa1a-8ac8-4558-b359-5d9cfc8708f3",
  "generation":0,
  "instance":{"id":"uc","kind":"unity","scope":[["lab","sales"]],
    "identity_mode":"stable_id","credential_ref":"uc-reader",
    "tls_roots":["corp-ca"],"allowed_hosts":["unity.internal"]}
}]}
```

- `kind` 为 `unity` 时必须给出 `metastore`（1—255 字节，无控制字符），不得给出 `metalake`；`identity_mode` 必须是 `stable_id`；凭据方案必须是 `Bearer`。`kind` 为 `gravitino` 时不得给出 `metastore`。
- 范围根为 1 或 2 段，每段是可用的名称且不含句点与斜杠。
- `binding` 为 `["unity", 端点规范文本, 元存储 ID]` 规范 JSON 的 SHA-256 十六进制。端点或元存储变化即升代，规则同 060 G9、G11。
- 其余（别名环境变量、16 个实例上限、受管模式才读取、无效即拒绝启动且不回显内容）与 060 相同。

## 外部描述的投影

`GET /v1/catalog/external/{instance}/objects` 的对象在 060 的键之外按需补充，没有值的键不出现，因此 Gravitino 实例的输出不变：

| 键 | 出现条件 | 内容 |
|---|---|---|
| `id` | 远端有稳定 ID | `table_id` |
| `version` | 远端有版本 | `updated_at` 文本 |
| `definition` | 定义已知且非空 | 原文 |
| `dependencies` | 依赖已知且非空 | 路径数组，每项是名称段数组 |
| `partial` | 部分可见 | `true` |

`unknown` 照旧列出未知的部分。授权、分页、预算与 `oversized` 规则不变。SDK 与 CLI 透传服务端 JSON，没有新增参数。

外部 `metric_view` 只出现在这个入口。`metric catalog list`、`SHOW METRIC VIEWS`、`DESCRIBE` 与查询准入不读取外部索引。

## 验收

每个 ID 对应一个表驱动测试。前四项离线并进入默认测试；后两项需要本机 PostgreSQL，H6106 另需 Docker，标记 `ignore`。

| ID | 场景与可观察断言 |
|---|---|
| H6101 | `unity_records` 逐行核对表类型映射与跳过；用 0.8.0 实测的表、视图、Metric View 与仅浏览样本核对字段、位置、可空、稳定 ID、版本、定义原文与依赖；仅浏览样本为部分可见且定义、依赖未知；缺 `view_definition` 的视图定义未知；缺名称、ID 或类型为整体畸形；坏列、超大定义、依赖不是三段为对象缺陷。 |
| H6102 | `transport_wire` 用回环脚本服务核对：查询参数按顺序发出并正确编码（空格、`&`、`=`、非 ASCII），值含控制字符不发请求；Unity Catalog 的 `Accept` 为 `application/json`，没有 `code` 的 JSON 对象成功，非对象 `malformed`；Gravitino 的 `Accept` 与 `code` 规则不变；带查询参数的请求仍只有 `GET` 且不跟随重定向。 |
| H6103 | `unity_mapping` 用脚本化的 Unity Catalog 响应核对：协商逐项（元存储 ID 不符、Catalog 不存在、名称不符、401、403；仅浏览的 Catalog 通过）及声明的能力；命名空间与对象列举；请求带 `max_results=min(page_size,50)`、`include_browse=true` 与原样的 `page_token`，逐页读全且每个对象一次；空页带令牌继续，空串令牌与超长令牌 `malformed`，非 UTF-8 游标 `cursor_expired`；项的归属不符整页 `malformed`；未列出的表类型被跳过；对象缺陷在列表为摘要、在详情为 `malformed`；详情的路径段、ID 不符与类型不符为 `not_found`、403 为 `permission_denied`；请求记录只有 `GET`。 |
| H6104 | `unity_config` 核对配置解析：`unity` 缺 `metastore`、带 `metalake`、`identity_mode` 为 `name`、凭据为 `Basic`、范围根含句点均拒绝；`gravitino` 带 `metastore` 拒绝；端点或元存储变化改变实例摘要，凭据内容不改变；同一份配置里两种实例并存；Gravitino 基准配置的 `binding` 与 060 的取值逐字节相同。 |
| H6105 | `unity_entries` 启动真实 `metric-server` 与脚本化 Unity Catalog，经 CLI 走完整链路：同步完成后外部描述含 `table`、`view`、`metric_view` 三类，带 `id`、`version`，视图与 Metric View 带定义原文与依赖，表没有这些键；仅浏览对象带 `partial` 且定义未知；被跳过的类型不出现；本地模型列表与 `SHOW METRIC VIEWS` 的输出在同步前后相同，只含本地模型；改名后引用号不变而名称更新；删表重建后旧引用不可见、新引用出现；收回一张表的权限后再同步，该表不可见而其余保留；带缺陷的对象只隔离自身，修复后恢复；完全可见降为仅浏览时先不可见，再同步一次才以 `partial` 出现；凭据不是 `Bearer` 时拒绝启动；远端 401 后实例 `untrusted` 且外部描述为空，审计不含远端正文；元存储 ID 不符时同步以 `unsupported` 失败；Gravitino 与 Unity Catalog 两个实例并存，Gravitino 对象的键集合与 060 相同。 |
| H6106 | `unity_live` 用 `unitycatalog/unitycatalog:v0.8.0`（启用授权）与真实 `metric-server`：管理员身份全量同步，对象类型、字段、定义原文与建表时给出的逐项相等；120 张表按页读全；`READ METADATA` 身份读到完整描述；`SELECT` 身份只看到被授权的对象；`BROWSE` 身份看到全部对象但定义未知；撤销一张表的授权后再同步，该表不可见；删表重建后旧引用不可见；没有任何授权的身份与未登记的身份使实例 `untrusted`（`permission_denied`）；过期令牌使实例 `untrusted`（`auth`）；暂停容器后同步以 `transient` 失败，上次索引保留。 |

## 已知局限

- 服务没有版本接口，适配器无法拒绝未实测的版本；绑定只核对元存储 ID。
- 被跳过的表类型没有计数，也不在任何入口出现。
- 远端没有按 ID 读取：探测与详情按名称读取再核对 ID。对象被改名且同名位置出现了另一个对象时，旧身份的探测得到 `not_found`，改名后的对象由列表发现，两者在同一轮内完成。
- 部分可见（仅浏览）的对象每次同步多一次详情读取，结果仍是部分可见。
- 一页 50 张表的应答超过 4 MiB（平均每张约 80 KiB 的描述）时该 Schema 无法同步，需调小 `page_size`。
- 定义超过 128 KiB 的视图被隔离，读不到描述。
- 托管版（Databricks）、OPA 授权后端、令牌交换与外部身份提供方、HTTPS 上的真实服务、0.8.0 以外的版本未验证。
