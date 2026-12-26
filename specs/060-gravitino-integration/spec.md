# 060 Gravitino 只读接入

落实 [ADR-005](../../docs/decisions/005-catalog-providers.md)（2026-12-22 已接受）对 Apache Gravitino 的验证范围，承接 [M9 整体设计](../../docs/plans/2026-12-16-m9-unified-catalog/README.md) 第 6 节的 060 `gravitino-integration`（前置 059）。实现基线 `084dc95`。059 的接口、引擎与存储当作输入，不重新设计。

本切片交付第一个真实适配器和 059 留下的产品入口：按部署配置组装 Gravitino 实例，经 HTTP 只读同步到本地索引，提供同步控制与外部描述读取的 HTTP、SDK、CLI 入口，并用真实 Gravitino 2.0.0 与 Doris 4.1.3 核对 Metalake 映射、类型和实例兼容性。

## 范围

1. 新 crate `metric-providers`：外部目录的 HTTP 传输规则（061 复用）、Gravitino 适配器、类型文本与 Doris 类型对照、部署配置解析。
2. `metric-server` 按可选的 `METRIC_PROVIDERS_CONFIG` 在启动时登记实例，凭据和信任根只从部署环境读取。
3. 目录层补两个入口：非阻塞读取单个作业，按身份读取可见的外部描述；新增 `managed.external` 授权。
4. HTTP 路由 `/v1/catalog/external/…`，SDK `CatalogRequest` 与 CLI `metric catalog sync …`、`metric catalog external`。
5. 真实服务核对：记录产品版本、接口版本、测试身份权限、映射差异和未验证项。

## 非目标

- 不写回 Gravitino，不建表、不删表、不改授权。适配器只发 `GET`。
- 不把外部对象关联、导入或引用为本地 `TABLE`、`METRIC_VIEW`，不建立绑定，不发布，不参与查询准入。ADR-005 的“管理员明确映射后才能关联”不在本切片。
- 不接入 `jdbc-doris` 以外的 Gravitino 目录类型，不读取视图、Fileset、Topic、Model、标签、策略、统计和 Gravitino 2.0 的指标对象（062 评估）。
- 不读取表注释、属性、分区、分布和索引；不保存 Gravitino 返回的 JDBC 地址与用户。
- 不实现 OAuth 令牌获取与刷新、Kerberos；不实现调用者身份映射或在线授权。
- 不做增量同步：Gravitino 2.0.0 的 REST 没有变更读取接口。
- 不改变 059 的作业、检查点、隔离与提交语义；不改变 054、057、058 的任何合同。

## 实测依据

2026-12-18 在本机用 `apache/gravitino:2.0.0`（镜像摘要 `sha256:db5e6f1b…a96420f7`）与 `apache/doris:all-in-one-4.1.3` 探测，结论写入设计。完整记录见 [evidence.md](evidence.md)。

| 观察 | 设计上的处理 |
|---|---|
| `GET /api/version` 返回 `2.0.0`，不需要 Metalake 成员身份 | 能力协商先读版本，只接受 `2.0.x` |
| 表列表 `…/schemas/{s}/tables` 一次返回全部标识符，无分页参数，只有名称 | 适配器按名称排序后以名称为游标切页；列表项无字段，由引擎读详情 |
| 表没有稳定 ID，`audit` 为空，没有版本标识 | `identity_mode` 只能是 `name`；变化靠内容摘要发现 |
| Doris 视图不在表列表中，按表读取返回 500，视图接口返回 501 | 对象类型只有 `table` |
| `ARRAY`、`MAP`、`STRUCT` 列被报告为 `integer`；`BITMAP` 报告为 `external(bit)`；`HLL`、`VARIANT`、`IPV4`、`IPV6` 报告为 `external(unknown)` | 外部字段类型只作描述。对照函数给出期望的 Doris 类型，真实核对把不一致列为已知差异 |
| 带 NGRAM_BF 索引的表读取详情返回 501 | 对象详情的 501 按对象畸形隔离，不阻断实例 |
| 错误体带 `stack` 与内部消息 | 只看状态码，不保存、不转发错误正文 |
| 启用授权后：列表只含有权对象，无权对象或 Schema 返回 403，非 Metalake 成员一律 403 | 403 按调用位置隔离对象、子树或实例 |
| `simple` 认证接受任意用户名，不校验身份 | 只用于测试；真实身份校验未验证 |
| Doris 不可达时 Gravitino 不返回，连接一直挂起 | 每次调用按上下文时限中止，记为暂时错误 |
| 名称保留大小写，可含空格 | 路径逐段百分号编码；`.` 与 `..` 拒绝 |

