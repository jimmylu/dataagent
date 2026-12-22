# Metric View 开发集成手册

以下示例从交付包解压目录运行。独立 CLI 包包含 `bin/metric`、示例、集成手册和校验信息，部署方按服务包的[运维手册](operations.md)准备库存数据。命令示例使用 Bash、curl、jq 和 Python 3 生成请求 ID。客户端按模式持有证书和 Bearer 令牌，无需数据库密码。

## 1. 选择入口

| 使用场景 | HTTP | CLI |
|---|---|---|
| 调试定义与结果列 | `POST /v1/compile` | `bin/metric compile --request 文件` |
| 评估外部语义定义能否等价导入 | `POST /v1/interop/assess` | `bin/metric assess --request 文件` |
| 单一受信调用方执行许可计划 | `POST /v1/query/local/{id}` | `bin/metric query --source local --request 文件` |
| 使用登记过的指标口径 | `POST /v1/assets/queries/{id}` | `bin/metric model query --request 文件 --id UUID` |
| 临时查询已发布模型 | `POST /v2/assets/sql/{id}`，短名也可用 v1 | `bin/metric`、`bin/metric -c 'SQL'` 或 `bin/metric -f 文件` |

自然人和 Agent 使用 `bin/metric`。业务命令使用 `METRIC_CATALOG_ADDR`，接受回环 IP 和非零端口或双向 TLS 地址，禁止代理和重定向。编译和[互操作评估](semantic-interop.md)不发送令牌。独立查询自动分配 UUID v4 并使用 `METRIC_QUERY_TOKEN`。目录、审计和 DDL 使用 `METRIC_CATALOG_TOKEN`。按身份授权，不要给客户端配置数据库密码。

