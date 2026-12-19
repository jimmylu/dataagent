# 模型目录与受管发布

本文说明如何用 PostgreSQL 目录库管理模型的不可变版本、血缘与变更检查、发布与回滚、固定版本查询、查询治理与审计，以及目录 DDL 与退役。示例从仓库根目录运行，假定本机已有 PostgreSQL 和 Doris。生产部署、备份与升级见[运维手册](../operations.md)，HTTP 接口见[集成手册](../integration.md)。对应规格：038—042。

[038 合同](../../specs/038-model-catalog/spec.md) 使用独立的本机 PostgreSQL 元数据库。只在新库中由库管理员执行一次 `psql -X -v ON_ERROR_STOP=1 -h 127.0.0.1 -d metric_meta -f crates/metric-catalog/schema.sql`。为独立登录角色 `metric_service` 配置密码并在该库内授权。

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

[039 合同](../../specs/039-lineage-check/spec.md) 使用目录库格式 2。已有 038 库先停止写入并备份，在副本验证后由管理员运行 `psql -X -v ON_ERROR_STOP=1 -h 127.0.0.1 -d metric_meta -f crates/metric-catalog/upgrade-039.sql`。升级会锁表并建立反向查询索引，保留快照与幂等请求。新库执行 `schema.sql` 即可。服务拒绝未升级的库。

在保存第二版之前，用 `expected_head` 为 1 的同一请求运行以下命令。

```sh
target/debug/metric model lineage sales_metrics 1
target/debug/metric model check sales_metrics --request sales.json
```

从 `graph.dependencies["query/total"]` 沿直接依赖查看输出、度量、列和行集。`check` 只读，按 `verdict` 区分 `compatible`、`review` 和 `breaking`。检查成功时 CLI 退出 0，自动化需读取判定。`affected_queries` 列出受影响的旧查询及示例路径，`downstream` 列出固定旧版本的下游，未登记 SQL 的影响未知。`check` 基线为最新保存版本，发布时另对当前发布做检查。

下游可在来源条目内添加 `"upstream":{"model":"sales_metrics","revision":1,"query":"total"}`。该来源的受信列必须与查询输出逐列一致，本例要求 `total int64` 可空。服务校验声明与权限，不搬运查询结果。上游改版后须显式保存新下游版本才能改用新合同。

### 发布与固定版本查询

[040 受管模式](../../specs/040-managed-publications/spec.md)、[041 服务治理](../../specs/041-service-governance/spec.md) 和 [042 资产生命周期](../../specs/042-asset-lifecycle/spec.md) 把受管库升到格式 4。格式 4 可以继续使用，需要统一目录时再[升级到格式 5](../operations.md#可选升级到格式-5)。纯目录保留格式 2。升级前停服，用 `pg_dump -h 127.0.0.1 -Fc -f metric-before.dump metric_meta` 备份并妥善保管。先用 `pg_restore -h 127.0.0.1 --exit-on-error -d metric_copy metric-before.dump` 恢复到已建好的空库，在副本演练升级并核对历史版本及审计。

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

示例使用[库存模型](../../crates/metric-doris/src/models/inventory_snapshots.json)。目录 `sources` 中配置 `workspace=shop`、`id=stock`、`version=1`，`table` 取样例 `catalog.tables[0]`。每个身份都要配置 `access`。示例作者具有 `stock` 来源和 `write` 权限，另设 `"access":{"models":["inventory_metrics"],"discover":true,"read":true}` 和 `"managed":{"publish":true,"rollback":true,"execute":true,"historical":true}`。各项默认关闭。仅执行的身份可只设模型清单、`execute` 和来源权限。先准备 028 要求的本机 Doris 明细表、只读账号及 `METRIC_DORIS_PASSWORD`。以下 `METRIC_MANAGED_CONFIG` 示例假定回环端口 9030，保真声明须与实际装载一致。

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

## 统一目录（052—063）

格式 5 及之后的目录能力不在上文展开，按下表查阅。

| 能力 | 入口 | 文档 |
|---|---|---|
| 格式 4 升级到格式 5 | `bin/catalog_upgrade --check`、`--apply` | [运维手册](../operations.md#可选升级到格式-5) |
| Doris 表注册 | `metric catalog register` | [运维手册](../operations.md#可选开启-doris-表注册) |
| 统一发现与按对象授权 | `SHOW OBJECTS`、`DESCRIBE` | [运维手册](../operations.md#配置统一目录发现) · [集成手册](../integration.md#统一目录发现) |
| 业务命名空间 | `USE CATALOG`、`USE SCHEMA` | [运维手册](../operations.md#配置业务命名空间) · [集成手册](../integration.md#切换目录和-schema) |
| 模型引用固定表版本 | `sources` 中的表 UUID 与版本 | [集成手册](../integration.md#固定已登记表的版本) |
| 已登记来源的执行许可 | `METRIC_MANAGED_CONFIG` 的 `registered` | [运维手册](../operations.md#动态来源绑定057) |
| 表结构演化的影响 | `metric catalog dependents` | [集成手册](../integration.md#查看表变更的影响) |
| 外部目录只读同步 | `metric catalog sync`、`metric catalog external` | [Gravitino](../operations.md#可选接入-gravitino060) · [Unity Catalog](../operations.md#可选接入-unity-catalog061) · [集成手册](../integration.md#同步和查看外部目录) |
| 外部语义定义的互操作评估 | `metric assess`、`POST /v1/interop/assess` | [支持矩阵](../semantic-interop.md) |
| 目录验收 | `crates/metric-cli/tests/catalog/acceptance/` | [运维手册](../operations.md#9-目录验收063) |

057—063 的规格状态仍为 `draft`，实现按推荐项合并在 `main`，其中待确认项由 owner 评审。