## 已确认的决定

以下各项 owner 于 2026-12-22 按推荐批准。正文与验收按推荐项展开并已按推荐项实现，规格状态转为 `implemented`。

| 编号 | 决定 | 推荐 | 影响 | 批准 |
|---|---|---|---|---|
| G1 | 适配器放在哪里 | 新 crate `metric-providers`，依赖 `metric-catalog` 的接口与 `reqwest` | `metric-catalog` 不引入 HTTP。061 在同一 crate 加模块，共用传输规则 | owner 于 2026-12-22 按推荐批准 |
| G2 | 入口是否随 060 交付 | 是：HTTP、SDK、CLI 的同步控制与外部描述读取 | 059 明确把入口留给 060/061。没有入口就无法在部署中使用，也无法做 063 的端到端验收 | owner 于 2026-12-22 按推荐批准 |
| G3 | 外部描述的读取授权 | 新增 `managed.external`，默认关 | 与同步、审计分开授权。未授权身份看不到任何外部名称。旧版本拒绝未知字段，回退要删该字段 | owner 于 2026-12-22 按推荐批准 |
| G4 | 接受的 Gravitino 版本 | 只接受 `2.0.x`，其余 `unsupported` 并阻断实例 | 未实测的版本不猜测兼容。升级 Gravitino 小版本需先补实测并放开 | owner 于 2026-12-22 按推荐批准 |
| G5 | 接受的目录类型 | 只接受 `relational` 且 `provider` 为 `jdbc-doris` | 其他类型的类型映射未核对。范围根指向其他目录时实例被阻断 | owner 于 2026-12-22 按推荐批准 |
| G6 | 网络地址策略 | 沿用数据库地址策略：默认只允许回环，`--allow-private-databases` 时允许私网 IPv4 与解析到单一私网地址的名称，公网地址拒绝；启动时解析并固定地址 | 防止把服务当作任意请求代理。该开关含义扩大到外部目录。公网托管目录不可达，061 需另议 | owner 于 2026-12-22 按推荐批准 |
| G7 | 明文 HTTP | 只允许回环地址字面量；其余必须 HTTPS、TLS 1.3、只信任配置的根 | 本机测试与边车代理可用明文。TLS 1.2 的服务端连不上 | owner 于 2026-12-22 按推荐批准 |
| G8 | 凭据形式 | 部署环境变量或文件给出完整的 `Authorization` 值，只接受 `Basic` 与 `Bearer` 方案 | 不实现令牌获取。令牌到期由运维轮换并递增 `revision`，重启生效 | owner 于 2026-12-22 按推荐批准 |
| G9 | 端点与 Metalake 变化 | 服务端把端点与 Metalake 的摘要写入实例配置的 `binding`，变化即升代 | 换远端后旧描述立即阻断，须给出当前代次并重新全量。059 的配置摘要对未设置 `binding` 的实例不变 | owner 于 2026-12-22 按推荐批准 |
| G10 | 对象详情返回 501 或 400 | 按对象畸形隔离 | 一张不可表达的表不拖垮整个实例。其余位置的 501 仍阻断实例 | owner 于 2026-12-22 按推荐批准 |
| G11 | 配置代次的来源 | 部署配置的 `generation` 填当前代次，首次为 0；配置未变时忽略 | 改配置必须显式给出当前代次，防止旧配置文件回滚覆盖 | owner 于 2026-12-22 按推荐批准 |