`METRIC_CATALOG_ADDR` 指向语义服务。无论运维如何配置[私网数据库](operations.md#数据库网络与密码)，独立查询继续使用 `--source local`。SDK 和业务请求都无需提供数据库主机、端口或数据库密钥文件。

Rust 应用可直接依赖工作区的 [`metric-client`](../crates/metric-client/src/lib.rs) 库。在 Tokio 运行时创建 `Client::new(address)` 并复用，调用 `compile(body)`、`assess(body)`、`query(&id, body, token)` 或 `catalog(request, token)`。`QueryId::generate()` 生成独立查询标识，[`CatalogRequest`](../crates/metric-client/src/model.rs) 描述目录操作。请求正文为 JSON 字节。成功返回 `serde_json::Value`，失败按 `Failure::Input`、`Failure::Service` 和 `Failure::Rejected { status, detail }` 处理。

Agent 可通过 stdin 非交互提交请求。退出 0 从 stdout 读取 JSON，退出 2 检查参数、输入和 HTTP 4xx，退出 1 检查服务配置、传输和 HTTP 5xx。失败从 stderr 读取 `error.code`，避免按提示语分支。

`--request -` 从标准输入读取完整 JSON。客户端总超时 12 秒，响应最多 257 KiB。传输或响应异常时编译和独立查询报 `SERVICE_UNAVAILABLE`，目录命令报 `CATALOG_UNAVAILABLE`。超时后服务端可能仍在处理，受管查询应预先指定 ID 并查终态。

请求体为 UTF-8 `application/json`，最多 256 KiB。拒绝未知字段。受管登记查询只收模型、登记查询名和可选发布号。临时查询只收 `sql`。客户端不能指定服务器地址以外的数据库连接、表名绑定、执行许可或凭据。独立查询与受管查询在不同启动模式下提供。

### 控制台和单次 SQL

在交互终端运行 `bin/metric` 或 `bin/metric shell`，用 `\?` 查看当前账号的用法。`\d` 和 `\d+` 按名称分页，每页最多 100 个可执行的发布。`\d 模型` 查看登记名。`\run 模型.查询名` 运行登记查询。`\edit 模型.查询名` 把示例放入编辑区，按回车才会执行。会话只保留最近 50 条输入，退出即清空。编辑时 `Ctrl+C` 清空当前输入，执行时申请取消并等原请求返回。超时后用 `\status UUID` 核实，避免重复提交。

脚本用 `bin/metric -f - --format json < report.sql`。只读一条 UTF-8 SQL，最多 16 KiB。输出重定向时默认 JSON，终端默认表格。`-c` 会让 SQL 出现在进程参数中。失败时检查 stderr 的 `error.code` 和可选 `query_id`。

只有新入口支持 `~/.config/metric/client.json`。只要设置了地址、目录令牌、客户端证书、私钥或服务端 CA 中任一环境变量，就完全使用环境变量。否则从此文件读取 `address`、`token_file`，HTTPS 还要填 `client_cert_file`、`client_key_file`、`server_ca_file`。文件路径写绝对路径，令牌文件只写一行。配置和凭据仅限本人读取。

SDK 的 `metric_client::console::Console::new(client, token)` 复用连接。`session()` 请求 `GET /v1/assets/session`。`published(after)` 和 `describe(name)` 分别请求 `GET /v1/assets/published?after=名称` 和 `GET /v1/assets/published/{name}`。`execute(&id, Query::Sql(sql))` 请求 `POST /v1/assets/sql/{id}`，正文形如 `{"sql":"SELECT region, warehouse FROM inventory_metrics GROUP BY region, warehouse"}`。此例需要部署者给当前身份开启 `managed.execute`、`managed.sql` 和 `managed.dynamic_sql`。临时查询的响应省略 `query_name`。两种请求共享 UUID、状态和取消接口。

会话的 `sql` 字段只表示可以提交临时查询。默认按固定计划核验。开启[动态执行许可](../specs/047b-dynamic-sql-policy/spec.md)后可以组合当前发布中的维度和度量，服务端仍拒绝超出能力范围的计划。请求体里传 `dynamic_sql` 会返回 400。

```sh
export METRIC_CATALOG_ADDR=127.0.0.1:8080
base="http://$METRIC_CATALOG_ADDR"
bin/metric compile --request examples/request.json
curl -fsS "$base/healthz"
curl -fsS "$base/readyz"
curl -fsS -H 'Content-Type: application/json' --data-binary @examples/request.json "$base/v1/compile" |
  jq -e '.output_schema == [{"name":"total","type":"int64","nullable":true}]'
```

编译请求由 `input_dialect`、`semantic_profile`、`metric_view`、`catalog` 和 `query` 组成。使用包内样例的方言和 profile，`metric_view.definition` 为 YAML 原文，`catalog.tables` 提供有序列。业务代码应读取 `output_schema`，不要解析 `logical_plan.text`。编译不会查询 Doris，编译成功后仍须通过独立的执行许可检查。

### 统一目录发现

受管格式 5 使用[独立的对象授权](operations.md#配置统一目录发现)。在控制台逐条输入以下语句，或用 `bin/metric -c 'SHOW OBJECTS LIMIT 10' --format json`。`\d` 仍列出可执行发布。目录读取不申请查询编号，也不会改变 `\status` 的目标。

```sql
SHOW CATALOGS;
SHOW SCHEMAS IN local;
SHOW OBJECTS IN local.default LIMIT 10;
SHOW TABLES;
SHOW METRIC VIEWS;
DESCRIBE inventory_metrics;
DESCRIBE local.default.inventory_snapshots VERSION 1;
```

`SHOW CATALOGS` 和 `SHOW SCHEMAS` 每次最多返回 4096 个名称，响应上限 256 KiB，超限时请求失败。对象列表包含 `objects` 和 `next_cursor`。游标非空时，在原语句分号前加 `AFTER`、空格和游标值。保持同一身份、Catalog、Schema 与筛选条件。每个身份保留最近 128 个游标，五分钟过期。服务重启或游标失效后从第一页重新读取。分页期间目录可能发生变化。

`DESCRIBE` 也可直接使用 `object_id`。表按最新登记显示，模型按有效发布显示。持有历史权限时默认显示最新保存版本，可指定版本号。详情仅含摘要和 `fields`，没有定义、登记 SQL 和物理路径。旧版本或未授权对象返回 `NOT_FOUND`，无枚举授权时 `SHOW` 返回 `FORBIDDEN`。

SDK 调用 `metric_client::console::Console::discover`，传入 `Discovery` 枚举，返回 `DirectoryResult`。HTTP 使用 Bearer 令牌，GET 路径和参数见 [055 接口合同](../specs/055-unified-discovery/spec.md#接口)。

### 切换目录和 Schema

每个控制台从 `local.default` 开始。按[运维手册](operations.md#配置业务命名空间)添加 `prod.east.metrics` 后，可在同一个终端逐条执行以下语句。

```sql
SHOW CATALOGS;
USE CATALOG prod;
SHOW SCHEMAS;
USE SCHEMA east;
SHOW METRIC VIEWS;
DESCRIBE metrics;
SELECT region FROM metrics GROUP BY region;
```

切换 Catalog 后须重新选 Schema，切换失败保留原上下文。`USE` 需要可枚举的对象。只获执行权的身份可以直接用全名。`-c` 和 `-f` 每次启动新会话，脚本可用 `bin/metric -c 'SELECT region FROM prod.east.metrics GROUP BY region'`。表不能直接查询。查询仍受 Doris 计划许可限制。`\d`、`\run` 与模型维护命令继续用存储名。

先升级服务端再升级 CLI。SDK 在 `Console` 实例内用 `use_catalog`、`use_schema` 保存已验证的默认值。`Query::ScopedSql` 和新版控制台提交 `POST /v2/assets/sql/{id}`，示例正文为 `{"namespace":{"catalog":"prod","schema":"east"},"sql":"SELECT region FROM metrics GROUP BY region"}`。服务端逐次解析，未保存 HTTP 会话状态。`east.metrics` 只依赖 Catalog，完整三段名可传空的 `namespace` 对象。旧 `Query::Sql` 和 v1 接口仅接受短名。响应 `model` 是存储名，查询状态与取消继续走原有接口。

### 固定已登记表的版本

创建、保存或检查模型时，`sources` 可以用表 UUID 和正整数版本。示例为 `{"id":"daffbeef-1234-4567-89ab-012345678901","version":1,"relation":"prod.east.fact"}`。将 ID 换成实际授权的表。`relation` 可省略，此时 YAML 的 `source` 使用原登记短名。填入三段名时，YAML 使用相同的全名，例如 `source: SELECT d.qty FROM prod.east.fact AS d`。保存时校验名称和 UUID 是否一致，并固定有序列合同。后续刷新表或删除别名不影响已保存版本的离线编译。未支持的列类型会阻止保存。新增引用不自动创建执行绑定。

### 查看表变更的影响

表刷新出新版本后，用 `bin/metric catalog dependents sales --version 1 --compare 2` 查看两版差异和受影响的模型，可加 `--model 名称` 只看一个模型。目标可用表 UUID、短名或三段全名。省略 `--version` 时取最新登记版本，省略 `--compare` 时只列依赖和各模型到达的列。HTTP 为 `GET /v1/catalog/objects/{target}/dependents`，参数 `version`、`compare`、`model` 各至多一次。SDK 为 `CatalogRequest::Dependents`。

响应的 `changes` 逐列给出 `added`、`removed`、`changed`。`dependents` 逐个模型版本给出 `publications`（`current`、`superseded`、`revoked`）、`columns`、`verdict`（`review` 或 `breaking`）、`reasons` 和 `affected` 路径。只列出调用者可读定义的模型，空列表不代表没有依赖。判定覆盖模型定义和登记查询，不含临时 SQL，`review` 也不代表旧发布仍可执行。授权、错误码和字段含义见 [058 接口合同](../specs/058-schema-evolution/spec.md#接口)。

### 同步和查看外部目录

部署方登记了 [Gravitino](operations.md#可选接入-gravitino060) 或 [Unity Catalog](operations.md#可选接入-unity-catalog061) 实例后，有 `managed.sync` 的操作者可以把外部目录的表描述只读同步到本地索引，有 `managed.external` 的身份可以读取同步结果。外部描述只用于查看：不能在模型里引用，不参与发布和查询，也不代表调用者在外部目录里有权限。

```sh
bin/metric catalog sync start lake --key sync-20261218   # 返回作业号，不等待完成
bin/metric catalog sync status lake --run <作业号>        # 轮询到 state 不再是 running
bin/metric catalog sync status lake                      # 实例状态、最近一次作业、失败类别计数
bin/metric catalog external lake --limit 50              # 已同步且可见的表及字段
bin/metric catalog sync events lake                      # 脱敏审计，需 managed.audit
bin/metric catalog sync cancel lake <作业号>
```

`sync start` 每次用新的 `--key`。作业结束后用同一个键重放会返回原作业，不重跑；作业还在运行时重放返回 `CONFLICT`，此时用作业号轮询，丢了作业号可从 `sync status lake` 的 `running.id` 取回。只有发起者能查看和取消自己的作业。

`external` 按引用号分页：响应里的 `next` 不为空时，用 `--after <next>` 读下一页，并带上首页返回的 `--snapshot`。翻页期间同步提交了新结果会返回 `CONFLICT`，从头重读即可。每个对象给出 `namespace`（目录、Schema）、`name`、`kind`、`fields`（名称、类型文本、可空、位置）和 `unknown`。实例状态 `state` 为 `fresh`、`stale`、`expired`、`never_synced` 或 `untrusted`；实例不可信、对象被隔离或在外部被撤权时，对应描述不出现，响应不说明原因。字段类型是 Gravitino 报告的类型文本，[不能当作 Doris 列类型使用](../specs/060-gravitino-integration/spec.md#实测依据)。

Unity Catalog 实例的对象还可能带这些键，没有值时不出现：`id`（远端的 `table_id`）、`version`（远端更新时间的文本）、`definition`（视图的 SQL 或 Metric View 的 YAML 原文）、`dependencies`（依赖对象的路径数组）和 `partial`（同步账号只有浏览权限，定义与依赖未知）。`kind` 为 `table`、`view` 或 `metric_view`。外部 Metric View 的定义只供查看，不经本地校验，也不能直接发布；要使用它，请按[准备模型与发布](#2-准备模型与发布)另行提交本地模型。

HTTP 路径为 `/v1/catalog/external/{instance}`（状态）、`…/sync`（`POST`，必须带 `Idempotency-Key`，无正文，返回 202）、`…/sync/{run}`（`GET`、`DELETE`）、`…/events` 和 `…/objects`，只在受管模式提供。SDK 为 `CatalogRequest::External`。授权、参数范围和错误码见 [060 接口合同](../specs/060-gravitino-integration/spec.md#目录层与产品入口)。

### 远程接入

Compose 默认只在既有隔离网络提供 `https://metric-api:8443`。以下示例假定调用方能在该网络中解析并访问服务。独立工作站需使用部署方提供的可路由地址和匹配的证书，宿主机的 `localhost` 默认没有映射。客户端运行无需 Docker。

从部署方领取专属于调用方的客户端证书链、私钥和服务端 CA 公钥证书。只读挂载 PEM 文件，限制私钥读取权限。使用证书 SAN 覆盖的主机名和显式非零端口，地址末尾不加 `/`。SDK 只信任指定的 CA，拒绝代理、重定向和明文降级。

```sh
export METRIC_CATALOG_ADDR=https://metric-api:8443
export METRIC_CLIENT_CERT_FILE=/run/secrets/client-chain.pem
export METRIC_CLIENT_KEY_FILE=/run/secrets/client-key.pem
export METRIC_SERVER_CA_FILE=/run/secrets/server-ca.pem
base="$METRIC_CATALOG_ADDR"
bin/metric compile --request examples/request.json
curl --noproxy '*' --cacert "$METRIC_SERVER_CA_FILE" --cert "$METRIC_CLIENT_CERT_FILE" \
  --key "$METRIC_CLIENT_KEY_FILE" -fsS "$base/readyz"
```

远程执行下文 curl 示例时同样附加证书选项。所有路由都要求双向 TLS 1.3。客户端证书允许探活和编译。查询、目录、审计和 DDL 还需相应的 Bearer 令牌。不要把令牌、私钥内容或完整环境写入日志。回到本机 HTTP 时，清除三个 TLS 变量并改回 `127.0.0.1:8080`。

Rust 调用方用 `Client::https(origin, cert, key, ca)` 构造客户端，后三项为 `&Path`。证书文件在构造时读取，轮换后重建客户端。握手失败时检查双方时钟、签发链、证书用途和 SAN。收到 HTTP 401 或 403 时核对业务令牌与授权。

### 独立查询

如果部署的是 `--enable-query`，客户端使用 `METRIC_QUERY_TOKEN`。以下命令使用运维手册的三行库存明细和 `base` 地址。令牌持有者共享查询和取消权限。后续目录操作适用于受管模式。

```sh
id=$(python3 -c 'import uuid; print(uuid.uuid4())')
printf 'Authorization: Bearer %s\n' "$METRIC_QUERY_TOKEN" |
  curl --noproxy '*' -sS --fail-with-body -H @- -H 'Content-Type: application/json' \
    --data-binary @examples/inventory_snapshots.json "$base/v1/query/local/$id" |
  jq -e --arg id "$id" '.query_id == $id and .rows == [["1","12","12.60"]]'
```

## 2. 准备模型与发布

使用运维手册中的 `author` 身份，由调用环境注入 `METRIC_CATALOG_TOKEN`。`model`、`ddl`、`audit` 通过 `METRIC_CATALOG_ADDR` 访问服务。创建、保存、发布、回滚和写入型 DDL 提供 `--key`，HTTP 对应 `Idempotency-Key`，1—64 位 ASCII 字母数字、下划线或连字符。以下仅用于独立空目录和演示数据。

```sh
set -o pipefail
draft=$(jq -c '{name:.metric_view.name,expected_head:0,definition:.metric_view.definition,
  sources:[{id:"stock",version:1}],queries:[{name:"regional",sql:.query}]}' examples/inventory_snapshots.json)
printf '%s\n' "$draft" | bin/metric model create --request - --key stock-new
bin/metric model show inventory_metrics 1
bin/metric model lineage inventory_metrics 1
printf '%s\n' '{"revision":1,"expected_publication":0,"expected_binding_version":7}' |
  bin/metric model publish inventory_metrics --request - --key stock-release-1
bin/metric model history inventory_metrics
```

`revision` 是不可变定义版本。`expected_head` 表示最近保存的版本，创建时为 0。`publication` 是发布序号，记录特定定义与 `binding_version` 的组合。保存不会切换流量。`expected_publication` 是调用方认定的当前发布号，首发为 0。发布时需指定部署侧最高绑定号并通过预检。固定发布不会冻结 Doris 明细数据。

## 3. 执行和读取结果

切换为 `client` 身份，向该客户端进程单独注入其 `METRIC_CATALOG_TOKEN`。每次提交前生成并保存新的规范小写 UUID v4。以下示例通过 stdin 传入认证头，JSON 正文用 `--data-binary` 发送。HTTP 调用方须分别检查传输错误、状态码和响应体。示例的 `--fail-with-body` 要求 curl 7.76+。

```sh
id=$(python3 -c 'import uuid; print(uuid.uuid4())')
url="$base/v1/assets/queries/$id"
auth() { printf 'Authorization: Bearer %s\n' "$METRIC_CATALOG_TOKEN"; }
auth | curl --noproxy '*' -sS --fail-with-body -H @- -H 'Content-Type: application/json' \
  --data-binary '{"model":"inventory_metrics","query_name":"regional","publication":1}' "$url"
bin/metric model status "$id"
```

省略 `publication` 则在准入时固定当前发布。指定非当前发布还要有 `managed.historical`，已撤销或因回滚撤下的发布仍会被拒绝。CLI 发起另一笔请求的等价写法如下。

```sh
printf '%s\n' '{"model":"inventory_metrics","query_name":"regional"}' |
  bin/metric model query --request - --id "$(python3 -c 'import uuid; print(uuid.uuid4())')"
```

成功 HTTP 200。三行演示明细对应的响应如下，实际 `query_id` 与请求一致。

```json
{
  "query_id":"b8057870-914d-4aba-af1a-2ebef72f0086",
  "model":"inventory_metrics","query_name":"regional",
  "publication":1,"revision":1,"binding_version":7,
  "schema":[
    {"name":"region","type":"int64","nullable":true},
    {"name":"units","type":"int64","nullable":true},
    {"name":"amount","type":"decimal(22,2)","nullable":true}
  ],
  "rows":[["1","12","12.60"]]
}
```

按 `schema` 的列位置读取行。数字均为字符串，整数用精确整数解析，金额按声明的精度与小数位解析，避免经浮点转换。日期采用 `YYYY-MM-DD`。区分 JSON `null`、`"0"` 和没有行的 `[]`。结果一次返回，超出行数、字节或编码预算会整笔失败。查询状态不保存可下载的结果行。

## 4. 修改、校验和回滚

回到作者会话。以下在版本 1 上新增一个已许可的闰日截止查询。`check` 成功退出说明报告已生成，自动化还要读取 `verdict`。`compatible` 可继续，`review` 需人工复核后在发布请求中明确 `reviewed:true`，`breaking` 阻止普通发布。校验基线为最新保存版本，发布预检另与当前发布比较。

```sh
next=$(printf '%s\n' "$draft" | jq -c '.expected_head=1 |
  .queries += [{name:"leap",sql:(.queries[0].sql | sub("2024-03-03";"2024-03-01"))}]')
printf '%s\n' "$next" | bin/metric model check inventory_metrics --request - |
  jq -e '.baseline == 1 and .verdict == "compatible"'
printf '%s\n' "$next" | bin/metric model save inventory_metrics --request - --key stock-save-2
printf '%s\n' '{"revision":2,"expected_publication":1,"expected_binding_version":7}' |
  bin/metric model publish inventory_metrics --request - --key stock-release-2
```

用客户端查询 `leap`，三行演示明细应得 `[["1","8","8.70"]]`。需要恢复首发口径时，作者执行以下命令。回滚会新增发布 3，指向版本 1，`removed_queries` 含 `leap`。已准入任务按原发布结束。

```sh
printf '%s\n' '{"publication":1,"expected_publication":2,"reason":"incident"}' |
  bin/metric model rollback inventory_metrics --request - --key stock-rollback-3
```

## 5. 受管 API 速查

所有路径相对 `/v1/assets`，要求唯一的 `Authorization: Bearer <token>`。模型名采用小写单段标识符。创建、保存、发布和回滚返回 201。仅操作者本人可查状态，控制他人任务需独立权限。

| HTTP | CLI | 必要信息 |
|---|---|---|
| `GET /models?after=名称` | `model list [--after 名称]` | 最多 100 条，用最后的名称继续 |
| `POST /models` | `model create` | 定义、逻辑来源版本、登记查询和 `expected_head` |
| `POST /models/{name}/revisions` | `model save` | 同创建，必须对齐最新保存版本 |
| `GET /models/{name}/revisions/{revision}` | `model show` | 校验后返回不可变快照 |
| `GET /models/{name}/revisions/{revision}/lineage` | `model lineage` | 依赖图和固定上游 |
| `POST /models/{name}/check` | `model check` | 采用保存请求结构，无写入 |
| `POST` 或 `GET /models/{name}/publications` | `model publish` 或 `model history` | 预检发布或读取最近 100 个发布 |
| `POST /models/{name}/rollback` | `model rollback` | 目标发布、当前发布和原因代码 |
| `POST /models/{name}/revoke` | `model revoke` | `{"publication":1,"reason":"incident"}`，永久停用指定发布 |
| `POST`、`GET`、`DELETE /queries/{id}` | `model query`、`status`、`cancel` | 同一 ID 提交、查状态、申请取消 |
| `POST /queries/{id}/recover` | `model recover` | 仅处理运维已核实的启动遗留任务 |
| `GET /audit` | `audit list` | 本工作区脱敏事件，受管工作区另有 `runtime` |
| `POST /ddl` | `ddl --request -` | 单条目录语句，写入须带幂等键 |

例如 `{"statement":"SHOW CREATE VIEW inventory_metrics","revision":1}` 返回 `statement`、`sources`、`queries`、`revision` 和 `retired`。取前三项加 `expected_head:0` 可在具备同来源合同的空目录重建。创建语法为 `CREATE VIEW inventory_metrics WITH METRICS LANGUAGE YAML AS $tag$…$tag$`，替换用 `CREATE OR REPLACE VIEW` 和正的 `expected_head`。`DROP VIEW inventory_metrics` 配合 `expected_head` 和 `managed.retire` 只追加退役记录，名称保留。DDL 不会发往 Doris。

## 6. 失败、取消与重试

- 写入响应丢失时，使用原身份、操作、幂等键和相同请求重试。`409 CONFLICT` 时重读版本与发布，合并后再用新键提交。
- 执行 ID 用于关联，重复提交同一已准入 ID 返回 409。超时或断连后先查 `GET /queries/{id}`，不要自动重放。404 还可能表示权限不足或请求尚未准入。状态有 `admitted`、`running`、`cancelling`、`success`、`failed`、`cancelled`、`pending_review`、`reviewed`。
- 取消可调用 `bin/metric model cancel "$id"`。202 表示已受理。继续查状态，`cancelled` 表示取消完成。未确认、待核查或终态写入失败时联系运维。
- 目录失败读取 `error.code`。400/413/415 检查 JSON、大小和媒体类型，401/403/404 检查凭据与可见范围，422 检查模型、许可、变更和绑定，502/503/504 分别检查后端、服务容量与超时。受管查询的读取器行数或字节超限返回 413 `RESOURCE_LIMIT`，CLI 按 4xx 退出 2，不归入 502；查询成功响应体超过 256 KiB 同样返回 413 `RESOURCE_LIMIT`。`INVALID_DDL` 附零基字节 `offset`，`RETIREMENT_BLOCKED` 附 `publication`、`dependency`、`query` 中命中的类别。错误无部分结果。
- 独立查询使用 `METRIC_QUERY_TOKEN`，成功只返回 `query_id`、`schema` 和 `rows`，失败另含 `error.stage`。只支持对活动 ID 发 DELETE，没有持久状态查询。受管查询使用目录令牌，目录 CLI 成功写 stdout，调用错误退出 2，系统错误退出 1，失败 JSON 写 stderr。
