# Metric View Rust Backend

Rust 语义层后端提供 HTTP 和 CLI。输入包括 Spark metric view 0.1 结构的 YAML 定义、请求内 catalog 和 PG 风格的消费查询。编译器返回结果列的名称、类型、可空性及 DataFusion 逻辑计划的调试文本。编译路径不扫描数据或持久化模型。可单独启用[模型目录](#模型目录)管理不可变版本。[Doris 查询 CLI](#doris-查询-cli) 和[可选查询 API](#doris-查询-http-api) 可在服务端配置的只读库执行各模型的固定许可计划。

**交付范围**为可信本机或受控网络中的独立后端服务。唯一执行引擎为 Doris，默认许可 11 个模型、52 个固定计划。受管临时查询可按账号开启[动态执行许可](specs/047b-dynamic-sql-policy/spec.md)。运行时核验单 FE、单 BE 的 `doris-4.1.3-rc02-7126cf65d96`、明细表与会话合同。M5 多引擎工作搁置，按实际用户需求再评估。上线前先阅读 [043 验收结论和限制](specs/043-doris-service-acceptance/evidence.md)。

| 任务 | 入口 |
|---|---|
| 第一次从源码部署，用 CLI 查库存 | [单机操作手册](docs/cli-deployment.md)（编译、打包、建库、发布和复测） |
| 部署、配置、备份、升级与故障恢复 | [运维手册](docs/operations.md) · [Compose 模板](deploy/compose.yaml) · [systemd 模板](deploy/metric.service) |
| 接入 HTTP、登记查询、按版本执行与回滚 | [开发集成手册](docs/integration.md) |
| 理解模块和变更边界 | [Rust 代码阅读指引](docs/blog/rust-code-reading-guide.md) · [贡献指南](CONTRIBUTING.md) |
| 核对验收范围 | [产品边界](docs/PROJECT.md) · [验收合同](specs/043-doris-service-acceptance/spec.md) |

## 打开 SQL 控制台

管理员已配置受管服务、连接凭据并发布模型后，在终端运行 `metric`。输入 `\d` 查看可用模型，输入 `\d inventory_metrics` 查看示例，输入 `\run inventory_metrics.regional` 查询地区库存。用 `\status` 查看刚才的任务，`\q` 退出。

有 `managed.execute` 和 `managed.sql` 权限时，可以在提示符后直接输入一条语义 SQL，以分号结束。`FROM` 填已发布的模型名。服务端仍核对 Doris 许可计划。脚本可用 `metric -f report.sql --format json`。首次部署见[从建库到第一张结果表](docs/cli-deployment.md#84-查库存)。

再开启 `managed.dynamic_sql` 后，就能用公开维度查询有哪些地区和仓库。

```sql
SELECT region, warehouse FROM inventory_metrics GROUP BY region, warehouse;
```

受管目录升级到格式 5 并[按对象授权](docs/operations.md#配置统一目录发现)后，输入 `SHOW OBJECTS;` 同时查看物理表和指标模型。用 `DESCRIBE local.default.inventory_snapshots;` 查看字段。脚本可用 `metric -c 'SHOW TABLES' --format json`。详情见[统一目录发现](docs/integration.md#统一目录发现)。

新版 CLI 支持在 `FROM` 中使用已发布模型的短名、`schema.model` 或 `catalog.schema.model`。会话从 `local.default` 开始。管理员[配置业务命名空间](docs/operations.md#配置业务命名空间)后，可用 `USE CATALOG` 和 `USE SCHEMA` [切换查询范围](docs/integration.md#切换目录和-schema)。升级时先更新服务端，再更新 CLI。旧版 v1 SQL 接口继续使用短名。物理表可用于模型定义，不能直接查询。

## 独立服务交付

[M8 交付路线图](docs/plans/2026-12-13-semantic-compile-roadmap.md#m8-容器化交付)从 [044 进程拆分](specs/044-server-client-split/spec.md) 开始。服务端和客户端可分别构建，默认通过回环 HTTP 通信。

[046 远程 API](specs/046-remote-api-tls/spec.md) 使用双向 TLS 1.3。运维配置[服务证书和客户端信任库](docs/operations.md#远程-api)，再用 `metric-server --mtls --bind 私网IP:8443` 启动。调用方配置[客户端证书和服务端信任库](docs/integration.md#远程接入)，将 `METRIC_CATALOG_ADDR` 设为 `https://服务名:8443`。探活与编译也需要客户端证书。查询、目录、DDL 和审计额外检查原有 Bearer 权限。

| 程序 | 构建 | 使用位置 |
|---|---|---|
| `metric-server` | `cargo build --release --locked -p metric-server` | 服务端持有目录和 Doris 配置，直接启动 HTTP |
| `metric` | `cargo build --release --locked -p metric-cli` | 语义开发人员、分析人员和 Agent 用于定义、维护、发布、发现与消费模型 |

`metric-cli` 在进程内调用 Rust SDK `metric-client`，SDK 经 HTTP 或 HTTPS 访问 `metric-server`。在客户端目标平台运行 `python3.14 scripts/package_service.py --client-only`，向自然人和 Agent 分发独立 CLI 包。由 043 升级时，将启动命令 `metric serve` 换成 `metric-server`。`metric compile` 和 `metric query` 需要服务地址，客户端不再离线编译或直连数据库。

[047 容器交付](specs/047-oci-compose/spec.md) 提供 Linux amd64 非 root [服务镜像构建文件](deploy/Dockerfile)和单服务 Compose。按[容器部署说明](docs/operations.md#docker-compose-部署)准备外置 PostgreSQL、Doris、受控网络和七个挂载文件。默认只在该网络内提供 `https://metric-api:8443`。见[重建与镜像回退验收](specs/047-oci-compose/evidence.md)。

**生产验收仍有阻塞。** Linux 容器内已验证 systemd 托管、异常重启、样例备份恢复和百万行查询。严格依赖审查仍有 3 项停维。目标主机、业务峰值、跨日长稳及生产规模恢复尚待验证。复验步骤见[隔离恢复演练](CONTRIBUTING.md#隔离恢复演练)与[运维手册](docs/operations.md)。

在目标平台的干净工作区构建。打包脚本调用 `cargo build --release --locked`，只收录二进制（含格式 5 升级工具 `bin/catalog_upgrade`）、建库和升级 SQL、样例、服务模板、运维与集成手册、构建信息和校验清单。

```sh
archive=$(python3 scripts/package_service.py) || exit 1
release_dir=$(mktemp -d) || exit 1
tar -xzf "$archive" -C "$release_dir" || exit 1
cd "$release_dir" || exit 1
shasum -a 256 -c SHA256SUMS || exit 1
bin/metric-server --version
bin/metric-server --bind 127.0.0.1:8080
```

在同一主机的另一终端进入解包目录，验证客户端编译。

```sh
export METRIC_CATALOG_ADDR=127.0.0.1:8080
bin/metric compile --request examples/request.json
```

默认只启动离线编译和探活。`--enable-query` 开启[独立查询](#doris-查询-http-api)，`--enable-catalog --enable-managed` 开启[受管服务](#发布与固定版本查询)，后者另需 PostgreSQL 目录格式 4 或 5。两者互斥。`/readyz` 只报告编译可用，接流量前须验证实际登记查询和审计状态。Unix 下 SIGINT 或 SIGTERM 会停止监听并等待在途 HTTP 请求。服务管理器仍需设置停机时限。下文源码示例从仓库根目录运行。

[045 数据库配置](specs/045-database-network/spec.md) 默认连接 `127.0.0.1`。在可信隔离网络内，给 `metric-server` 增加 `--allow-private-databases`，可在 `METRIC_CATALOG_CONFIG.database.host`、`METRIC_DORIS_CONFIG.host` 或 `METRIC_MANAGED_CONFIG.bindings[].reader.host` 指定私网 IPv4 或解析到唯一允许 IPv4 的主机名。数据库未启用 TLS，明文 HTTP 仍限回环。密码可通过 `METRIC_CATALOG_PASSWORD_FILE` 与 `METRIC_DORIS_PASSWORD_FILE` 分别挂载，详见[网络、密码与绑定升级](docs/operations.md#数据库网络与密码)。

## 开始

需要 Rustup、Python 3.11+、Git 和 C 构建工具。准备 CMake 和 OpenSSL 3+ 命令行供原生依赖构建和 TLS 测试使用。仓库固定 Rust 1.98.1，Cargo.lock 固定依赖。

```bash
python3 scripts/check.py
cargo run --locked -p metric-server
```

另开终端执行客户端命令。后续 `metric` 示例均沿用此地址，切换服务模式前先停止旧进程。

```bash
export METRIC_CATALOG_ADDR=127.0.0.1:8080
cargo run --locked -p metric-cli -- --help
fixtures=crates/metric-cli/tests/fixtures
cargo run --locked -p metric-cli -- compile --request "$fixtures/request.json"
cargo run --locked -p metric-cli -- compile --request "$fixtures/sql_source.json"
cargo run --locked -p metric-cli -- compile --request "$fixtures/computed_dimension.json"
cargo run --locked -p metric-cli -- compile --request "$fixtures/scalar_dimension.json"
cargo run --locked -p metric-cli -- compile --name sales_metrics \
  --metric-view "$fixtures/metrics.yaml" --catalog "$fixtures/catalog.json" \
  --query - < "$fixtures/query.sql"
```

`--request -` 和 `--query -` 从 stdin 读取。启动服务后，可在仓库根目录的另一个终端提交同一份双表请求。

```bash
curl -sS -H 'Content-Type: application/json' \
  --data-binary @crates/metric-cli/tests/fixtures/sql_source.json \
  http://127.0.0.1:8080/v1/compile
```

`GET /healthz` 报告进程存活。服务启动时编译本地样例，成功后 `GET /readyz` 返回 200 并仅声明 `compile` 能力。

## 模型目录

[038 合同](specs/038-model-catalog/spec.md) 使用独立的本机 PostgreSQL 元数据库。只在新库中由库管理员执行一次 `psql -X -v ON_ERROR_STOP=1 -h 127.0.0.1 -d metric_meta -f crates/metric-catalog/schema.sql`。为独立登录角色 `metric_service` 配置密码并在该库内授权。

```sql
GRANT USAGE ON SCHEMA metric TO metric_service;
GRANT SELECT ON ALL TABLES IN SCHEMA metric TO metric_service;
GRANT INSERT ON metric.revisions, metric.source_versions TO metric_service;
```

用 `cargo build --locked --workspace --bins` 构建。服务端从环境读取 `METRIC_CATALOG_PASSWORD` 与 `METRIC_CATALOG_CONFIG`。下例为配置结构，部署时将 `token` 替换成随机生成的 32—128 位 ASCII 字母数字串。保护配置文件与环境，不将真实凭据写入仓库。

```json
{
  "database": {"port":5432, "user":"metric_service", "dbname":"metric_meta"},
  "sources": [
    {"workspace":"shop", "id":"sales", "version":1,
     "table":{"name":"sales","columns":[{"name":"amount","type":"int64","nullable":true}]}}
  ],
  "identities": [
    {"workspace":"shop","actor":"author","write":true,"sources":["sales"],"token":"<随机令牌>"}
  ]
}
```

启动 `target/debug/metric-server --enable-catalog --bind 127.0.0.1:8080`。客户端只需设置 `METRIC_CATALOG_ADDR=127.0.0.1:8080` 和对应的 `METRIC_CATALOG_TOKEN`。把规格中的写请求保存为 `sales.json`，在客户端运行以下命令。

```sh
target/debug/metric model create --request sales.json --key sales-first
target/debug/metric model list
target/debug/metric model show sales_metrics 1
```

将请求的 `expected_head` 改为 1，修改定义或登记查询，再运行 `target/debug/metric model save sales_metrics --request sales.json --key sales-second`。响应丢失时原样重试并保留键。冲突时先读最新版本再合并。表结构变更使用新的来源版本。保存和读取只做离线验证，不访问 Doris 或授予执行权限。

### 血缘与变更检查

[039 合同](specs/039-lineage-check/spec.md) 使用目录库格式 2。已有 038 库先停止写入并备份，在副本验证后由管理员运行 `psql -X -v ON_ERROR_STOP=1 -h 127.0.0.1 -d metric_meta -f crates/metric-catalog/upgrade-039.sql`。升级会锁表并建立反向查询索引，保留快照与幂等请求。新库执行 `schema.sql` 即可。服务拒绝未升级的库。

在保存第二版之前，用 `expected_head` 为 1 的同一请求运行以下命令。

```sh
target/debug/metric model lineage sales_metrics 1
target/debug/metric model check sales_metrics --request sales.json
```

从 `graph.dependencies["query/total"]` 沿直接依赖查看输出、度量、列和行集。`check` 只读，按 `verdict` 区分 `compatible`、`review` 和 `breaking`。检查成功时 CLI 退出 0，自动化需读取判定。`affected_queries` 列出受影响的旧查询及示例路径，`downstream` 列出固定旧版本的下游，未登记 SQL 的影响未知。`check` 基线为最新保存版本，发布时另对当前发布做检查。

下游可在来源条目内添加 `"upstream":{"model":"sales_metrics","revision":1,"query":"total"}`。该来源的受信列必须与查询输出逐列一致，本例要求 `total int64` 可空。服务校验声明与权限，不搬运查询结果。上游改版后须显式保存新下游版本才能改用新合同。

### 发布与固定版本查询

[040 受管模式](specs/040-managed-publications/spec.md)、[041 服务治理](specs/041-service-governance/spec.md) 和 [042 资产生命周期](specs/042-asset-lifecycle/spec.md) 现在使用格式 4。纯目录保留格式 2。升级前停服，用 `pg_dump -h 127.0.0.1 -Fc -f metric-before.dump metric_meta` 备份并妥善保管。先用 `pg_restore -h 127.0.0.1 --exit-on-error -d metric_copy metric-before.dump` 恢复到已建好的空库，在副本演练升级并核对历史版本及审计。

由管理员按顺序执行尚未完成的步骤。新建格式 2 目录执行全部三条，已初始化 040 的库跳过第一条，041 格式 3 库只执行最后一条。脚本保留原版本、发布、任务和审计。格式 4 要求 `--enable-managed`，旧程序拒绝启动。最后一步若中断，先检查 `SELECT version FROM metric.format`，仍为 3 时可重试。回退时停服，将升级前备份恢复到空库并使用配套旧程序。恢复前另存升级后的数据，旧备份不含升级后的写入。

```sh
psql -X -v ON_ERROR_STOP=1 -h 127.0.0.1 -d metric_meta -f crates/metric-catalog/managed.sql
psql -X -v ON_ERROR_STOP=1 -h 127.0.0.1 -d metric_meta -f crates/metric-catalog/governance.sql
psql -X -v ON_ERROR_STOP=1 -h 127.0.0.1 -d metric_meta -f crates/metric-catalog/upgrade-042.sql
```

在原目录角色上追加以下授权。

```sql
GRANT SELECT, INSERT ON metric.bindings, metric.publications, metric.admissions, metric.completions TO metric_service;
GRANT SELECT, INSERT ON metric.events TO metric_service;
GRANT SELECT ON metric.query_state TO metric_service;
GRANT SELECT, INSERT ON metric.retirements TO metric_service;
```

示例使用[库存模型](crates/metric-doris/src/models/inventory_snapshots.json)。目录 `sources` 中配置 `workspace=shop`、`id=stock`、`version=1`，`table` 取样例 `catalog.tables[0]`。每个身份都要配置 `access`。示例作者具有 `stock` 来源和 `write` 权限，另设 `"access":{"models":["inventory_metrics"],"discover":true,"read":true}` 和 `"managed":{"publish":true,"rollback":true,"execute":true,"historical":true}`。各项默认关闭。仅执行的身份可只设模型清单、`execute` 和来源权限。先准备 028 要求的本机 Doris 明细表、只读账号及 `METRIC_DORIS_PASSWORD`。以下 `METRIC_MANAGED_CONFIG` 示例假定回环端口 9030，保真声明须与实际装载一致。

```json
{
  "workspace":"shop","source":"stock","source_version":1,
  "bindings":[{"version":7,"reader":{
    "model":"inventory_snapshots","port":9030,"table":"stock_detail","grain":true,
    "columns":{"region":true,"warehouse":true,"snapshot_day":true,"approved":true,"quantity":true,"amount":true},
    "max_rows":20,"max_bytes":4096,"timeout_secs":15
  }}]
}
```

运行 `target/debug/metric-server --enable-catalog --enable-managed --bind 127.0.0.1:8080`。客户端配置沿用目录模式。以下命令假定空目录、具备相应权限并已安装 `jq`。

```sh
jq '{name:.metric_view.name,expected_head:0,definition:.metric_view.definition,sources:[{id:"stock",version:1}],queries:[{name:"regional",sql:.query}]}' crates/metric-doris/src/models/inventory_snapshots.json |
  target/debug/metric model create --request - --key inventory-first
echo '{"revision":1,"expected_publication":0,"expected_binding_version":7}' |
  target/debug/metric model publish inventory_metrics --request - --key release-first
target/debug/metric model history inventory_metrics
echo '{"model":"inventory_metrics","query_name":"regional"}' |
  target/debug/metric model query --request -
```

新发布使用绑定列表中的最高版本，旧绑定需保留原非敏感配置。变更物理表、端口、保真声明或读取预算都要换号。查询可另传 `publication`，只接受已登记的查询名。若已发布第二版，恢复首发可运行 `echo '{"publication":1,"expected_publication":2,"reason":"incident"}' | target/debug/metric model rollback inventory_metrics --request - --key restore-first`。这会追加发布 3，已准入的请求继续使用原发布。

### 查询控制和审计

同一目录库只允许一个受管进程。仅绑定所属工作区可以执行。`METRIC_MANAGED_CONFIG` 顶层 `quota` 可设置为 1 或 2，默认 2。提交前生成小写 UUID v4，通过 `metric model query --id "$id" --request …` 指定，在另一终端用 `metric model status "$id"` 查看本人任务，或用 `metric model cancel "$id"` 请求取消。202 只表示已受理，需继续查状态。代取消另需 `managed.cancel_others`。

发生安全事件时，具有 `managed.revoke` 权限的操作员可执行 `echo '{"publication":1,"reason":"incident"}' | metric model revoke inventory_metrics --request -`。撤销永久停用该发布并通知在途任务取消。按当前发布执行不会自动退回旧版。身份配置变更需重启。

具有 `managed.audit` 权限的身份用 `metric audit list` 查看本工作区最近 100 个脱敏事件。受管工作区另返回活动数、配额、阻断、审计故障计数和启动时发现的待核查 ID。终态记录失败或取消未确认会阻断新执行。停服核查后，确保每项未决任务都有具备相应模型、来源和 `managed.recover` 权限的身份，再重启服务。核对后端已停止该任务后，逐项执行 `echo '{"reason":"verified_stopped"}' | metric model recover "$id" --request -` 并复查 `runtime.blocked`。禁止重放业务 SQL 或使用上次进程的会话号取消。

### 目录 DDL 与退役

受管模式下，`metric ddl` 调用 `POST /v1/assets/ddl`。每次提交一条目录语句，写入须提供幂等键。创建与替换共用 `model create` 和 `model save` 的权限、版本检查与幂等记录，发布仍需单独操作。以下示例从独立的空测试目录开始，使用前述库存配置。`$yaml$` 标签须避开正文中出现的相同分隔符。

```sh
jq '{statement:("CREATE VIEW inventory_metrics WITH METRICS LANGUAGE YAML AS $yaml$"+.metric_view.definition+"$yaml$"),expected_head:0,sources:[{id:"stock",version:1}],queries:[{name:"regional",sql:.query}]}' crates/metric-doris/src/models/inventory_snapshots.json |
  target/debug/metric ddl --request - --key inventory-first
echo '{"statement":"SHOW CREATE VIEW inventory_metrics","revision":1}' |
  target/debug/metric ddl --request - |
  jq '{statement:(.statement | sub("^CREATE VIEW";"CREATE OR REPLACE VIEW")),expected_head:.revision,sources,queries:[]}' |
  target/debug/metric ddl --request - --key inventory-second
```

`SHOW CREATE VIEW` 按版本返回可重建的语句、来源、登记查询和当前退役状态。上例替换时清空登记查询。语法错误返回 `INVALID_DDL`，`offset` 从语句第 0 字节起算。目录语句不会发往 Doris。

退役要求目标模型及来源访问权、`access.read`、`write` 和默认关闭的 `managed.retire`。以下命令会永久保留名称，仅在确定要退役的测试目录执行。

```sh
echo '{"statement":"DROP VIEW inventory_metrics","expected_head":2}' |
  target/debug/metric ddl --request - --key inventory-retire
```

若返回 `RETIREMENT_BLOCKED`，按 `error.blockers` 处理。`publication` 要求撤销当前发布，`dependency` 表示仍有未退役下游的保存版本引用目标，`query` 要求等待任务结束或完成核查。退役后模型从列表和变更检查的下游中移除，禁止新增版本、依赖、发布、回滚和执行。授权用户仍可查看历史定义、血缘和审计。

## 选择来源

| YAML `source` | 请求示例 | 成功响应的 `capability_set` |
|---|---|---|
| [表名](specs/001-semantic-compile/spec.md) | [request.json](crates/metric-cli/tests/fixtures/request.json) | `semantic_compile_v1` |
| [受限 SELECT](specs/002-sql-source/spec.md) | [sql_source.json](crates/metric-cli/tests/fixtures/sql_source.json) | `semantic_compile_sql_source_v1` |
| [带来源子查询的 SELECT](specs/021-sql-source-derived-tables/spec.md) | [derived_tables.json](crates/metric-cli/tests/fixtures/derived_tables.json) | `semantic_compile_sql_source_v1` |
| [带非递归 CTE 的 SELECT](specs/022-sql-source-cte/spec.md) | [source_cte.json](crates/metric-cli/tests/fixtures/source_cte.json) | `semantic_compile_sql_source_v1` |
| [合并两个 SELECT](specs/023-sql-source-union/spec.md) | [source_union.json](crates/metric-cli/tests/fixtures/source_union.json) | `semantic_compile_sql_source_v1` |

SQL 来源的每个 SELECT 分支允许显式投影列、别名、WHERE 和一次 INNER 或 LEFT 等值 JOIN。定义中的 filter、维度和聚合参数只能引用投影后的列。消费查询只能访问视图公开的维度和度量，仍不支持 JOIN 或 UNION。

双表示例把 `sales` 左连接到 `customers`，按地区统计收入和订单数。未匹配的订单保留，输出列 `region` 可为空。每个匹配行都会参与后续过滤和聚合，客户编号重复可能导致订单被重复计入。

### 先过滤再关联

`FROM` 和 `JOIN` 都可以引用带别名的子查询。每层只暴露投影后的列名。下面的 `ads` 只暴露 `area` 和 `shown`，外层不能引用 `ads.views`。右侧过滤发生在匹配之前，左侧没有匹配的行仍会保留。

```sql
SELECT sales.group_id AS category, sales.price AS net, ads.shown
FROM (SELECT bucket AS group_id, price FROM items WHERE cost >= 0) AS sales
LEFT JOIN (SELECT region AS area, views AS shown FROM ad_events
           WHERE channel = 2 AND views >= 100) AS ads
  ON ads.area = sales.group_id
```

### 用 CTE 复用明细

在 `source` 顶层用 `WITH` 按顺序命名明细。下面的 `peers` 只保留价格达到 10 的行。`eligible` 在两侧独立展开，左侧仍保留低价行。若同一分组两侧各有两行，关联产生四行，聚合时也会计算四行。

```sql
WITH eligible AS (
  SELECT bucket AS group_id, price AS net FROM items WHERE cost >= 0
), peers AS (
  SELECT group_id, net FROM eligible WHERE net >= 10
)
SELECT base.group_id AS category, base.net AS own_price, peer.net AS peer_price
FROM eligible AS base LEFT JOIN peers AS peer ON base.group_id = peer.group_id
```

最多声明 8 个 CTE。每条路径的子查询与 CTE 引用合计最多 8 层，每层最多投影 128 列。每个定义和主查询的每个分支展开后各限一次 JOIN。暂不支持递归或嵌套 WITH、直接物理表自连接、LATERAL、相关引用和子查询内聚合。

### 合并两个来源

在 `source` 顶层用 `UNION ALL` 保留两个分支的全部明细。各分支可以使用同一批顶层 CTE。列按位置对齐，列数与对应类型须相同，Decimal 的精度和小数位也须一致。定义使用左侧的列名，任一侧可空则该列可空。

```sql
SELECT category, amount FROM current_orders
UNION ALL
SELECT product_group, paid FROM archived_orders
```

`UNION` 和 `UNION DISTINCT` 在聚合前按整行去重，相同位置的 NULL 视为相等。例如两笔订单的分类和金额都相同时，只投影这两列会把它们合并。要保留两笔订单，可使用 `UNION ALL` 或在两侧都投影订单编号。暂不支持连续 UNION、CTE 本体或子查询内的集合操作。

```sh
target/debug/metric compile --request crates/metric-cli/tests/fixtures/derived_tables.json
target/debug/metric compile --request crates/metric-cli/tests/fixtures/source_cte.json
target/debug/metric compile --request crates/metric-cli/tests/fixtures/source_union.json
```

## 定义计算维度

[金额分档请求](crates/metric-cli/tests/fixtures/computed_dimension.json) 在同一双表来源上定义 `amount_band`。消费查询可以用这个公开名称过滤、分组和排序。

```yaml
dimensions:
  - name: amount_band
    expr: |
      CASE WHEN net IS NULL THEN 'unpriced'
           WHEN net >= 10 THEN 'high'
           ELSE 'low' END
```

```sql
SELECT amount_band, MEASURE(revenue) AS revenue, MEASURE(orders) AS orders
FROM sales_metrics GROUP BY amount_band ORDER BY amount_band
```

表名来源也支持[搜索式 CASE](specs/003-computed-dimensions/spec.md)。`WHEN` 使用定义过滤条件的语法，按顺序取首个为真的分支。结果可以是来源列、字符串、整数、布尔值、NULL、标量函数或整数及 Decimal 算术表达式。所有有类型的结果必须同型。省略 ELSE 时没有命中的行返回 NULL，全为裸 NULL 的表达式无法推导类型。

[地区归一化请求](crates/metric-cli/tests/fixtures/scalar_dimension.json) 把地区统一为大写，并将左连接未匹配的订单归到 `UNKNOWN` 组。

```yaml
dimensions:
  - name: region
    expr: COALESCE(UPPER(area), 'UNKNOWN')
```

两类来源均可使用[标量函数维度](specs/004-scalar-dimensions/spec.md)。`UPPER` 和 `LOWER` 接受一个字符串，保留 NULL。`COALESCE` 从至少两个同类型参数中取第一个非 NULL 值。示例的 `region` 为非空 utf8，消费查询可直接使用 `WHERE region <> 'UNKNOWN'`。

[整数分组请求](crates/metric-cli/tests/fixtures/arithmetic_dimension.json) 已过滤负金额。每 10 个金额单位为一组，`0` 至 `9` 进入第 `0` 组，`10` 至 `19` 进入第 `1` 组，缺失金额单独归入 `-1` 组。

```yaml
dimensions:
  - name: bucket
    expr: COALESCE(net / 10, -1)
```

[整数算术维度](specs/005-arithmetic-dimensions/spec.md) 支持括号、一元正负号和 `+ - * / %`。每步使用 int64，除法向零截断，NULL 传递。溢出、除零和模零在求值时报告错误。`compile` 仅生成计划，不检查数据中的异常值。

```sh
target/debug/metric compile --request crates/metric-cli/tests/fixtures/arithmetic_dimension.json
```

### 按业务时区取日期

[时间类型请求](crates/metric-cli/tests/fixtures/temporal_types.json) 用 `date` 声明日历日期，用 `timestamp` 声明精确到微秒的 UTC 时间点。两者都可直接分组、排序和精确去重。按纽约营业日统计事件时，在维度中指定时区。

```yaml
dimensions:
  - name: business_day
    expr: CAST(occurred_at AT TIME ZONE 'America/New_York' AS DATE)
  - name: utc_day
    expr: CAST(occurred_at AS DATE)
```

`2024-03-10T04:59:59.999999Z` 在纽约仍属于 3 月 9 日，再过一微秒进入 3 月 10 日。省略时区时两条记录都属于 UTC 的 3 月 10 日。NULL 时间点的日期仍为 NULL。显式时区限 `UTC` 或可解析的带斜线 IANA 名称。见[时间类型合同](specs/024-temporal-types/spec.md)。

### 按日历周期分组

[时间分桶请求](crates/metric-cli/tests/fixtures/time_grain.json) 用 `DATE_TRUNC` 取日、周、月、季度和年的起点。周从周一开始，自然季度从 1、4、7、10 月的第一天开始。日期列返回 `date`，UTC 时间点返回周期起点零时的 `timestamp`。NULL 输入仍为 NULL。

```yaml
dimensions:
  - name: week_start
    expr: DATE_TRUNC('week', recorded_on)
  - name: local_quarter
    expr: DATE_TRUNC('quarter', CAST(occurred_at AT TIME ZONE 'America/New_York' AS DATE))
measures:
  - name: active_weeks
    expr: COUNT(DISTINCT DATE_TRUNC('week', recorded_on))
```

消费查询使用公开维度名。`2021-01-01` 的 `week_start` 为 `2020-12-28`。按纽约时间计算时，`2024-04-01T03:59:59.999999Z` 仍属于第一季度，再过一微秒进入第二季度。完整规则见[分桶合同](specs/025-time-grain/spec.md)。

### 按业务时间过滤

[时间过滤请求](crates/metric-cli/tests/fixtures/temporal_filter.json) 在来源 WHERE 按记录日期筛选，在定义 filter 和消费 WHERE 分别限定结束和开始时间。使用 `>=` 和 `<` 可以让相邻区间共享端点且不重复计数。

对[纽约营业日模型](crates/metric-cli/tests/fixtures/temporal_types.json)，以下查询与 `WHERE business_day = DATE '2024-03-10'` 选中相同明细。当天进入夏令时，两个当地零点只相隔 23 小时。

```sql
SELECT business_day, MEASURE(instants) AS instants
FROM sales_metrics
WHERE instant >= TIMESTAMPTZ '2024-03-10 00:00:00-05:00'
  AND instant < TIMESTAMPTZ '2024-03-11 00:00:00-04:00'
GROUP BY business_day
```

`TIMESTAMP` 按 UTC 解释，`TIMESTAMPTZ` 要求 `Z` 或显式偏移。两者最多保留六位小数，超出精度会报错。普通字符串不会自动转成时间。定义 filter 和行级 CASE 的 WHEN 可直接使用 `CAST(... AS DATE)` 和 `DATE_TRUNC`，消费查询按公开维度过滤。详见[时间过滤合同](specs/026-temporal-filter/spec.md)。

## 枚举维度值

[纯维度查询](specs/008-dimension-only-query/spec.md) 可列出出现过的地区和金额分组组合。定义仍须包含至少一个度量，查询可以省略 `MEASURE`。在 `GROUP BY` 中显式列出所选的全部公开维度，排序时使用输出名。

```sql
SELECT m.region AS market, m.bucket
FROM sales_metrics AS m
GROUP BY m.bucket, m.region
ORDER BY market, bucket
```

同一组合只出现一次，包括地区为 NULL 的组合。过滤后没有数据时，结果为空。以下命令查看[完整示例](crates/metric-cli/tests/fixtures/dimension_only.json)的编译计划和输出 schema。

```sh
target/debug/metric compile --request crates/metric-cli/tests/fixtures/dimension_only.json
```

## 定义度量

[聚合参数表达式](specs/006-measure-input-expressions/spec.md) 允许在聚合前逐行计算。[完整请求](crates/metric-cli/tests/fixtures/measure_input.json) 复用金额分组，分别计算金额的两倍之和、金额至少为 10 的订单数和按大写归一化后的地区数。

```yaml
measures:
  - name: doubled
    expr: SUM(net * 2)
  - name: large_orders
    expr: COUNT(CASE WHEN net >= 10 THEN net END)
  - name: regions
    expr: COUNT(DISTINCT UPPER(area))
```

```sql
SELECT bucket, MEASURE(doubled) AS doubled, MEASURE(large_orders) AS large_orders,
       MEASURE(regions) AS regions
FROM sales_metrics GROUP BY bucket ORDER BY bucket
```

`SUM` 接受 int64 和固定精度 Decimal，空集或全 NULL 返回 NULL。`COUNT(*)` 计算行数，`COUNT(expr)` 仅计非 NULL 值，`COUNT(DISTINCT expr)` 对非 NULL 结果精确去重。条件计数示例省略 ELSE，未命中的行返回 NULL。如果写成 `ELSE 0`，这些行也会被计入。

```sh
target/debug/metric compile --request crates/metric-cli/tests/fixtures/measure_input.json
```

### 查看金额范围

[整数极值请求](crates/metric-cli/tests/fixtures/typed_aggregates.json) 在同一金额分组中计算最低金额、最高金额、合计和三种计数。定义最小值和最大值时可以直接传入来源列，也可以传入逐行计算的 int64 或 Decimal 表达式。

```yaml
measures:
  - name: lowest
    expr: MIN(net)
  - name: highest
    expr: MAX(net)
```

```sql
SELECT bucket, MEASURE(lowest) AS low, MEASURE(highest) AS high
FROM sales_metrics GROUP BY bucket ORDER BY bucket
```

`MIN` 和 `MAX` 忽略 NULL。组内金额为 5 和 7 时，最低为 5，最高为 7。组内金额全为 NULL 时，两列都返回 NULL。全局空集同样返回两个 NULL，分组空集不返回行。此例中 `net` 为 int64，若要将缺失金额计为 0，可使用 `MIN(COALESCE(net, 0))`。行级 COALESCE 中 Decimal 列不能与整数 0 混用。完整类型约定见 [007 聚合签名](specs/007-typed-aggregates/spec.md)。

```sh
target/debug/metric compile --request crates/metric-cli/tests/fixtures/typed_aggregates.json
```

### 汇总定点金额

[金额示例](crates/metric-cli/tests/fixtures/decimal_semantics.json) 将 `amount` 声明为 `decimal(22,3)`，通过 SQL 来源投影为 `net`。维度 `ROUND(net, 2)` 把每笔金额舍入到分，度量 `SUM(net)` 仍对原始金额求和。若业务要求先逐笔舍入再合计，可定义 `SUM(ROUND(net, 2))`。

| 表达式 | 输出类型 | 输入 1.245 和 1.245 |
|---|---|---|
| `SUM(net)` | `decimal(32,3)` | 2.490 |
| `SUM(ROUND(net, 2))` | `decimal(32,2)` | 2.50 |

中点向远离零的方向舍入，例如 -1.245 得到 -1.25。过滤条件不会隐式舍入，按两位小数的维度过滤时，`cents > 1.005` 返回 `TYPE_ERROR`。标签、聚合精度与溢出规则见 [009 Decimal 合同](specs/009-decimal-semantics/spec.md)。

```sh
target/debug/metric compile --request crates/metric-cli/tests/fixtures/decimal_semantics.json
```

[Decimal 行级加减乘](specs/015-decimal-arithmetic/spec.md) 可用于维度及聚合参数。[折扣示例](crates/metric-cli/tests/fixtures/decimal_arithmetic.json) 按 `ROUND(amount * 0.85, 2)` 分组，用 `SUM(amount * quantity)` 汇总原价金额。`decimal(12,3)` 乘 int64 得 `decimal(31,3)`，SUM 返回 `decimal(38,3)`。加减对齐小数位，乘法保留两侧小数位之和。每步检查溢出，小数位超过 38 在编译时拒绝。

### 计算平均金额

[平均值请求](crates/metric-cli/tests/fixtures/average_measures.json) 按地区计算平均金额、平均件数和有金额的记录数。度量定义使用 `AVG(net)`、`AVG(items)` 和 `COUNT(net)`。消费查询可以去掉地区分组，直接计算所有记录的平均值。

```sql
SELECT MEASURE(mean_amount) AS average_amount,
       MEASURE(mean_items) AS average_items,
       MEASURE(priced) AS priced
FROM sales_metrics
```

例如一个地区有一笔 10.000，另一个地区有三笔 0.000 和一笔 NULL。全局平均金额按四笔非空记录计算，得到 `2.5000000`。全 NULL 或全局空集返回 NULL。

`AVG` 对 int64 返回 `decimal(23,4)`，对 Decimal 在保留整数位的前提下最多增加 4 位小数。结果按最近值舍入，中点远离零。精度上限及错误约定见 [010 平均值合同](specs/010-average-measures/spec.md)。

```sh
target/debug/metric compile --request crates/metric-cli/tests/fixtures/average_measures.json
```

### 计算利润和加权单价

[组合度量请求](crates/metric-cli/tests/fixtures/composite_measures.json) 在同一组内汇总销售额、成本和数量，再计算利润与单价。

```yaml
measures:
  - name: profit
    expr: SUM(price * quantity) - SUM(cost)
  - name: weighted_price
    expr: SUM(price * quantity) / SUM(quantity)
```

```sql
SELECT category, MEASURE(profit) AS profit, MEASURE(weighted_price) AS price
FROM sales_metrics GROUP BY category ORDER BY price DESC
```

第一组销售额 50、数量 3，第二组销售额 35、数量 7。去掉 `category` 和 `GROUP BY` 后，全局加权单价为 `85 / 10 = 8.5000`。数量合计为零时，单价为 NULL。若价格为空的行也应从分母排除，可把分母改为 `SUM(CASE WHEN price IS NOT NULL THEN quantity END)`。各聚合独立处理 NULL，详见 [011 组合合同](specs/011-composite-measures/spec.md)。

```sh
target/debug/metric compile --request crates/metric-cli/tests/fixtures/composite_measures.json
```

### 计算毛利率

[毛利率请求](crates/metric-cli/tests/fixtures/decimal_ratios.json) 使用小数位相同的销售额与成本，按查询粒度计算 `(SUM(amount) - SUM(cost)) / SUM(amount)`。全局毛利率用全局汇总值相除。Decimal 分母的商为可空 `decimal(38,6)`，中点远离零，分母为零时返回 NULL。超过 32 个整数位会在执行时报错。详见 [016 比例合同](specs/016-decimal-ratios/spec.md)。

```sh
target/debug/metric compile --request crates/metric-cli/tests/fixtures/decimal_ratios.json
```

### 聚合后换算与条件计算

[017 聚合后表达式](specs/017-aggregate-scalar-expressions/spec.md) 支持数值常量、ROUND、COALESCE 和搜索式 CASE。每个度量展开后都需包含聚合。

```yaml
measures:
  - name: share
    expr: ROUND(100 * (MAX(amount) / SUM(amount)), 2)
  - name: safe_total
    expr: COALESCE(ROUND(SUM(amount), 2), 0)
  - name: large
    expr: CASE WHEN SUM(amount) >= 2.00 THEN SUM(amount) ELSE NULL END
```

当 `amount` 为 1.005 和 2.005 时，最大一笔占比为 66.61%，先合计再舍入得到 3.01，逐笔舍入后合计得到 3.02。空集下 `safe_total` 返回 0.00，其余两个度量返回 NULL。

```sh
target/debug/metric compile --request crates/metric-cli/tests/fixtures/aggregate_scalars.json
```

### 从收入和成本派生利润与毛利率

在同一模型里用 `MEASURE(name)` 引用其他度量，可以先写业务公式，再声明基础度量。`SUM(cost)` 读取来源列，`MEASURE(cost)` 读取聚合结果。

```yaml
measures:
  - name: margin
    expr: ROUND(MEASURE(profit) / MEASURE(revenue) * 100, 2)
  - name: profit
    expr: MEASURE(revenue) - MEASURE(cost)
  - name: revenue
    expr: SUM(amount)
  - name: cost
    expr: SUM(cost)
```

按类别分组时，每组分别汇总收入和成本。去掉分组后，按全局汇总值重算毛利率。收入为零时毛利率为 NULL。编译器拒绝循环引用，并检查[展开深度和规模](specs/018-derived-measures/spec.md)。

```sh
target/debug/metric compile --request crates/metric-cli/tests/fixtures/derived_measures.json
```

### 用毛利率筛选类别

`WHERE` 先按维度筛选明细，`HAVING` 再按每组的度量结果过滤。下面的查询从毛利率至少为 50% 的类别里选出收入最高的一项。

```sql
SELECT m.category, MEASURE(m.revenue) AS total
FROM sales_metrics AS m
WHERE m.category >= 1
GROUP BY m.category
HAVING MEASURE(m.margin) >= 50.00
ORDER BY total DESC LIMIT 1
```

`margin` 可以只用于筛选。`HAVING` 用 `MEASURE` 引用模型中的度量，`ORDER BY` 用输出名 `total`。毛利率为 NULL 的组不会通过比较，可以用 `MEASURE(margin) IS NULL` 单独查找。详见 [019 过滤合同](specs/019-measure-filtering/spec.md)。

```sh
target/debug/metric compile --request crates/metric-cli/tests/fixtures/measure_filtering.json
```

### 编译电商与广告模型

电商请求按已支付明细计算 GMV、净销售额、支付订单和用户数、客单价、毛利润、毛利率、ARPU 与加权单价。广告请求计算展示量、点击量、CTR、CPC、CPM、转化率、投入产出比与 CPA。两份请求默认查询全局指标。

```sh
target/debug/metric compile --request crates/metric-cli/tests/fixtures/commerce_metrics.json
target/debug/metric compile --request crates/metric-cli/tests/fixtures/advertising_metrics.json
cargo test --workspace --all-features --locked --test doris_execution_parity checks_business_metrics
```

前两条命令输出 schema 和计划。第三条在内存中对照[样本数据](specs/020-business-metric-parity/plan.md)和[指标口径](specs/020-business-metric-parity/decision.md)。例如用户 7 在两个区域下单，按区域统计分别有 2 人和 1 人，全局重新去重得到 2 人。

### 评估后端能力

Rust 调用方可在同一份编译结果上评估不同目标。下面使用历史 Doris 探针的构建号和时区。`request` 为已有的 `CompileRequest`。

```rust
use metric_compiler::backend::{BackendTarget, Engine, Policy};
use metric_compiler::compile;

let compiled = compile(&request)?;
let mut target = BackendTarget::new(Engine::Doris, Policy::RemoteOnly);
target.build = Some("doris-4.1.3-rc02-7126cf65d96".into());
target.time_zone = Some("+00:00".into());
let report = compiled.assess_backend(&target);
```

`report.conclusion` 给出整条查询的判断，`report.details` 列出操作、来源、类型、条件和证据。示例未填数据前提，结论为 `Unverified`。`ProbeOnly` 表示手写探针曾观察到相关行为。即使有改写提示，也需要自动生成 SQL 和执行差分才能确认等价。

评估不连接数据库，不改变 HTTP 或 CLI 的编译响应。数据保真与本地读取前提见 [012 合同](specs/012-backend-capabilities/spec.md)，测试范围见[验收记录](specs/012-backend-capabilities/evidence.md)。

### 生成 Doris SQL

沿用同一份 `compiled` 和 `target`，Rust 调用方可取得用于差分验证的候选。

```rust
let candidate = compiled.emit_doris(&target)?;
assert_eq!(candidate.output_schema, compiled.output_schema());
assert_eq!(candidate.report, report);
```

`candidate.sql` 是单条 SELECT，`candidate.params` 按占位符顺序提供类型化值。使用绑定协议传值，避免直接替换字符串。构建或时区不匹配、已知数据损失、精确去重只能降级为近似等情形返回 `DorisError`。生成成功仍须检查报告中的未验证条件，尤其是除零、溢出、宽累加和定点舍入。见 [013 合同](specs/013-doris-sql-emitter/spec.md)与[本地测试](specs/013-doris-sql-emitter/evidence.md)。

### 在本机验证 Doris 只读执行

[027 只读执行](specs/027-doris-readonly-execution/spec.md) 使用独立的 `metric-doris` 库。测试需要本机 Docker 和已存在的 `apache/doris:all-in-one-4.1.3` 镜像。运行以下命令会启动临时容器，在 `readonly_lab` 装载合成明细，授予临时账号查询权限，结束后删除容器。

```bash
cargo test --locked -p metric-doris --lib -- --include-ignored --nocapture
```

[示例请求](crates/metric-doris/src/items.json) 经编译、参数绑定和只读执行，返回加权单价 `8.5000`、金额合计 `2.006` 和去重人数 `2`。测试还检查分组、空集、写入拒绝、超时、结果预算及错误后的重新查询。见[验收记录](specs/027-doris-readonly-execution/evidence.md)。

027 验证整数与 Decimal 参数及结果，限定回环地址、专用测试库和账号。`metric compile` 经 `POST /v1/compile` 只生成计划，服务端无需连接数据库。

### 独立校验模型

Rust 调用方可用 [037b](specs/037b-model-validation/spec.md) 的 `metric_compiler::validate_model` 校验定义及其引用的 catalog 表，无需提供消费查询。`ModelInput` 借用 `input_dialect`、`semantic_profile`、`metric_view` 和 `catalog`。已有请求可通过 `ModelInput::from(&request)` 传入。

```rust
let model = metric_compiler::validate_model((&request).into())?;
let first = model.compile(&request.query)?;
let next = model.compile("SELECT MEASURE(margin) AS margin FROM sales_metrics")?;
```

示例使用 `crates/metric-cli/tests/fixtures/derived_measures.json`。`ValidatedModel` 只在进程内复用绑定结果，每次编译独立构建只读计划。校验成功不会授权执行。HTTP 与 CLI 的请求格式保持不变。

### Doris 数据源绑定与执行许可

[028](specs/028-doris-execution-policy/spec.md) 将执行权限限定在 `metric-doris` 的 `BoundReader`。部署侧调用 `LocalReader::bind_items` 时提供 `ItemsBinding`，其中 `table` 是 `internal.readonly_lab` 下的物理表名，`grain` 声明是否保留原始明细，`columns` 按逻辑列名声明值是否保真。`false` 表示已损失，缺失表示未知。两种情况都会阻止依赖该信息的查询。部署方需另行核实上游装载过程。

查询侧向 `BoundReader::execute` 传入原 `CompileRequest`。默认 `items` 只接受全局计划、追加 `WHERE category > 100` 的计划和按 `category` 升序分组的加权单价计划。每次执行都用只读连接检查 FE/BE 构建、会话、DUP 表模型和有序列定义。`emit_doris` 生成的候选本身没有执行权限。

[内置清单](crates/metric-doris/src/models/permits.rs) 按 11 个模型列出 52 个许可计划。绑定时校验每组定义，拒绝空清单、重复 ID 和重复逻辑计划。执行时仍逐项比较完整逻辑计划和输出合同。计划 ID 仅供维护与测试定位。

在上述本机 Docker 环境中单独运行绑定、表结构漂移与撤权测试。

```sh
cargo test --workspace --all-features --locked --lib -- executes_bound_queries --ignored --nocapture
```

### Doris 查询 CLI

[029 查询合同](specs/029-doris-query-cli/spec.md) 要求显式选择 `--source local`。`local` 是独立查询的逻辑来源名。服务端配置实际地址，固定数据库 `readonly_lab` 和账号 `metric_reader`。部署方负责进程环境、数据装载、只读权限及密码注入。客户端参数和请求均不能指定数据库连接信息。

以下示例假定本机端口 9030，物理表 `sales_detail` 已按 [014 明细](specs/014-doris-execution-parity/plan.md) 建好，且已核实粒度和各列保真。按实际部署设置端口、表名和声明。`max_bytes` 按 [027](specs/027-doris-readonly-execution/spec.md) 的单元格预算计量，`timeout_secs` 是 Doris 单条语句的查询时限。

```sh
export METRIC_DORIS_CONFIG='{"port":9030,"table":"sales_detail","grain":true,"columns":{"bucket":true,"price":true,"quantity":true,"cost":true,"buyer":true,"amount":true},"max_rows":100,"max_bytes":65536,"timeout_secs":15}'
target/debug/metric-server --enable-query
```

服务端还需注入 `METRIC_DORIS_PASSWORD` 和 `METRIC_QUERY_TOKEN`。在另一终端仅注入同一查询令牌和服务地址。

```sh
export METRIC_CATALOG_ADDR=127.0.0.1:8080
target/debug/metric query --source local --request crates/metric-doris/src/items.json
```

也可用 `--request -` 从 stdin 读取，或沿用 `compile` 的 `--name`、`--metric-view`、`--catalog`、`--query` 分文件形式。成功退出 0，stdout 输出 `query_id`、有序 `schema` 和 `rows`。示例行是 `[["8.5000","2.006","2"]]`。数字按字符串传输，空值为 JSON null。失败只向 stderr 输出关联标识、错误码和阶段。输入及许可错误退出 2，配置、执行或结果错误退出 1。

如需在临时库完整验证，可用本机 Docker 和已有的 `apache/doris:all-in-one-4.1.3` 镜像运行下列测试。测试创建并清理容器，自动准备只读账号，无需设置上面的环境变量。

```sh
cargo test --workspace --all-features --locked --test query -- --include-ignored --test-threads=1 --nocapture
```

### Doris 查询 HTTP API

默认 `metric-server` 只提供编译和探活。独立查询模式需配置服务端只读绑定，另行注入 `METRIC_QUERY_TOKEN`，推荐用 `openssl rand -hex 32` 生成，避免记录到日志。下例仅限可信回环环境。一个令牌代表一个身份，持有者可以查询 `local` 并取消该身份的活动请求。`/readyz` 只检查离线编译。

```sh
target/debug/metric-server --enable-query --bind 127.0.0.1:8080
```

客户端每次生成新的 UUID v4。以下示例要求客户端环境已注入同一令牌。使用标准输入传递认证头，避免将令牌写入 curl 参数。

```sh
id=$(python3 -c 'import uuid; print(uuid.uuid4())')
url="http://127.0.0.1:8080/v1/query/local/$id"
printf 'Authorization: Bearer %s\n' "$METRIC_QUERY_TOKEN" |
  curl -sS -H @- -H 'Content-Type: application/json' --data-binary @crates/metric-doris/src/items.json "$url"
```

提交期间可从另一个终端对同一个 URL 发送带相同认证头的 `DELETE`。202 只表示已受理，原 POST 返回 409 `CANCELLED` 才表示取消完成。两个工作名额独立于编译接口。`timeout_secs` 同时约束整个 HTTP 查询，504 后清理可能仍在进行。若返回 `CANCEL_UNCONFIRMED`，需核查后端会话、控制权限和连接状态，确认清理完成后重启服务。详见 [030 查询合同](specs/030-doris-query-api/spec.md)。

为避免静默截断，CLI 和 HTTP 都要求 Doris 会话保留 `sql_select_limit=9223372036854775807` 与 `default_order_by_limit=-1`。其他设置会返回 `SESSION_FAILED`，应用不会覆盖部署方的行数限制。

### Doris 业务模型

[031](specs/031-doris-business-e2e/spec.md) 在 `METRIC_DORIS_CONFIG` 中增加可选的 `model`。每个进程绑定一张逻辑表，`table` 仍是部署方核验过的物理表。修改配置后需重启 HTTP 服务。业务模型每个绑定最多保留一条空闲连接，复用时重新检查会话和物理表。失败的查询不会自动重试。

| `model` | 已验证请求 |
|---|---|
| `items`（默认） | 028 的三个计划 |
| `order_lines`、`ad_events` | [订单](crates/metric-doris/src/models/commerce_metrics.json)与[广告](crates/metric-doris/src/models/advertising_metrics.json)各六个计划，含分组、空集及溢出 |
| `calendar_events` | [季度过滤](crates/metric-doris/src/models/temporal_filter.json)、闰日、纪元前一微秒及空集，共六个计划 |
| `temporal_events` | [纽约春秋时间区间、业务日和重复小时](crates/test-support/oracle/calendar.rs)，共五个计划 |
| `period_sales` | [纽约业务日 GMV](crates/metric-doris/src/models/period_sales.json)、月度、单日和空集，共四个同比环比计划 |
| `activity_events` | [月初与年初至今](crates/metric-doris/src/models/activity_events.json)、跨年、单日和空集，共四个累计计划 |
| `rolling_events` | [近 7 日与 30 日销售额和活跃用户](crates/metric-doris/src/models/rolling_events.json)，覆盖春秋夏令时、全 NULL 和空集，共四个计划 |
| `store_sales` | [各区域销售额前两名](crates/metric-doris/src/models/store_sales.json)、全部名次、连续排名、全局截断和空集，共五个计划 |
| `store_lines` | [门店占区域销售额比重](crates/metric-doris/src/models/store_lines.json)、单店过滤、全局截断和空集，共四个计划 |
| `inventory_snapshots` | [分区域期末库存与余额](crates/metric-doris/src/models/inventory_snapshots.json)、全局汇总、闰日截止和两种空集，共五个计划 |

以下示例要求 `detail_order_lines` 已按 [020 明细](specs/020-business-metric-parity/plan.md) 装载并核实保真，端口和账号沿用本机查询配置。全局 GMV 为 `46.01`，净销售额为 `29.01`。下列各模型的 `export METRIC_DORIS_CONFIG` 仅在服务端终端执行，随后重启 `target/debug/metric-server --enable-query`。所有 `metric` 命令在客户端终端执行。

```sh
export METRIC_DORIS_CONFIG='{"model":"order_lines","port":9030,"table":"detail_order_lines","grain":true,"columns":{"region":true,"channel":true,"order_id":true,"user_id":true,"paid":true,"unit_price":true,"quantity":true,"discount":true,"refund":true,"line_cost":true},"max_rows":100,"max_bytes":65536,"timeout_secs":15}'
target/debug/metric query --source local --request crates/metric-doris/src/models/commerce_metrics.json
```

时间表要求 `recorded_on` 为 DATE，`occurred_at` 为存放 UTC 微秒的 DATETIME(6)。只有与许可计划匹配的时间边界可执行。日期输出 `YYYY-MM-DD` 计 10 字节。用本机临时容器复验全部业务请求及连接恢复，无需手动配库。

```sh
cargo test --workspace --all-features --locked --test query -- --include-ignored http::business --test-threads=1 --nocapture
```

### GMV 同比与环比

[032](specs/032-period-comparison/spec.md) 支持对单表的一个 Decimal SUM 按日或月比较。下面的消费查询只展示 3 月 1 日，编译器按业务日读取前一天和上一年同期。各期都应用模型中的 `paid = 1`。

```sql
SELECT business_day, MEASURE(gmv) AS gmv,
       PREVIOUS_PERIOD(gmv) AS prior, YEAR_AGO(gmv) AS last_year,
       POP_GROWTH(gmv) AS pop, YOY_GROWTH(gmv) AS yoy
FROM sales_metrics
WHERE business_day = DATE '2024-03-01'
GROUP BY business_day ORDER BY business_day
```

[合成明细](crates/test-support/oracle/period.rs) 的本期、前日和去年同期 GMV 分别为 `20.00`、`15.00` 和 `25.00`。增长率 `0.333333`、`-0.200000` 为小数，基数缺失或为零时返回 NULL。缺日不向前补值，闰日同比取上一年 2 月 28 日。区间使用 `>=` 与 `<`，月粒度端点取月初。

以下完整请求按日展示 2 月 28 日至 3 月 4 日。首条命令仅编译。查询要求服务端已配置凭据，`detail_period_sales` 已装载并核实 `ordered_at DATETIME(6)` 存储 UTC 微秒、`paid BIGINT NOT NULL`、`amount DECIMAL(12,2)`。CLI 和 HTTP 仅放行四个固定计划，含日期常量。

```sh
target/debug/metric compile --request crates/metric-doris/src/models/period_sales.json
export METRIC_DORIS_CONFIG='{"model":"period_sales","port":9030,"table":"detail_period_sales","grain":true,"columns":{"ordered_at":true,"paid":true,"amount":true},"max_rows":100,"max_bytes":65536,"timeout_secs":15}'
target/debug/metric query --source local --request crates/metric-doris/src/models/period_sales.json
```

### 月初至今与年初至今

[033](specs/033-period-to-date/spec.md) 的 `MTD` 和 `YTD` 引用基于 SUM 的度量，按业务日累计至当天。只看闰日的查询仍会从年初读取获准的明细。

```sql
SELECT business_day, MEASURE(gmv) AS daily,
       MTD(gmv) AS month_gmv, YTD(gmv) AS year_gmv,
       MTD(conversion_rate) AS month_rate, YTD(conversion_rate) AS year_rate
FROM activity_metrics
WHERE business_day = DATE '2024-02-29'
GROUP BY business_day ORDER BY business_day
```

[样本](crates/test-support/oracle/to_date.rs) 按纽约业务日合并明细。2 月 29 日的月累计 GMV 为 `30.00`，年累计为 `50.00`。转化率按累计转化数除以累计点击数重算，月累计 `3/10` 得 `0.3000`，年累计 `5/14` 得 `0.3571`。零分母返回 NULL，缺日不补行。

完整请求展示 2 月 1 日至 3 月 3 日。第一条命令只编译。执行查询前需按模板核实本机明细表与凭据，`occurred_at` 按 UTC 微秒存入 DATETIME(6)，`amount` 为可空 DECIMAL(12,2)，其余列为非空 BIGINT。更改日期或输出后需重新验证计划。

```sh
target/debug/metric compile --request crates/metric-doris/src/models/activity_events.json
export METRIC_DORIS_CONFIG='{"model":"activity_events","port":9030,"table":"detail_activity_events","grain":true,"columns":{"occurred_at":true,"approved":true,"amount":true,"converted":true,"click_count":true},"max_rows":100,"max_bytes":65536,"timeout_secs":15}'
target/debug/metric query --source local --request crates/metric-doris/src/models/activity_events.json
```

### 近 7 日与 30 日销售额和活跃用户

[034](specs/034-rolling-window/spec.md) 的 `ROLLING_7D` 和 `ROLLING_30D` 以展示日为最后一天，分别包含此前 6 和 29 个业务日。展示日期可以只选一天，模型过滤仍约束整个窗口。缺日不补行。

```sql
SELECT business_day, MEASURE(gmv) AS daily,
       ROLLING_7D(gmv) AS sales_7d, ROLLING_30D(gmv) AS sales_30d,
       ROLLING_7D(active_users) AS users_7d, ROLLING_30D(active_users) AS users_30d
FROM rolling_metrics
WHERE business_day >= DATE '2024-03-09' AND business_day < DATE '2024-03-13'
GROUP BY business_day ORDER BY business_day
```

[纽约样本](crates/test-support/oracle/rolling.rs) 中，3 月 10 日的近 7 日销售额为 `15.00`。用户 1 在 3 月 4 日和 10 日都有交易，窗口内只计一次，活跃用户共 2 人。近 30 日销售额为 `28.00`，活跃用户共 4 人。

第一条命令仅编译。执行前需配置服务端凭据并核实表中 `occurred_at` 为 UTC 微秒 DATETIME(6)，`approved` 为非空 BIGINT，`amount` 和 `user_id` 分别为可空 DECIMAL(12,2) 和 BIGINT。

```sh
target/debug/metric compile --request crates/metric-doris/src/models/rolling_events.json
export METRIC_DORIS_CONFIG='{"model":"rolling_events","port":9030,"table":"detail_rolling_events","grain":true,"columns":{"occurred_at":true,"approved":true,"amount":true,"user_id":true},"max_rows":100,"max_bytes":65536,"timeout_secs":15}'
target/debug/metric query --source local --request crates/metric-doris/src/models/rolling_events.json
```

### 门店排名与 Top N

[035](specs/035-ranking-top-n/spec.md) 支持按度量排名。以下查询按区域取销售额前两名，第二名有并列时保留全部并列门店。

```sql
SELECT region, store_id, MEASURE(gmv) AS sales,
       RANK() OVER (PARTITION BY region ORDER BY MEASURE(gmv) DESC NULLS LAST) AS place
FROM store_metrics WHERE store_id < 90
GROUP BY region, store_id
QUALIFY place <= 2
ORDER BY region, place
```

在[样本](crates/test-support/oracle/ranking.rs)的区域 1，销售额 `50.00`、`30.00`、`30.00`、`20.00`、NULL 对应 `RANK` 名次为 1、2、2、4、5，`DENSE_RANK` 名次为 1、2、2、3、4。分组后先按 HAVING 筛选，再排名。`QUALIFY` 按排名别名筛选，每个分区分别取前 N 名。外层排序自动追加分组键稳定并列顺序，LIMIT 最后对全部结果截断。

第一条命令只编译。执行前需配置本机凭据并核实 `region`、`store_id` 为可空 BIGINT，`paid` 为非空 BIGINT，`amount` 为可空 DECIMAL(12,2)。

```sh
target/debug/metric compile --request crates/metric-doris/src/models/store_sales.json
export METRIC_DORIS_CONFIG='{"model":"store_sales","port":9030,"table":"detail_store_sales","grain":true,"columns":{"region":true,"store_id":true,"paid":true,"amount":true},"max_rows":100,"max_bytes":65536,"timeout_secs":15}'
target/debug/metric query --source local --request crates/metric-doris/src/models/store_sales.json
```

### 固定粒度与占比

[036](specs/036-fixed-grain-share/spec.md) 的 `FIXED(度量, 维度)` 在指定分组维度重新聚合明细。`SHARE(度量, 维度)` 限直接 Decimal SUM，返回六位小数的占比。分母为零或 NULL 时返回 NULL。单表查询中所有固定粒度表达式共用一个分组维度，还需至少一个更细的分组维度。暂不支持 HAVING 或混用其他高级分析函数。

```sql
SELECT region, store_id, MEASURE(gmv) AS sales,
       FIXED(gmv, region) AS regional_sales, SHARE(gmv, region) AS fraction,
       FIXED(weighted_price, region) AS regional_price,
       FIXED(buyers, region) AS regional_buyers
FROM line_metrics WHERE store_id < 90
GROUP BY region, store_id ORDER BY region, store_id
```

模型过滤和 WHERE 同时约束门店与区域。在[样例明细](crates/test-support/oracle/fixed.rs)中，区域 1 的两家门店销售额为 30 和 60，销量为 2 和 6。区域加权单价为 `90 / 8 = 11.25`，跨店去重后有 3 名买家。追加 `LIMIT 1` 后首店占比仍为 `0.333333`。改用 `WHERE store_id = 11` 后，分母变为 30，占比为 `1.000000`。

第一条命令仅编译。执行查询前需配置服务端凭据并核实明细表。`region` 和 `buyer_id` 为可空 BIGINT，`amount` 为可空 DECIMAL(12,2)，其余列为非空 BIGINT。

```sh
target/debug/metric compile --request crates/metric-doris/src/models/store_lines.json
export METRIC_DORIS_CONFIG='{"model":"store_lines","port":9030,"table":"detail_store_lines","grain":true,"columns":{"region":true,"store_id":true,"paid":true,"amount":true,"units":true,"buyer_id":true},"max_rows":100,"max_bytes":65536,"timeout_secs":15}'
target/debug/metric query --source local --request crates/metric-doris/src/models/store_lines.json
```

### 期末库存与余额

[037](specs/037-semi-additive/spec.md) 的 `CLOSING_SUM(度量, 实体维度, 日期维度)` 先应用模型过滤和 WHERE，再在每个输出分组内分别取各实体最后一个有快照的业务日，汇总当天全部明细。只支持单表、直接 SUM、非空 int64 实体列和日粒度 DATE。末日数值为 NULL 时不回填，区间外不回溯。

```sql
SELECT region, CLOSING_SUM(stock, warehouse, snapshot_day) AS units,
       CLOSING_SUM(balance, warehouse, snapshot_day) AS amount
FROM inventory_metrics
WHERE snapshot_day >= DATE '2024-02-28' AND snapshot_day < DATE '2024-03-03'
GROUP BY region ORDER BY region
```

在[库存样例](crates/test-support/oracle/closing.rs)中，区域 1 的仓库 11 在闰日有两条明细，合计 7 件。仓库 12 在 3 月 1 日有 5 件。区域 1 合计 12 件，余额 `12.60`。第一条命令仅编译。查询前需配置服务端凭据，核实明细表与[模型列定义](crates/metric-doris/src/models/inventory_snapshots.json)一致。

```sh
target/debug/metric compile --request crates/metric-doris/src/models/inventory_snapshots.json
export METRIC_DORIS_CONFIG='{"model":"inventory_snapshots","port":9030,"table":"detail_inventory_snapshots","grain":true,"columns":{"region":true,"warehouse":true,"snapshot_day":true,"approved":true,"quantity":true,"amount":true},"max_rows":100,"max_bytes":65536,"timeout_secs":15}'
target/debug/metric query --source local --request crates/metric-doris/src/models/inventory_snapshots.json
```

### 在本机对照 Doris 与 DataFusion

[014 差分测试](specs/014-doris-execution-parity/spec.md) 需要本机 Docker 和已有镜像 `apache/doris:all-in-one-4.1.3`。请使用本机 Docker 上下文。测试只在临时容器内写入合成商品、订单、广告和时间事件数据，通过回环地址上的随机端口访问，结束后删除容器。常规门禁只执行本地对照。

```bash
cargo test --workspace --all-features --locked --test doris_execution_parity -- --include-ignored --nocapture
```

集成测试始终严格核对适配后的结果和错误。[111 个用例](specs/037a-analysis-regression/evidence.md) 已在固定构建上通过，覆盖行级除零、取余、整数溢出、Decimal 折扣、比例舍入、聚合后条件、派生度量、HAVING、空集、[两套业务模型](specs/020-business-metric-parity/evidence.md)、来源子查询、CTE 重复引用、UNION、微秒精度、夏令时边界、日历分桶、时间过滤、同比环比、月度年度累计、滚动窗口、排名、固定粒度、占比与期末汇总。时间点按 UTC 存入 DATETIME(6)，会话固定为 `+00:00`。生成 SQL 的 `SET_VAR` 设置必须随语句保留，包括严格转换和 Decimal 分母所需的 `enable_decimal256=true`。

51 个用例的 Doris MySQL 协议缺少非空标记，包括 5 个执行成功的固定粒度用例。`candidate.validate_result(&wire_schema, &rows)` 对直接计数列、排名列、直接输出且末参数为非空数字常量的聚合后 COALESCE 和固定粒度内连接左侧直接输出的非空分组键，按绑定位置逐行检查后恢复缺失的逻辑非空约束。意外 NULL 或其他 schema 差异会报错。`DORIS_STRICT_WIRE=1` 额外要求原始协议完全匹配。生产编译仍不连接数据库。

## 验证

`cargo build --release --locked --workspace --bins` 后运行 `python3.14 scripts/benchmark_compile.py --samples 30` 可测 CLI 调用服务和直接 HTTP 编译的延迟。`--server` 可指定服务端，`--reference` 可指定对照客户端。`cli_http` 包含启动和 HTTP 耗时，与[历史离线编译基线](specs/037f-compile-baseline/evidence.md)分开记录。

[001 语义编译](specs/001-semantic-compile/evidence.md)、[002 SQL 来源](specs/002-sql-source/evidence.md)、[003 计算维度](specs/003-computed-dimensions/evidence.md)、[004 标量函数维度](specs/004-scalar-dimensions/evidence.md)、[005 整数算术维度](specs/005-arithmetic-dimensions/evidence.md)、[006 聚合参数表达式](specs/006-measure-input-expressions/evidence.md)、[007 类型化聚合](specs/007-typed-aggregates/evidence.md)、[008 纯维度查询](specs/008-dimension-only-query/evidence.md)、[009 固定精度 Decimal](specs/009-decimal-semantics/evidence.md)、[010 AVG 平均值](specs/010-average-measures/evidence.md) 和 [011 多聚合组合度量](specs/011-composite-measures/evidence.md) 已通过本地验收。依赖选择、语义差异与 3 项传递依赖停维风险见[计算基座记录](specs/001-semantic-compile/dependencies.md)。

[当前范围](docs/PROJECT.md) · [SDD流程](docs/engineering/sdd.md) · [工程验证](docs/engineering/harness.md) · [首个切片](specs/000-harness/spec.md) · [研究与选型](docs/research/2026-12-11-ai-coding-harness.md) · [实际验证证据](specs/000-harness/evidence.md)

CI配置位于.github/workflows；没有推送到远端前，不能将本地通过称为GitHub CI已通过。参考源码def/及虚拟环境不属于工程仓库。