## 映射

一个实例绑定一个 Metalake。`scope` 的每个根是 `[catalog]` 或 `[catalog, schema]`，至多 16 个不同的目录。Metalake 不进入命名空间路径。

| 本地 | Gravitino |
|---|---|
| 实例 | 端点 + Metalake |
| 命名空间 `[c]` | Catalog `c`，只列其 Schema，自身没有对象 |
| 命名空间 `[c, s]` | Schema `s`，没有子命名空间 |
| 对象类型 `table` | 表。身份键为名称 |
| 字段 | 列：名称、`nullable`（缺省为真）、位置从 1 起、类型文本 |
| 定义、依赖 | 表没有定义与依赖，详情中记为空文本与空列表 |
| 版本、稳定 ID | 无 |

### 能力协商

依次读取版本、Metalake、每个范围根所属的 Catalog，全部在一次调用时限内完成。

| 检查 | 不满足时 |
|---|---|
| 版本为 `2.0.x` | `unsupported` |
| Metalake 存在且 `in-use` 不为 `false` | 不存在 `not_found`，停用 `unsupported` |
| Catalog 为 `relational`、`jdbc-doris`，`in-use` 不为 `false` | `unsupported` |

通过后声明：类型 `table`，可列举、可分页、有详情，无稳定 ID、无版本、无定义、无增量。任何一步的 401、403、404 按下节映射返回，引擎在协商位置一律阻断实例。

### 列举与详情

- `list_namespaces([c])` 读 Schema 列表；`[c, s]` 返回空页；更深返回 `not_found`。不带父命名空间的调用返回 `unsupported`（引擎只从范围根出发，不列举 Catalog）。
- `list_objects([c, s])` 读表列表；`[c]` 返回空页。标识符的 `namespace` 必须等于 `[metalake, c, s]`，否则 `malformed`。
- 列表按名称字节序排序去重。游标是上一页最后一个名称，下一页取严格大于它的名称，至多 `page_size` 条。每页重新读取完整列表，游标单调，不会循环。
- 列表项只有名称：`fields`、`definition`、`dependencies` 均未知，引擎逐个读详情。
- `get_object` 只接受 `table`，其他类型 `not_found`。返回的表名必须等于请求的名称。列缺名称或类型、类型无法渲染时 `malformed`。
- 名称为空、为 `.` 或 `..`、含控制字符时不发请求：列表中出现即 `malformed`，详情目标如此则 `malformed`。

### 类型文本

`native_type` 是 Gravitino 类型的规范文本，只用于展示与摘要。

| Gravitino JSON | 文本 |
|---|---|
| 字符串，如 `long`、`decimal(12,3)`、`timestamp(6)` | 原样，1—255 字节，不含控制字符 |
| `{"type":"struct","fields":[…]}` | `struct<名称:类型,…>`，名称不是字母数字下划线时按 JSON 字符串转义 |
| `{"type":"list","elementType":…}` | `list<类型>` |
| `{"type":"map","keyType":…,"valueType":…}` | `map<类型,类型>` |
| `{"type":"union","types":[…]}` | `union<类型,…>` |
| `{"type":"unparsed","unparsedType":t}` | `unparsed(t)` |
| `{"type":"external","catalogString":t}` | `external(t)` |

嵌套超过 16 层、文本超过 1024 字节或形状不在表内均为 `malformed`。

对照函数 `doris_type(native)` 给出该文本在 `jdbc-doris` 目录下期望的 Doris `DESC` 类型，未列出的返回空。它不参与同步，只用于核对。

| 类型文本 | 期望的 Doris 类型 |
|---|---|
| `boolean`、`byte`、`short`、`integer`、`long` | `boolean`、`tinyint`、`smallint`、`int`、`bigint` |
| `float`、`double`、`date` | 同名 |
| `decimal(p,s)`、`char(n)`、`varchar(n)` | 同文 |
| `timestamp(0)`、`timestamp(p)` | `datetime`、`datetime(p)` |
| `string` | `text` |
| `external(largeint)`、`external(json)` | `largeint`、`json` |
| 其余 | 无 |

## 传输规则

适配器的每次远端读取都经同一传输层，061 复用。

- **端点。** `https://host[:port][/base]`，或回环地址字面量的 `http://`。不得带用户信息、查询串或片段。主机小写后必须在实例的 `allowed_hosts` 中。地址在启动时按 G6 解析并固定，之后不再解析。
- **请求。** 只有 `GET`。头只有 `Accept: application/vnd.gravitino.v1+json` 与配置的 `Authorization`。路径逐段百分号编码。不走代理，不跟随重定向，不发送 Cookie。
- **时限。** 每次请求不超过调用上下文的剩余时限。
- **响应。** 正文至多 4 MiB，超出即 `malformed`。成功必须是 200、JSON 对象且 `code` 为 0。
- **凭据。** 值为 `Basic …` 或 `Bearer …`，1—4096 字节，无控制字符。不进入配置摘要、日志、错误或审计。
- **信任根。** 每个别名一个 PEM 文件，至多 1 MiB。HTTPS 只信任这些根，TLS 1.3。

| 远端结果 | 适配器错误 |
|---|---|
| 401，或证书校验失败 | `auth` |
| 403 | `permission_denied` |
| 404 | `not_found` |
| 429 | `rate_limited`，取 `Retry-After` 的纯数字秒数（0 保留为 0），缺省或非法取 1，上限 3600 |
| 408、500、502、503、504，连接失败，超时，正文读取中断 | `transient` |
| 501 | 详情位置 `malformed`，其余 `unsupported` |
| 400 | 详情位置 `malformed`，其余 `malformed` |
| 重定向、其他状态码、非 JSON、`code` 非 0、超限 | `malformed` |

错误只有类别。远端正文、头与地址不进入返回值。

## 部署配置

`METRIC_PROVIDERS_CONFIG` 或 `METRIC_PROVIDERS_CONFIG_FILE` 给出 JSON，只在同时给出 `--enable-catalog` 与 `--enable-managed` 时读取并登记，未设置则不登记任何实例，现有行为不变。未知字段拒绝。外部同步表属于目录格式 5，而仅目录模式停留在格式 2：只开 `--enable-catalog` 却给出该配置时服务拒绝启动，不静默忽略。

```json
{"providers":[{
  "workspace":"shop",
  "endpoint":"https://gravitino.internal:8433",
  "metalake":"lakehouse",
  "generation":0,
  "instance":{"id":"lake","kind":"gravitino","scope":[["doris_lab","sales"]],
    "identity_mode":"name","credential_ref":"lake-reader",
    "tls_roots":["corp-ca"],"allowed_hosts":["gravitino.internal"]}
}]}
```

- `instance` 是 059 的 `ProviderInstance`。`kind` 必须是 `gravitino`，`identity_mode` 必须是 `name`，不得自带 `binding`。
- 凭据读取 `METRIC_PROVIDER_CREDENTIAL_<别名>` 或其 `_FILE`；信任根读取 `METRIC_PROVIDER_ROOT_<别名>_FILE`。别名转大写并把 `-` 换成 `_`；转换后相同的两个别名拒绝。回环明文端点也必须给出信任根别名与文件。
- 至多 16 个实例，同一工作区内 `id` 唯一。任何一项无效则服务不启动，错误信息不含配置内容。
- `binding` 为 `["gravitino", 端点规范文本, Metalake]` 规范 JSON 的 SHA-256 十六进制，由服务端填入实例配置后登记。端点规范文本是小写主机、显式端口、无尾部斜杠的 `scheme://host:port[/base]`。
- 登记以 `generation` 作为预期代次，在目录交给受管面之前完成，每个实例至多等待 10 秒。附加表未安装或不可用、代次不符时服务不启动。

## 目录层与产品入口

### 目录层

- `Session::sync_run(instance, run)`：非阻塞读取本操作者的作业，授权与错误同 `wait_sync`。
- `Session::external_objects(instance, after, limit, snapshot)`：需要 `managed.external`。只返回 059 `visible` 为真的引用，按引用号升序，`limit` 为 1—100。返回实例状态、已提交序号与下一页位置。给出的 `snapshot` 与当前已提交序号不同时 `Conflict`。未授权 `Forbidden`，未登记或跨工作区 `NotFound`。
- 每页载荷合计至多 192 KiB，至少返回一个对象；单个对象超过该预算时只给名称并标记 `oversized`。一次调用至多扫描 10000 条引用。

### HTTP

只在受管模式挂载（理由见“部署配置”）；仅目录模式下这些路径是 404。认证、10 秒时限、错误分类与失败审计沿用现有目录路由：`DELETE` 用控制槽，`GET …/sync/{run}` 用状态槽，其余用普通槽。未登记的实例名与另一工作区的实例一律 404。

| 路由 | 授权 | 成功 |
|---|---|---|
| `POST /v1/catalog/external/{instance}/sync`，必须带 `Idempotency-Key`，无正文 | `managed.sync` | 202 `{"run":{…}}`，作业在后台运行 |
| `GET /v1/catalog/external/{instance}/sync/{run}` | `managed.sync` | 200 `{"run":{…}}` |
| `DELETE /v1/catalog/external/{instance}/sync/{run}` | `managed.sync` | 202 `{"run":{…}}` |
| `GET /v1/catalog/external/{instance}` | `managed.sync` 或 `managed.audit` | 200 同步状态 |
| `GET /v1/catalog/external/{instance}/events?after=&limit=` | `managed.audit` | 200 `{"events":[…]}` |
| `GET /v1/catalog/external/{instance}/objects?after=&limit=&snapshot=` | `managed.external` | 200 `{"state","snapshot","objects":[…],"next"}` |

同键重放沿用 059 E11：作业已结束时返回原作业且不重跑，运行中且租约有效时 409，调用方应凭作业号轮询。丢失了 202 应答的调用方可从同步状态的 `running.id` 取回作业号。

作业摘要含 `id`、`seq`、`state`、`category`、`mode`、`phase`、计数与起止时间。对象含 `ref`、`namespace`、`kind`、`name`、`observed_at`、`fields`（名称、类型文本、可空、位置）与 `unknown`。重复查询参数、未知参数、非数字或越界一律 400。错误沿用 `{"error":{"code"}}`：400 `INVALID_REQUEST`、401、403 `FORBIDDEN`、404 `NOT_FOUND`、409 `CONFLICT`、503 `CATALOG_UNAVAILABLE`、504 `TIMEOUT`。

### SDK 与 CLI

SDK 在 `CatalogRequest` 增加 `External { instance, request }`，`ExternalRequest` 有 `Start`、`Run`、`Cancel`、`Status`、`Events`、`Objects`。本地校验实例名、幂等键、作业号与数值范围，不合法不发请求。

```text
metric catalog sync start <instance> --key <key>
metric catalog sync status <instance> [--run <uuid>]
metric catalog sync cancel <instance> <run>
metric catalog sync events <instance> [--after N] [--limit N]
metric catalog external <instance> [--after N] [--limit N] [--snapshot N]
```

输出为服务返回的 JSON；退出码沿用现有约定（请求被拒 2，服务不可用 1）。

## 验收

每个 ID 对应一个表驱动测试。前四项离线并进入默认测试；后两项需要本机 PostgreSQL，H6006 另需 Docker，标记 `ignore`。

| ID | 场景与可观察断言 |
|---|---|
| H6001 | `gravitino_types` 逐行核对类型文本表与 `doris_type` 表；用 2.0.0 实测的列 JSON 样本核对渲染；嵌套过深、文本过长、未知形状、缺键均 `malformed`。 |
| H6002 | `transport_rules` 用回环脚本服务核对：端点、主机白名单、明文仅回环、含用户信息或查询串拒绝；只发 `GET`，头只有 `Accept` 与 `Authorization`，路径逐段编码；逐行核对状态码映射表、`Retry-After` 取值、重定向不跟随、非 JSON、`code` 非 0、4 MiB 上限、超时。用临时 CA 核对 HTTPS：受信根成功，另一 CA 签发的证书 `auth`，主机名不匹配 `auth`。错误值只有类别。 |
| H6003 | `gravitino_mapping` 用脚本化的 Gravitino 响应核对：协商逐项（版本、Metalake、目录类型与停用）及声明的能力；`[c]`、`[c,s]`、更深路径的命名空间与对象列举；名称游标分页覆盖全部名称一次且有序，标识符命名空间不符 `malformed`；详情的字段位置、可空缺省、表名不符、缺键；`.`、`..` 与含空格、斜杠、非 ASCII 名称的请求路径；对象详情 501 为 `malformed`，列举 501 为 `unsupported`；请求记录只有 `GET`。 |
| H6004 | `provider_config` 核对配置解析：未知字段、错误的 `kind` 与 `identity_mode`、自带 `binding`、超过 16 个实例或目录、重复 `id`、别名转换冲突、缺凭据或信任根、凭据方案不是 `Basic`/`Bearer` 均拒绝；端点或 Metalake 变化改变实例摘要，凭据内容不改变摘要；默认解析策略拒绝私网与名称，私网策略接受。 |
| H6005 | `external_entries` 启动真实 `metric-server` 与脚本化 Gravitino，经 CLI 走完整链路：启动同步返回 202 与作业号，轮询到 `completed`，结束后同键重放返回同一作业；`metric catalog external` 分页读到全部可见表及字段，`snapshot` 不符返回 409；无 `managed.external`、`managed.sync`、`managed.audit` 的身份分别 403，另一工作区 404，未登记实例 404；远端 401 后实例 `untrusted` 且外部描述为空；非法参数 400；未配置实例时原有目录入口不变且外部入口 404；配置的 `generation` 不符、配置无效或仅目录模式给出配置时服务拒绝启动；同配置重启幂等，换 Metalake 须给出当前代次并升代，旧描述立即阻断，重新全量后恢复。 |
| H6006 | `gravitino_live` 用 `apache/gravitino:2.0.0`、`apache/doris:all-in-one-4.1.3` 与真实 `metric-server`：以管理员身份全量同步，逐列比较外部类型的期望 Doris 类型与 Doris `DESC`，差异集合等于规格列出的已知差异；NGRAM_BF 表被隔离而其余表可见；只读身份只看到被授权的表；撤销一张表的授权后再同步，该表不再可见；非成员身份使实例 `untrusted`；暂停 Doris 后同步以 `transient` 失败，上次索引保留。 |

## 已知局限

- 每页重新读取完整表列表，Schema 内表数很多时远端读取量按页数放大。单个列表响应超过 4 MiB（约五万个标识符）时该 Schema 无法同步。
- 持续返回 5xx 的对象会让每次同步以 `transient` 失败并保留旧索引，无法与远端整体故障区分。
- Gravitino 经 `jdbc-doris` 报告的类型不可靠（见“实测依据”），外部字段类型不能作为 Doris 合同的依据。本切片不提供外部描述与本地登记表的在线对照。
- 进程重启后遗留的运行中作业不会自动续跑，需以同一幂等键重新启动接管，或等截止后回收。
- OAuth、Kerberos、HTTPS 上的真实 Gravitino、`2.0.0` 以外的版本、`jdbc-doris` 以外的目录未验证。
