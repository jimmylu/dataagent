# Metric View 运维手册

客户端通过回环 HTTP 或受控网络中的双向 TLS 访问独立 `metric-server` 服务，数据库可在本机或受控私网内。本手册以受管库存查询为例。下文相对路径从解压目录开始。接口调用见 [开发集成手册](integration.md)。多引擎搁置，当前只支持固定构建、单 FE、单 BE 的 Doris 只读执行。

## 1. 确认部署边界

| 方式 | 启动参数 | 依赖与权限 |
|---|---|---|
| 编译 | `metric-server` | 仅本地编译，不需要数据库 |
| 独立查询 | `metric-server --enable-query` | 一个 Doris 绑定，一个共享令牌，无持久任务历史 |
| 纯目录 | `metric-server --enable-catalog` | PostgreSQL 格式 2，无执行权限 |
| 受管服务 | `metric-server --enable-catalog --enable-managed` | PostgreSQL 格式 4 或 5 和 Doris，一个受管工作区与逻辑来源 |

查询和目录模式互斥。默认 HTTP 仅允许回环，编译和探活无需认证，须隔离同机不可信进程。远程调用使用[双向 TLS](#远程-api)。当前不支持公开互联网部署、跨节点仲裁或多副本故障转移。

### 远程 API

为本服务准备专用的客户端签发 CA。信任该 CA 意味着允许其全部有效客户端证书访问探活和编译。服务端证书的 SAN 必须覆盖调用方使用的 DNS 名或 IP。按用途签发 `serverAuth` 和 `clientAuth`，分别保管两端私钥。服务端只需自己的证书链和私钥，以及客户端 CA 公钥证书。每个 PEM 文件最多 1 MiB，证书链按叶证书在前排列，私钥为未加密 PEM，只读挂载并限制为服务账户可读。不要分发 CA 私钥。

在已配置业务模式的环境中启用。下面的 `0.0.0.0` 仅用于隔离的容器网络。主机部署绑定指定私网 IP，防火墙只放行授权来源。

```sh
export METRIC_SERVER_CERT_FILE=/run/secrets/server-chain.pem
export METRIC_SERVER_KEY_FILE=/run/secrets/server-key.pem
export METRIC_CLIENT_CA_FILE=/run/secrets/client-ca.pem
bin/metric-server --mtls --bind 0.0.0.0:8443 --enable-catalog --enable-managed --allow-private-databases
```

服务只在这个端口提供 TLS 1.3 和 HTTP/1.1。握手限时 5 秒，请求头限时 10 秒，同时最多 128 个连接（含握手）。这是资源限制，业务容量须单独实测。`--allow-private-databases` 仅在数据库需要时添加。API 的 TLS 保护到 `metric-server` 为止。下文 HTTP 探针与 systemd 模板默认走回环，远程部署改用[带客户端证书的探针](integration.md#远程接入)，并在 unit 的启动命令中配置相应参数。

轮换时先为对端加入新 CA，保留旧 CA，摘流重启，再更换叶证书和私钥并重建 SDK 客户端。核对探活、编译、业务请求及错误令牌拒绝后移除旧 CA 并重启。程序没有在线撤销或热加载。私钥泄露时先隔离受影响来源，停止信任相关签发链并轮换有风险的 Bearer 令牌。客户端证书与业务主体未一一绑定。回退到回环时先关闭外部入口，移除 `--mtls` 和两端各自的 TLS 变量，恢复回环地址。残留配置会导致启动或连接失败。

只读查询使用 Doris MySQL 协议、库 `readonly_lab`、用户 `metric_reader`。FE 和 BE 的 `Version` 必须都是 `doris-4.1.3-rc02-7126cf65d96` 且存活。运行时复查 `SHOW FRONTENDS`、`SHOW BACKENDS`、表模型与 `DESC`。核实会话 `sql_select_limit=9223372036854775807`、`default_order_by_limit=-1`。程序配置 UTC、查询超时，禁用物化视图改写和近似去重改写。默认只按固定计划执行。

## 2. 安装与核验

在目标操作系统和 CPU 架构的构建机上运行仓库的 `python3.14 scripts/package_service.py`。Python 3.11+ 即可。此命令执行锁定依赖的 Release 构建，生成 `.artifacts/metric-<系统>-<架构>.tar.gz`。服务运行无需 Python、Cargo 或源码。另经可信渠道保存归档的 SHA-256，并核实 `BUILD.json` 的版本、基线和 `dirty`。生产候选应从已审查的干净提交重新构建，在目标机重新验收。包内清单用于完整性校验，不能代替来源验证。

```sh
mkdir -p "$release_dir" || exit 1
tar -xzf "$archive" -C "$release_dir" || exit 1
cd "$release_dir" || exit 1
sha256sum -c SHA256SUMS || exit 1
cat BUILD.json
bin/metric-server --version
bin/metric --version
```

`release_dir` 指向新建的空版本目录，`archive` 指向核验过的归档。macOS 可用 `shasum -a 256 -c SHA256SUMS`。包内 `bin/catalog_upgrade` 是格式 5 升级工具，见"可选升级到格式 5"；包内 `sql/` 另含 `namespaces.sql`、`discovery.sql`、`external.sql`、`external-cleanup.sql` 四个可选 SQL，由库所有者按需安装，见下文各节。包内还含 `LICENSE` 与 `THIRD_PARTY_LICENSES.md`。旧服务包没有这些文件，需要时改用源码构建。服务启动后按集成手册确认编译结果 `output_schema` 只有可空 `int64` 列 `total`。保留上一版本和配套的非敏感绑定清单。服务账户对程序和 SQL 只有读取、执行所需权限。

业务调用方只分发与平台匹配的 `bin/metric`。从 043 升级时，先摘流停服，再将旧 `bin/metric serve` 改为 `bin/metric-server`，保留回环启动选项并更新 systemd unit。客户端改用 `METRIC_CATALOG_ADDR` 和相应令牌，移除数据库环境变量。回退时同时恢复旧 unit 和程序。两者不能并行托管同一目录。044 没有目录迁移，仍要求数据库与服务使用同一回环网络。

## 3. 准备数据库

### Doris

由 DBA 创建专用账号、限制来源并授权读取已核实的明细表。严禁服务使用管理员凭据。以下 DDL 仅用于空的隔离验收库，单副本测试配置没有高可用保障。生产数据持久性、备份和恢复需单独验收。

```sql
CREATE DATABASE readonly_lab;
CREATE TABLE readonly_lab.stock_detail (
  region BIGINT NULL,
  warehouse BIGINT NOT NULL,
  snapshot_day DATE NULL,
  approved BIGINT NOT NULL,
  quantity BIGINT NULL,
  amount DECIMAL(12,2) NULL
) DUPLICATE KEY(region)
DISTRIBUTED BY HASH(region) BUCKETS 1
PROPERTIES ("replication_num"="1");
INSERT INTO readonly_lab.stock_detail VALUES
  (1,10,'2024-02-28',1,3,3.20),
  (1,10,'2024-03-01',1,7,7.10),
  (1,20,'2024-02-29',1,5,5.50);
```

为实际受限主机身份授予 `SELECT_PRIV`，例如 `GRANT SELECT_PRIV ON readonly_lab.stock_detail TO 'metric_reader'@'127.0.0.1'`。按 Doris 实际识别的客户端来源配置账号。核实只读账号可访问所需元数据并能控制自身连接。禁止为解决预检失败而授予全库管理权限。逐列核实导入没有截断、四舍五入、去重或预聚合。库存要求保留每个仓库最后快照日的所有明细。

### 仅需独立查询时

完成 Doris 准备后，可直接运行单身份服务。由部署环境注入 `METRIC_DORIS_PASSWORD` 与独立的 `METRIC_QUERY_TOKEN`，令牌使用 32—128 位随机 ASCII 字母数字串。下例假定已核实三行样例的明细粒度和列保真。

```sh
export METRIC_DORIS_CONFIG='{"model":"inventory_snapshots","port":9030,"table":"stock_detail","grain":true,"columns":{"region":true,"warehouse":true,"snapshot_day":true,"approved":true,"quantity":true,"amount":true},"max_rows":20,"max_bytes":4096,"timeout_secs":15}'
bin/metric-server --enable-query --bind 127.0.0.1:8080
```

在另一个已注入 `METRIC_QUERY_TOKEN` 的客户端终端核对结果为 `[["1","12","12.60"]]`。

```sh
export METRIC_CATALOG_ADDR=127.0.0.1:8080
bin/metric query --source local --request examples/inventory_snapshots.json
```

按[集成手册](integration.md)验证 HTTP。此模式跳过 PostgreSQL 和受管配置，监控时使用探活、实际查询及进程指标，目录审计接口不可用。切换模式前先停止原进程。

### PostgreSQL

管理员创建专用数据库 `metric_meta`、非所有者登录角色 `metric_service`，配置独立密码及仅限服务来源的 SCRAM 认证。下文管理命令假定在数据库主机执行。启动不会自动建库或升级。先用 `SELECT version FROM metric.format` 确认现状，格式 2 库另查 `SELECT to_regclass('metric.publications')` 判断是否已执行 040。

| 起点 | 停服备份后执行的 SQL |
|---|---|
| 新空库 | `schema.sql` → `managed.sql` → `governance.sql` → `upgrade-042.sql` |
| 038 格式 1 | 先 `upgrade-039.sql` 升至 2 |
| 纯目录格式 2 | 需要受管服务时从 `managed.sql` 开始 |
| 040 已有发布表 | 从 `governance.sql` 开始 |
| 041 格式 3 | 只执行 `upgrade-042.sql` |
| 格式 4 或 5 | 核对权限和历史数据，禁止重跑初始化 |

以下仅适用新空受管库，每次执行都检查退出状态。

```sh
for file in schema managed governance upgrade-042; do
  psql -X -v ON_ERROR_STOP=1 -h 127.0.0.1 -d metric_meta -f "sql/$file.sql" || exit 1
done
```

在目标库内按模式授权。纯目录仅需前三条。

```sql
GRANT USAGE ON SCHEMA metric TO metric_service;
GRANT SELECT ON metric.revisions, metric.source_versions, metric.format TO metric_service;
GRANT INSERT ON metric.revisions, metric.source_versions TO metric_service;
GRANT SELECT, INSERT ON metric.bindings, metric.publications, metric.admissions,
  metric.completions, metric.events, metric.retirements TO metric_service;
GRANT SELECT ON metric.query_state TO metric_service;
```

### 可选升级到格式 5

格式 4 可以继续使用。需要统一登记表、模型、字段和依赖时，再安排升级。先在隔离的格式 4 备份副本演练。工具随服务包交付为 `bin/catalog_upgrade`，SQL 已嵌入工具，勿单独运行 `registry*.sql`。只有源码时用 `cargo build --locked -p metric-catalog --example catalog_upgrade` 构建，产物是 `target/debug/examples/catalog_upgrade`。

1. 记录现有发布、已撤销发布、历史版本和使用各身份可见的模型。排空查询并处理待核查任务，停止服务，备份数据库和配套配置。保留旧程序。确认备份能恢复到空库。
2. 在可通过回环访问该 PostgreSQL 实例的机器上，制作权限为 `0600` 的配置副本 `upgrade.json`。使用原来的 `sources` 和 `identities`。把 `database.host` 改为 `127.0.0.1`，核对端口和库名，把 `database.user` 改为拥有 `metric` 模式和表的角色。用独立的文件 `owner.password` 保存该角色的密码。不要将两个文件放进仓库。
3. 在单独的 shell 中执行。将 `private_dir` 设为这两个文件所在的绝对目录。先核实连接的是演练副本。

```sh
tool=bin/catalog_upgrade
# 只有源码时：cargo build --locked -p metric-catalog --example catalog_upgrade || exit 1; tool=target/debug/examples/catalog_upgrade
export METRIC_CATALOG_CONFIG="$(cat "$private_dir/upgrade.json")"
export METRIC_CATALOG_PASSWORD="$(cat "$private_dir/owner.password")"
"$tool" --check
```

`checked` 表示完整事务已试跑并回滚。`rejected` 表示未通过。检查是否仍有受管服务或未结任务，核对同工作区的逻辑表名是否与模型重名，同一个来源 ID 是否改名，同一个版本的表结构是否改变。逻辑表名必须是单段。遇到快照校验失败应先从可信备份核对，切勿直接改摘要。

4. 检查通过后在同一 shell 执行升级，随后清除管理员凭据。工具会将配置中尚未使用的来源一同登记，不会新增执行绑定。`upgraded` 表示成功，`already upgraded` 表示已经是格式 5，不会重新导入。

```sh
"$tool" --apply
unset METRIC_CATALOG_CONFIG METRIC_CATALOG_PASSWORD
```

5. 用库所有者连接同一个库，核对版本和数量，再给服务账号增加新表权限。

```sql
SELECT version FROM metric.format;
SELECT workspace,kind,count(*) FROM metric.objects GROUP BY workspace,kind;
SELECT (SELECT count(*) FROM metric.object_versions) =
       (SELECT count(*) FROM metric.revisions) + (SELECT count(*) FROM metric.source_versions) AS matched;
GRANT SELECT, INSERT ON metric.catalogs, metric.schemas, metric.objects,
  metric.object_versions, metric.object_fields, metric.dependencies TO metric_service;
```

6. 确认版本为 `5` 且 `matched` 为真。使用原服务账号和新程序启动，先核对第一步的记录，确认已撤销发布仍不可执行，再放开写入。升级前发生错误会回滚。若提交结果不明，先检查 `metric.format`。提交后需要退回旧版本时，在恢复写入前还原配套备份。若已有新增写入，先停写保全增量并对账，直接恢复旧备份会丢失这些记录。

### 可选开启 Doris 表注册

先完成格式 5 升级。用库所有者在解压后的服务包根目录启动连接目录库的 `psql`，执行以下命令；只有源码时把 `sql/discovery.sql` 换成 `crates/metric-catalog/discovery.sql`。安装脚本可重跑，服务启动时只检查表结构。将 `metric_service` 换成实际服务账号。

```sql
\set ON_ERROR_STOP on
\i sql/discovery.sql
GRANT SELECT, INSERT ON metric.table_observations TO metric_service;
```

在 `METRIC_MANAGED_CONFIG` 顶层添加以下 `discovery` 配置，保留原来的执行绑定。按部署填写地址和端口。连接沿用私网地址策略、`metric_reader` 和 `METRIC_DORIS_PASSWORD`。仅为需要采集的表授予 `SELECT_PRIV`。连接别名应固定指向同一个 Doris 集群，迁移到独立集群时使用新别名，防止复用数字 ID。

```json
{"discovery":{"connection":"warehouse","host":"doris","port":9030,
 "paths":[["internal","readonly_lab","sale_detail"]]}}
```

在 `METRIC_CATALOG_CONFIG` 中给受管工作区的维护者增加 `managed.register=true`。该权限覆盖清单中的所有路径，默认关闭。重启后使用该身份执行下列命令。

```sh
metric catalog register --key sales-first --request - <<'JSON'
{"name":["local","default","sales"],"connection":"warehouse",
 "path":["internal","readonly_lab","sale_detail"],"expected_version":0}
JSON
```

返回 `unbound` 表示目录已记录结构，尚无执行许可。`unsupported` 列保留原生类型，不能用于编译。每张表最多采集 512 列，列名、类型及附加信息共限 64 KiB。超时后用相同键和正文重试。需要重新采集时使用新键并把 `expected_version` 换为上一次的 `version`。若出现 `CONFLICT`，先核对幂等键、版本和表是否被重建。同名重建须另用逻辑名登记并重新审核。停用时移除采集配置和授权，保留历史记录。

登记本身不授予执行许可。要让已登记的表参与受管执行，见第 4 节的[动态来源绑定](#动态来源绑定057)。

### 配置统一目录发现

先核对受管目录为格式 5。已有表和模型都能授权，无需开启 Doris 表采集。由管理员在 PostgreSQL 目录库中查出目标工作区的对象 ID。将 `shop` 换成实际工作区。

```sql
SELECT local_name, kind, object_id
FROM metric.objects
WHERE workspace = 'shop'
ORDER BY local_name;
```

在 `METRIC_CATALOG_CONFIG` 的目标身份 `access` 内添加 `objects`，保留原有配置项。下面是一个仅允许列举与描述指定表的 `access` 示例。将 UUID 换为查到的值。

```json
{"objects":[{"id":"daffbeef-1234-4567-89ab-012345678901","discover":true,"describe":true}]}
```

每个 ID 只写一次，使用带连字符的小写形式。`discover` 允许列举，`describe` 允许凭名称或 ID 查看字段，`reference` 允许模型作者引用表的指定版本。三项至少选一项。默认只展示表的最新登记或模型当前有效发布。仅为需要查看草稿和历史的维护者在 `discover` 或 `describe` 上追加 `"history":true`。目录授权不要求 `sources` 中包含执行来源，也不授予业务查询权限。

停服重启后，用目标身份运行 `metric -c 'SHOW OBJECTS'`，再用 `DESCRIBE` 核对字段。仅授予描述时列表会返回 `FORBIDDEN`。撤权时移除对应项并重启，旧游标随进程失效。回退到不支持该字段的版本前移除 `objects`。

### 配置业务命名空间

受管格式 5 自带 `local.default`。如需按部门分别展示同名模型，先备份目录库并停服。用库所有者在解压后的服务包根目录启动 `psql`，连接目标目录库，执行下列操作；只有源码时把 `sql/namespaces.sql` 换成 `crates/metric-catalog/namespaces.sql`。将服务角色、工作区和模型名改为实际值。`namespaces.sql` 可重复安装。

```sql
\set ON_ERROR_STOP on
\i sql/namespaces.sql
GRANT SELECT ON metric.named_objects TO metric_service;
BEGIN;
INSERT INTO metric.catalogs VALUES ('shop','prod') ON CONFLICT DO NOTHING;
INSERT INTO metric.schemas(workspace,catalog_name,schema_name)
VALUES ('shop','prod','east') ON CONFLICT DO NOTHING;
INSERT INTO metric.object_aliases(workspace,catalog_name,schema_name,local_name,object_id)
VALUES ('shop','prod','east','metrics',
  (SELECT object_id FROM metric.objects
   WHERE workspace='shop' AND kind='METRIC_VIEW' AND legacy_key='inventory_metrics'));
COMMIT;
```

确认 `INSERT 0 1` 后重启服务。用有发现权的身份执行 `SHOW OBJECTS IN prod.east;`，核对对象 ID。别名和原名指向同一个对象，共享版本、发布与权限。再次添加同一名称会触发唯一约束。若要在 `prod.west` 使用独立的 `metrics`，先创建另一个有独立存储名和发布记录的模型，再将其 UUID 挂到 `west`。表也可按 UUID 添加别名。别名不能覆盖 `local.default`。服务角色只需读取视图，别名维护由库管理员执行。撤去别名时先核对使用该名称的脚本，删除对应 `object_aliases` 行即可，保留原对象和版本。

模型作者需要引用已登记表时，在该表 UUID 的 `access.objects` 项中添加 `"reference":true`，重启后生效。该权限允许作者在获准维护的模型中使用指定表的编译字段。它独立于列举、描述和执行权限。撤权后该身份也不能读取引用此表的快照。

### 可选安装外部目录同步表（059）

[059](../specs/059-catalog-provider/spec.md) 交付目录层的适配接口与同步引擎，入口和第一个真实适配器由 [060](#可选接入-gravitino060) 提供。安装这些表本身不改变现有行为：没有登记实例时服务不探测这些表，未安装也能照常启动。

先核对目录库为格式 5，备份并停服。用库所有者在解压后的服务包根目录启动 `psql`，连接目标目录库；只有源码时把 `sql/external.sql` 换成 `crates/metric-catalog/external.sql`。脚本可重复执行，已有数据不变；标记版本不是 1 时脚本中止，不会覆盖。

```sql
\set ON_ERROR_STOP on
\i sql/external.sql
GRANT SELECT ON metric.sync_format TO metric_service;
GRANT SELECT, INSERT ON metric.sync_events, metric.sync_blocks TO metric_service;
GRANT SELECT, INSERT, UPDATE ON metric.provider_instances, metric.sync_runs,
    metric.sync_work, metric.external_observations, metric.external_refs TO metric_service;
```

按表授权，不要给服务角色 `DELETE` 或 `TRUNCATE`，也不要依赖安装前的全表授权。缺表、缺列、缺索引、缺标记、标记版本不符或缺任一项权限时，登记实例会返回不可用，补齐后恢复。

操作者需要 `managed.sync` 才能启动、等待和取消同步；查看状态需要 `managed.sync` 或 `managed.audit`，读取脱敏审计需要 `managed.audit`。两项默认关闭，改配置后重启生效。审计只有动作、结果、错误类别和计数，不含对象名、游标或远端报文。

**回退。** 先停止发起新同步，等运行中的作业结束或取消，停用已登记的实例，再从配置中删除 `managed.sync`（旧版本拒绝未知字段，写成 `false` 也不行）。附加表和格式 5 留在库里，旧版本不读取它们。需要撤回数据库权限时对上面三条 `GRANT` 逐条 `REVOKE`。

**清理。** 同步服务停止后，由库所有者执行离线清理，可重复执行；只有源码时把 `sql/external-cleanup.sql` 换成 `crates/metric-catalog/external-cleanup.sql`：

```sql
\set ON_ERROR_STOP on
\i sql/external-cleanup.sql
```

脚本每批最多 500 行、逐批提交，不能放在事务块里，输出每张表的批次与合计。它只处理终态已满 7 天的作业（任务队列、未被选中的暂存观测、未成为提交快照的候选索引、检查点内容）和满 90 天的审计事件。作业行及其幂等键与终态、每个成功作业的最终快照及其指向的观测、全部隔离记录、实例行、运行中的作业都保留。脚本运行期间临时建立并在结束时删除索引 `external_refs_cleanup`；中途中断后重跑即可，重跑会删除残留的索引。已提交的观测历史不随清理回收，占用会随同步次数增长。

### 可选接入 Gravitino（060）

[060](../specs/060-gravitino-integration/spec.md) 把 Apache Gravitino 的一个 Metalake 作为只读外部目录接入：服务只发 `GET`，把表名和字段描述同步到上一节的附加表，供有授权的身份查看。它不写回 Gravitino，不把外部表变成可引用、可发布或可查询的对象。只在 Gravitino `2.0.x`、`jdbc-doris` 目录上实测过，其他版本和目录类型在同步时被拒绝并阻断实例。

前提：目录库为格式 5，已按上一节安装附加表并授权，服务以 `--enable-catalog --enable-managed` 运行。只开 `--enable-catalog` 时给出下面的配置，服务拒绝启动。

通过 `METRIC_PROVIDERS_CONFIG`（或 `METRIC_PROVIDERS_CONFIG_FILE`，文件至多 256 KiB）给出实例：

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

- `scope` 的每一项是 `[目录]` 或 `[目录, Schema]`，至多涉及 16 个目录。只同步范围内的表。
- `credential_ref` 是别名，实际值从 `METRIC_PROVIDER_CREDENTIAL_<别名>` 或其 `_FILE` 读取，必须是完整的 `Authorization` 值（`Basic …` 或 `Bearer …`）。别名转大写并把 `-` 换成 `_`，上例为 `METRIC_PROVIDER_CREDENTIAL_LAKE_READER`。服务不获取或刷新令牌。
- `tls_roots` 的每个别名对应 `METRIC_PROVIDER_ROOT_<别名>_FILE`，其值是 PEM 文件路径（至多 1 MiB）。HTTPS 只信任这些根，要求 TLS 1.3。明文 `http://` 只允许回环地址字面量，也必须给出一个信任根别名和文件。
- 端点主机必须在 `allowed_hosts` 中，地址策略与数据库相同：默认只允许回环，加 `--allow-private-databases` 后允许私网 IPv4 和解析到单一私网地址的名称，公网地址拒绝。地址在启动时解析一次并固定，不走代理，不跟随重定向。
- `generation` 是预期的配置代次。首次登记填 0。之后只要改了端点、Metalake、范围或其他实例字段，就要填 `metric catalog sync status <实例>` 显示的当前 `generation`，登记后代次加一，旧描述立即不可见，直到重新全量同步成功。配置没变时该值被忽略。
- 只轮换凭据内容不会升代。若新旧凭据在外部的权限不同，请同时递增实例的 `revision` 并给出当前代次，强制重新全量。

配置无效、缺凭据或信任根、附加表不可用、代次不符时服务不启动，错误信息不含配置内容。至多 16 个实例。

给操作者授权后重启生效，三项均默认关闭、互相独立：`managed.sync`（启动、查看、取消自己的同步），`managed.audit`（查看状态与脱敏审计），`managed.external`（读取外部描述）。用法见[集成说明](integration.md#同步和查看外部目录)。

**排查。** `metric catalog sync status <实例>` 的 `state` 与 `failures` 给出脱敏的类别，不含远端报文：

| 现象 | 含义与处理 |
|---|---|
| `untrusted`，类别 `auth` 或 `permission_denied` | 凭据被拒、证书校验失败，或服务账号不是 Metalake 成员。全部外部描述不可见。修复凭据或信任根后重新同步 |
| `untrusted`，类别 `unsupported` | 版本不是 `2.0.x`，或范围内的目录不是在用的 `jdbc-doris` |
| 作业 `failed`，类别 `transient` 或 `timeout`，实例 `stale` | Gravitino 或其后端 Doris 不可达。上次成功的结果保留，恢复后重新同步 |
| 个别表不出现 | 服务账号对该表无权，或 Gravitino 无法给出该表详情（实测带 NGRAM_BF 索引的表如此）。只隔离该表 |
| `expired` | 距上次成功全量超过 `stale_after`（默认 24 小时），描述不再展示，重新同步 |

Gravitino 经 `jdbc-doris` 报告的列类型并不可靠：实测 `ARRAY`、`MAP`、`STRUCT` 被报告为 `integer`，`HLL`、`VARIANT`、`IPV4`、`IPV6` 被报告为未知外部类型。外部描述只能用于浏览，登记 Doris 表仍走[表注册](#可选开启-doris-表注册)。

**回退。** 取消运行中的同步，删除 `METRIC_PROVIDERS_CONFIG` 及相关凭据变量，从身份配置中删除 `managed.external` 与 `managed.sync`（旧版本拒绝未知字段），再换回旧版本。已同步的数据留在附加表里，旧版本不读取，可按上一节清理。

### 可选接入 Unity Catalog（061）

[061](../specs/061-unity-catalog-integration/spec.md) 用同一套配置和入口接入 Unity Catalog 的一个元存储：只发 `GET`，同步表、视图和 Metric View 的描述供查看。外部 Metric View 只保存定义原文，不会变成本地模型，也不出现在 `metric model list` 和 `SHOW METRIC VIEWS` 里。只在开源 Unity Catalog `0.8.0` 上实测过；托管版（Databricks）未实测，且公网端点被地址策略拒绝。

前提与上一节相同。在 `METRIC_PROVIDERS_CONFIG` 的 `providers` 里追加实例，可以与 Gravitino 实例并存：

```json
{"workspace":"shop",
 "endpoint":"https://unity.internal:8443",
 "metastore":"f227aa1a-8ac8-4558-b359-5d9cfc8708f3",
 "generation":0,
 "instance":{"id":"uc","kind":"unity","scope":[["lab","sales"]],
   "identity_mode":"stable_id","credential_ref":"uc-reader",
   "tls_roots":["corp-ca"],"allowed_hosts":["unity.internal"]}}
```

与 Gravitino 实例的差别：

- 用 `metastore` 代替 `metalake`，填元存储 ID。以同步账号的令牌请求 `GET <端点>/api/2.1/unity-catalog/metastore_summary` 可查到 `metastore_id`。同步时核对，不一致即阻断实例，避免端点被指到另一个元存储后混入对象。
- `identity_mode` 必须是 `stable_id`：对象按 `table_id` 识别，改名后仍是同一个对象，删表重建是新对象。
- 凭据必须是 `Bearer …`。服务不换取或刷新令牌，令牌过期后同步以 `auth` 失败并阻断实例，需更换令牌后重新同步。请按令牌有效期安排轮换。
- `scope` 的每一项是 `[Catalog]` 或 `[Catalog, Schema]`，名称不能含句点或斜杠。

**同步账号的授权。** 最小授权是范围内 Catalog 的 `USE CATALOG`、Schema 的 `USE SCHEMA` 和 Schema 上的 `READ METADATA`，可读到完整描述（含视图与 Metric View 的定义），不需要 `SELECT`。只给个别表 `SELECT` 时只同步这些表。只有 Catalog 的 `BROWSE` 时能看到全部对象和字段，但定义与依赖未知，对象带 `partial`。账号在范围内的 Catalog 上没有任何授权时，同步以 `permission_denied` 失败并阻断实例。

**排查。** 在上一节的表之外：

| 现象 | 含义与处理 |
|---|---|
| `untrusted`，类别 `unsupported` | 端点上的元存储 ID 与配置的 `metastore` 不一致 |
| `untrusted`，类别 `not_found` | 范围里的 Catalog 不存在 |
| 物化视图、流表不出现 | 只同步 `MANAGED`、`EXTERNAL`、`VIEW`、`METRIC_VIEW`，其余表类型跳过且不计数 |
| 个别对象不出现 | 账号对它无权；或描述无法表达（列信息不完整、定义超过 128 KiB），只隔离该对象 |
| 账号从完整授权降为 `BROWSE` 后对象消失 | 可见内容收缩的对象先进入复核，再同步一次后以 `partial` 出现 |
| Schema 始终同步失败，类别 `malformed` | 一页 50 张表的应答超过 4 MiB，调小实例的 `page_size` |

服务端没有版本接口，无法自动拒绝未实测的版本。升级 Unity Catalog 后请先在测试环境重跑[真实服务核对](../specs/061-unity-catalog-integration/evidence.md)。回退步骤与上一节相同；回到 060 的版本前必须先从配置里删除 `unity` 实例，否则旧版本拒绝启动。

## 4. 配置与托管

通过受保护的进程环境注入，禁用命令追踪和环境转储。密码、Bearer 令牌、原始请求与查询结果不得进入日志。`METRIC_CATALOG_CONFIG` 内含令牌，也须按密钥管理。每个身份使用不同的 32—128 位随机 ASCII 字母数字串，可用 `openssl rand -hex 32` 生成。配置变更及轮换需要停服重启。

以下用 `jq` 从 `examples/inventory_snapshots.json` 的 `catalog.tables[0]` 生成 `METRIC_CATALOG_CONFIG`。先由密钥管理工具注入 `AUTHOR_TOKEN`、`CLIENT_TOKEN`、`OPS_TOKEN`、`METRIC_CATALOG_PASSWORD` 和 `METRIC_DORIS_PASSWORD`。避免把输出打印到终端。

```sh
export METRIC_CATALOG_CONFIG
METRIC_CATALOG_CONFIG=$(jq -ce '{
  database:{port:5432,user:"metric_service",dbname:"metric_meta"},
  sources:[{workspace:"shop",id:"stock",version:1,table:.catalog.tables[0]}],
  identities:[
    {workspace:"shop",actor:"author",token:env.AUTHOR_TOKEN,write:true,sources:["stock"],
     access:{models:["inventory_metrics"],read:true,discover:true},managed:{publish:true,rollback:true}},
    {workspace:"shop",actor:"client",token:env.CLIENT_TOKEN,write:false,sources:["stock"],
     access:{models:["inventory_metrics"]},managed:{execute:true}},
    {workspace:"shop",actor:"ops",token:env.OPS_TOKEN,write:false,sources:["stock"],
     access:{models:["inventory_metrics"]},managed:{audit:true,recover:true,revoke:true,execute:true,cancel_others:true}}
  ]}' examples/inventory_snapshots.json) || exit 1
unset AUTHOR_TOKEN CLIENT_TOKEN OPS_TOKEN
export METRIC_MANAGED_CONFIG='{"workspace":"shop","source":"stock","source_version":1,"quota":2,"bindings":[{"version":7,"reader":{"model":"inventory_snapshots","port":9030,"table":"stock_detail","grain":true,"columns":{"region":true,"warehouse":true,"snapshot_day":true,"approved":true,"quantity":true,"amount":true},"max_rows":20,"max_bytes":4096,"timeout_secs":15}}]}'
bin/metric-server --enable-catalog --enable-managed --bind 127.0.0.1:8080
```

`grain` 和 `columns` 是部署方核验后的声明。按真实环境调整端口和预算。新发布取最高绑定号，主机、物理表、端口、保真声明和预算变更都必须新增绑定号。保留历史绑定以供回滚。逻辑表结构变更另增来源版本，切换前确认历史查询与恢复需求。上例默认禁止退役和历史执行。

**控制台授权**。先升级受管服务，再按账号配置 `managed.sql` 并重启。省略该字段时默认关闭。它与 `managed.execute` 同时生效，允许对授权模型当前发布执行许可范围内的其他计划，可能超过登记查询集合。仅需运行登记名的用户保留 `execute` 即可。`access.discover` 控制列表，`access.read` 控制公开字段和查询文本。回退至 047 前排空任务并删除 `sql` 字段，旧版本会拒绝未知字段。目录格式仍为 4，准入表以 `@sql` 标记临时请求，不保存临时 SQL。

**动态执行许可**。在 047b 及以上服务中，已有 `execute` 和 `sql` 的账号可额外配置 `managed.dynamic_sql=true`。这会允许用户在授权模型的当前发布中自行组合公开维度、度量和过滤条件，包括查询未在登记样例中出现的日期。授权前请复核模型公开字段、行过滤和账号的 `access.models`，特别留意高基数分组的开销。结果行数上限不限制读取的明细行数。编辑配置后重启 API，无需重新发布模型。关闭时移除 `dynamic_sql` 后重启。退回 047a 前也要移除此字段。

### 动态来源绑定（057）

登记只记录表结构，执行许可由部署配置逐项声明。启用前完成独立审批，启用后所有变更都追加绑定号，不就地修改。本节只描述服务实际支持的操作。

**审批与许可边界**。首版许可 `bigint_v1` 只覆盖已核验的只读环境，审批记录由部署方在变更单中留存，服务不代替审批。本切片规格状态仍为 `draft`，流程状态不等于批准。

- 构建与节点：FE 与 BE 各一个，`Version` 均为 `doris-4.1.3-rc02-7126cf65d96` 且存活。
- 库与表：目录 `internal`、库 `readonly_lab`，表模型必须 `DUP`。
- 列：全部 `BIGINT`，出现 date、timestamp、decimal 即拒绝。
- 保真：部署者核实入库前无聚合、覆盖或过滤损失，粒度与每列都显式声明保真。
- 复核记录：`evidence` 写外部复核记录标识，`expires_at` 写有效期（Unix 秒）。

`DUP`、登记记录或模型声明本身不能证明历史无损。禁止运行期并发换表，DDL 前先停止上游提交并排空到 `runtime.active=0`。

许可形状，超出即拒绝：

- 允许：一次扫描、直接列投影、直接分组键或全局聚合、`SUM(列)`、`COUNT(列)`、`COUNT(*)`、精确 `COUNT(DISTINCT 列)`、`LIMIT`，以及不带度量的纯维度分组。聚合参数必须直接引用列。
- 拒绝：模型定义 `filter` 与查询 `WHERE`、计算键、行表达式聚合参数（如 `price * quantity`）、排序、窗口、JOIN、近似去重、本地补偿、未知节点。
- 语义：空集 `SUM` 为 NULL、`COUNT` 为 0；`SUM` 以 `DECIMAL(38,0)` 精确累加后转回 `BIGINT`，溢出按执行错误处理；`LIMIT` 不带排序时不假定固定子集，核对结果按集合比较。

**配置**。在 `METRIC_MANAGED_CONFIG` 顶层增加 `registered`，默认空，最多 32 项，必须已配置 `discovery`。所有项共用 `discovery` 的连接、端口、`metric_reader` 与 `METRIC_DORIS_PASSWORD`，每项单独设置 `max_rows`、`max_bytes` 和 `timeout_secs`。示例不含凭据，UUID、合同与限额按实际填写，`expires_at` 仅为示例值。

```json
{"registered":[{"object_id":"daffbeef-1234-4567-89ab-012345678901","source_version":1,"version":7,
 "contract":{"name":"sales","connection":"warehouse","path":["internal","readonly_lab","sale_detail"],
  "database_id":123,"table_id":456,"model":"DUP",
  "columns":[{"name":"bucket","native_type":"bigint","type":"int64","precision":null,"scale":null,
    "nullable":true,"key":false,"extra":""}]},
 "policy":"bigint_v1","evidence":"review-2026-12-17","expires_at":4102444800,
 "grain":true,"columns":{"bucket":true,"qty":true,"buyer":true},
 "max_rows":100,"max_bytes":65536,"timeout_secs":15}]}
```

`contract` 必须与目录中该对象版本的登记合同逐字段一致。直接复制 `metric catalog register` 返回的 `contract`，不要手工改写。

启动校验，任一不满足即拒绝启动，不做部分启动：

- `policy` 仅接受 `bigint_v1`；`evidence` 去空白后非空；`expires_at` 为正。
- 路径必须是 `internal.readonly_lab.<表名>`，且在 `discovery.paths` 内；连接别名等于 `discovery.connection`。
- 表模型 `DUP`；`database_id`、`table_id` 为正；列非空；每列 `native_type` 为 `bigint`、映射 `int64`、无精度与小数位，列名合法且不重复。
- `columns` 的键集合与合同列名完全一致；`grain` 必须显式给出。
- 目录格式为 5；每个 `object_id` 与 `source_version` 都能在目录中找到，合同与摘要一致。
- 同一来源重复的绑定号、超过 32 项、缺少 `discovery` 一律拒绝。

授权：

- 登记需要 `managed.register`。
- 模型作者引用该表，需要在 `access.objects` 中对该表 UUID 授予 `reference`。
- 执行该来源的查询，身份 `sources` 必须包含表 UUID，并具备模型访问与 `managed.execute`。
- 登记来源不开放内置计划与 047b 动态路径。`managed.sql` 提交的临时 SQL 也必须匹配该模型登记查询的计划与输出，`dynamic_sql` 不会为登记来源开放新计划。

**轮换**。

- 合同、来源版本、限额、`evidence`、`expires_at` 任一变化都新增 `version`。就地修改会改变部署指纹，使已发布固定的指纹失配，既有发布返回 `BINDING_MISMATCH`。
- 表结构变化：先停止上游提交并排空，再用 `metric catalog register` 刷新（`expected_version` 为上一次 `version`），得到新的来源版本；模型改用新版本，`registered` 新增对应 `source_version` 与绑定号，然后发布。
- 刷新后先看影响再改模型：`metric catalog dependents <表> --version <旧版本> --compare <新版本>` 列出两版列差异、固定旧版本的模型版本及其发布，并给出 `review` 或 `breaking` 判定和受影响的维度、度量、过滤与登记查询（[058](../specs/058-schema-evolution/spec.md)）。需要对该表的 `describe` 与 `history` 授权。只列出调用者可读定义的模型，其余不提示，核对完整影响时使用覆盖全部模型的身份。依赖版本超过 32 个返回 `RESOURCE_LIMIT`，用 `--model` 逐个查看。
- `review` 不代表旧发布还能执行。实表与旧来源版本的合同不一致后，固定旧版本的发布（包括没用到变化列的模型）在查询、历史回放和回滚到该发布时都返回 `POLICY_BLOCKED`，不会静默切到新版本。按上一条补齐新来源版本、新绑定号和新发布后恢复。并发刷新只有一个成功，其余返回 `CONFLICT`，重读版本即可。
- 发布时 `expected_binding_version` 必须是该来源已声明的最高绑定号。保留历史绑定供回滚。
- 预检失败不会写入发布与绑定记录。
- 同名重建的表：旧发布因库或表 ID 漂移不可执行，按第 3 节另用逻辑名登记并重新审核。

**过期与旧发布**。

- `expires_at` 到期后，以该绑定号发布和发起新执行都返回 `POLICY_BLOCKED`。拒绝发生在连接之前，不访问业务数据；服务主机时间无法确定时按已过期处理。
- 其他绑定号的既有发布继续按各自绑定号执行。
- 续期必须新增绑定号并重新发布，不能改写原条目。
- 任务治理不受影响：`model status`、`cancel`、`recover`、`audit list` 仍然可用。

**回退**。

- 口径回退：`metric model rollback <模型> --request -`，正文 `{"publication":<目标发布>,"expected_publication":<当前发布>,"reason":"<原因>"}`。目标发布所用的绑定号必须仍在 `registered` 中声明。
- 安全事件：`metric model revoke <模型> --request -`，正文 `{"publication":<发布号>,"reason":"incident"}`。撤销后该发布不可执行，不会自动切回旧版。
- 撤下某个登记来源：从 `registered` 移除对应项并重启。引用该来源的发布与新发布都返回 `BINDING_MISMATCH`，属于硬切，没有静默回退。执行前确认没有业务依赖并保留原配置副本。
- 关闭全部动态绑定：清空 `registered` 后重启，原内置绑定与 047b 范围不变。

**核验与审计**。

- 启动成功不代表 Doris 可用。发布预检与查询都在同一连接复核 FE/BE 构建与存活、库与表 ID（`information_schema.metadata_name_ids`）、表模型、列顺序、类型、可空性和会话限制。
- 查询时重建计划，必须匹配登记计划与输出；过期在连接前拒绝，执行前复核物理身份。
- 观测：`metric audit list`（最近 100 条，含 `runtime.active`、`quota`、`blocked`、`pending_review`、`audit_failures`）、`metric model status <查询 ID>`、`metric model history <模型>`。
- 事件：`publish`、`admit`、`run`、`complete`（`success`、`failed`、`cancelled`、`unconfirmed`）、`revoke`，以及失败请求按动作记录的错误码。
- 客户端看到的拒绝统一是 `POLICY_BLOCKED`，未验证组合、数据不保真、缺失来源事实、物理身份漂移和过期都归入此类。区分原因时对照审计中的失败事件与 `model status` 终态，不要按返回码推断具体规则。

### 数据库网络与密码

默认使用 `127.0.0.1`，仅接受 IPv4 回环字面量。数据库位于独立网络时，在服务启动命令上增加 `--allow-private-databases`。该选项仅影响服务端出站连接。两个驱动均未启用 TLS，只可使用可信隔离网络。限制出站目的地址和端口，在数据库侧仅允许服务来源。使用受控 DNS，避免在不可信网络中发送查询、元数据或凭据。

| 连接 | 服务端 JSON 中的字段 | 可选密码文件变量 |
|---|---|---|
| PostgreSQL | `METRIC_CATALOG_CONFIG` 的 `database.host` | `METRIC_CATALOG_PASSWORD_FILE` |
| 独立 Doris | `METRIC_DORIS_CONFIG` 的 `host` | `METRIC_DORIS_PASSWORD_FILE` |
| 受管 Doris | `METRIC_MANAGED_CONFIG` 的 `bindings[].reader.host` | `METRIC_DORIS_PASSWORD_FILE`，所有绑定共用 |

例如在新部署的 `database` 中增加 `"host":"catalog-db"`，在 `reader` 中增加 `"host":"doris-fe"`。端口仍单独填写 `port`。可用 RFC 1918 私网 IPv4 或 ASCII 主机名。启动时每个名称最多等待解析 3 秒，忽略 AAAA，要求唯一的回环或私网 IPv4。拒绝公网、链路本地、IPv6 字面量、URL 与带端口的主机名。连接、重连和取消均使用启动时确定的 IP。地址变化后核对新目标仍为原数据源，再摘流重启。PostgreSQL 连接和认证限时 3 秒。Doris 在发布预检或查询时核验，启动成功不能证明其可用。

每个启用的数据库在密码变量与对应 `_FILE` 变量中选一项。文件应只读挂载，服务账户可读，内容为非空 UTF-8 单行，含可选的一个末尾 LF 或 CRLF 最多 4096 字节。保留空格，拒绝 NUL。下面的命令用于已配置上述主机的新受管服务，替换回环示例的启动行。

```sh
unset METRIC_CATALOG_PASSWORD METRIC_DORIS_PASSWORD
export METRIC_CATALOG_PASSWORD_FILE=/run/secrets/catalog
export METRIC_DORIS_PASSWORD_FILE=/run/secrets/doris
bin/metric-server --enable-catalog --enable-managed --allow-private-databases
```

044 的默认绑定可原样使用。显式 `127.0.0.1` 与省略主机等价。主机名按小写计入指纹，`localhost` 和 `127.0.0.1` 即便解析相同也属于不同绑定。迁移时保留原绑定及其可达的数据库，新增更高绑定号并重新发布，核对登记查询再切流。若出现 `BINDING_MISMATCH`，恢复原绑定配置并重启。回退至 044 前先回滚到兼容发布、恢复回环数据库和密码变量，移除新增字段及启动选项。045 无目录格式升级。

### Docker Compose 部署

模板只启动一个 `metric-api`。先按第 3 节准备外置 PostgreSQL 格式 4 和 Doris，再由平台提供隔离网络、DNS 与文件挂载。两个数据库使用明文连接，限制网络成员并控制出站。只向可信调用方开放 API。模板不发布宿主端口，默认服务地址 `https://metric-api:8443` 仅供该网络内的客户端使用。勿将不可信客户端接入数据库网络。

**构建与交付**

在 Linux amd64 构建机的已审查提交根目录执行。使用固定 Rust 工具链与锁文件，编译环境的 glibc 版本须兼容镜像。Dockerfile 固定 Debian 13 slim 的摘要，构建时以非 root 身份运行 `--version`。构建上下文是仓库根目录，`deploy/Dockerfile.dockerignore` 只放行 `target/x86_64-unknown-linux-gnu/release/metric-server`、`LICENSE` 和 `THIRD_PARTY_LICENSES.md`，镜像内许可文件位于 `/usr/share/licenses/metric/`。不要向构建上下文写入运行凭据。同一目录还要有 Linux 客户端程序 `metric`：`scripts/check_compose.py` 的专项从传入的目录复制它，按上面的命令同时构建 `-p metric-cli`。

```sh
set -eu
export METRIC_IMAGE="metric-server:$(git rev-parse HEAD)"
cargo build --locked --release --target x86_64-unknown-linux-gnu -p metric-server -p metric-cli
docker build --platform linux/amd64 -f deploy/Dockerfile -t "$METRIC_IMAGE" .
docker image inspect "$METRIC_IMAGE" --format '{{.Id}} {{.Config.User}} {{.Architecture}}'
docker image save -o metric-server.tar "$METRIC_IMAGE"
sha256sum metric-server.tar deploy/compose.yaml
```

交付 `metric-server.tar`、`deploy/compose.yaml` 和配套手册、SQL。通过可信渠道提供完整性清单、标签和镜像 ID。目标主机核对后运行 `docker image load -i metric-server.tar`，再次比对镜像 ID。模板使用本地镜像，禁止自动拉取。客户端在其目标平台执行 `python3.14 scripts/package_service.py --client-only` 构建。单独核验 `.artifacts/metric-cli-<系统>-<架构>.tar.gz` 和包内 `SHA256SUMS`，按身份分发客户端凭据。镜像内 `/usr/share/licenses/metric/` 和两个包内都含 `LICENSE` 与 `THIRD_PARTY_LICENSES.md`。

**挂载与启动**

以下七个普通文件置于仓库外的专用目录。Compose 逐个只读挂载到 `/run/secrets`。由主机或密钥管理工具设置权限并验证容器 UID/GID `65532:65532` 可读。Linux 无用户映射时可用属主 65532 和模式 `0400`。用户命名空间映射环境需按实际宿主 UID 调整。不要把内容放入 `.env`、命令参数或 Compose 文件。

| 文件 | 准备方式 |
|---|---|
| `server.pem`、`server.key`、`clients.pem` | 第 1 节的服务器证书链、私钥和客户端 CA 集合。服务证书 SAN 覆盖 `metric-api` 或调用方实际使用的名称 |
| `catalog.json` | 第 4 节的 `METRIC_CATALOG_CONFIG` JSON 原文，含身份令牌。`database.host` 指向目录库，例如 `catalog-db` |
| `managed.json` | `METRIC_MANAGED_CONFIG` JSON 原文，每个 `bindings[].reader.host` 指向已核验 FE，例如 `doris-fe`。迁移遵守前述绑定版本规则 |
| `catalog.pass`、`doris.pass` | 受限数据库账户的单行密码，按前述密码文件合同准备 |

`METRIC_CATALOG_CONFIG_FILE` 和 `METRIC_MANAGED_CONFIG_FILE` 也可用于原生服务。每项与对应的直接配置互斥。JSON 文件支持多行，限制 1 MiB，内容必须为 UTF-8。启动时读取，变更后重建容器。模板只在环境中放文件路径。

在 `compose.yaml` 所在目录执行，`METRIC_IMAGE` 设为已载入并核验的完整标签。使用固定项目名避免多开。确认同一目录没有其他受管进程。

```sh
export METRIC_NETWORK=metric-private
export METRIC_SECRETS_DIR=/etc/metric/secrets
docker network inspect "$METRIC_NETWORK"
docker image inspect "${METRIC_IMAGE:?}" --format '{{.Id}}'
docker compose -p metric config --quiet
docker compose -p metric up -d --no-build
docker compose -p metric ps -a
```

确认进程持续运行，按[远程接入](integration.md#远程接入)验证就绪，再执行第 5 节的业务检查。启动失败时检查只读挂载权限、证书用途、数据库名称解析、目录格式与绑定。模板不自动重启进程。不要通过提权、开放明文监听或放宽文件权限排障。

**重建与镜像回退**

1. 保存原镜像 ID、标签、配置版本与绑定信息。备份外置数据，核对新旧版本均能读取当前目录格式和历史绑定。不同目录格式的恢复按数据库升级方案执行。
2. 摘流并等待任务完成。执行 `docker compose -p metric stop`，核对 `docker compose -p metric ps -a` 的退出码为 0。模板允许 30 秒排空，根据实际请求预算调整。强制终止后先核查未决任务。
3. 保持 `METRIC_IMAGE` 原值可重建。升级时换为已验证的新标签，执行 `docker compose -p metric up -d --no-build --force-recreate`。核对运行镜像 ID、发布历史、原任务状态、登记查询结果与审计。
4. 验证失败时保持摘流，停新服务，恢复原标签和兼容配置，再按上一步重建与验收。服务镜像切换保留外置数据与发布记录。业务模型回滚按集成手册单独执行。

### systemd 托管

Linux 可选用 `metric.service` 模板。预建无登录权限的 `metric` 系统账户，设置 `/opt/metric/current` 指向解压目录。由部署工具将四项 `METRIC_*` 服务端变量写入仅 root 可读的 `/etc/metric/managed.env`，每项一行，JSON 压缩为单行并按 systemd 环境文件规则引用。不要写入 `export` 或依赖 shell 展开。服务仅需要配置和两个密码，客户端令牌按身份单独发放。

```sh
systemd-analyze verify ./metric.service
install -m 0644 metric.service /etc/systemd/system/metric.service
systemctl daemon-reload
systemctl start metric.service
systemctl status metric.service
```

仅在目标 Linux 环境核验后启用开机启动。`Type=simple` 的启动状态无法代替查询检查。一个目录库只运行一个受管进程，禁止新旧进程同时接流量。

## 5. 放量检查与监控

1. `curl -fsS http://127.0.0.1:8080/healthz` 应为 `{"status":"ok"}`。`GET /readyz` 仅声明 `compile`，Doris 故障时也可能为 200。
2. 以运维身份运行 `bin/metric audit list`，核对 `runtime.blocked=false`、`pending_review=[]`、`audit_failures=0`。只检查接口响应，勿把整个审计结果复制到监控日志。
3. 首次部署在隔离环境按集成手册创建、发布、查询。上述三行样例返回 `[["1","12","12.60"]]`。已有业务环境只跑预先登记的只读探针，核对发布号、绑定号、列合同和预期数据。未通过时保持摘流。
4. 监控请求延迟、状态码、取消和超时率、进程重启、内存、数据库连接、磁盘及备份年龄。`runtime.active` 持续达到 `quota` 时限流，`blocked`、待核查或审计故障计数增长时告警并暂停新查询。审计 API 只给最近 100 条，计数器随进程重置。容量和告警阈值须以目标负载实测。

## 6. 停机、故障与回退

先停上游提交，等待在途业务请求返回，受管服务确认 `active=0`。必要时按 ID 取消并核对终态。Unix 使用 `systemctl stop metric` 或 SIGTERM，程序关闭监听并等待已接收 HTTP 请求。慢正文可能拖延退出，模板的 60 秒是进程管理上限，按实际预算调整。断连、超时及强制停止后，重新核查后端和审计，禁止假定所有后台清理都已结束。

| 现象 | 处置 |
|---|---|
| 启动失败 | 查 HTTP 回环监听、数据库私网选项、DNS 的 IPv4 结果、JSON、密码来源冲突和文件权限。再查目录格式、表权限、已有进程及未决任务是否有恢复身份。禁止删除锁表或改版本号绕过检查 |
| `POLICY_BLOCKED` 或 `BINDING_MISMATCH` | 核对完整计划、日期常量、保真、绑定指纹、节点版本、物理列顺序和会话限制。恢复原绑定或更正数据后走新版本发布 |
| `CATALOG_UNAVAILABLE` | 检查 PostgreSQL、配额、独占租约、事件写权限及 `runtime`。租约断开后先停旧进程，核对任务再重启 |
| `RESOURCE_LIMIT`（413） | 受管查询的读取器行数或字节超限，或成功响应体超过 256 KiB，同样返回 413 `RESOURCE_LIMIT`，不是后端故障。收紧查询，或用 `max_rows`、`max_bytes` 更高的新绑定版本重新发布；不要原样重试。受管读取器在启动时构建，改限额要重启服务后才能按新绑定版本发布；对响应体 256 KiB 超限，提高 `max_rows` 或 `max_bytes` 无效，只能收紧查询或拆小结果 |
| 502、504 或取消未确认 | 保留请求 ID，停止重试。检查 Doris 会话和 PostgreSQL 终态。独立查询阻断后需核实后端已终止再重启 |
| 口径错误 | 使用集成手册的 `rollback`，追加发布并核对新查询。安全事件用 `revoke`，不会自动切回旧版 |

受管服务非正常退出时，先确认所有未决任务有具备对应工作区、模型、来源和 `managed.recover` 权限的身份。重启后用运维身份读取 `runtime.pending_review`，核对每个请求对应的后端工作已终止，再逐项执行以下命令。无法证明终止时维持阻断。禁止使用上次进程的会话号取消或重放业务 SQL。

```sh
printf '%s\n' '{"reason":"verified_stopped"}' | bin/metric model recover "$id" --request -
bin/metric audit list
```

清单每次最多 100 项，重复核查直至为空且 `blocked=false`。修复后重复放量检查。

### 备份与版本回退

停服后由管理员备份，在已建好的独立空库恢复演练。另备角色授权、密钥、非敏感配置和各绑定对应的 Doris 明细。目录备份包含模型定义、SQL 和审计，须加密、限权并按留存策略管理。

```sh
umask 077
pg_dump -h 127.0.0.1 -Fc -f "$backup" metric_meta
pg_restore -h 127.0.0.1 --exit-on-error -d metric_copy "$backup"
psql -X -h 127.0.0.1 -d metric_copy -c 'SELECT version FROM metric.format'
```

在副本执行升级，使用隔离配置核对旧版本、发布、审计、待核查任务和查询。042 事务中断仍为格式 3 时可重试。格式 4 无法直接交给 041 程序。程序回退前先备份当前库和新增写入，再恢复配套旧备份至空库，评估丢失窗口，切换旧配置与程序。记录恢复时长、丢失窗口和对账结果。跨版本切换禁止直接降级 `metric.format`。

## 7. 容量与长稳复验

在隔离环境按真实业务分布准备数据和独立预期。负载脚本位于源码仓库 `scripts/managed_load.py`，仅向本机指定端口提交固定发布的查询。每次使用新 UUID，会产生持久任务和审计记录，开始前先评估 PostgreSQL 和日志磁盘余量。用只含执行权限的客户端身份注入 `METRIC_CATALOG_TOKEN`。

百万行基线可在第 3 节空表上用下列语句替换三行 INSERT，两个数据集不要混用。

```sql
INSERT INTO readonly_lab.stock_detail
SELECT 1, number % 10000, IF(number < 10000, '2024-03-01','2024-02-29'),
       1, IF(number < 10000,2,1), IF(number < 10000,2.50,1.00)
FROM numbers("number"="1000000");
```

按集成手册完成首发。每个仓库有 99 行旧日明细，最新日只有 1 行，数量 2、余额 2.50。10,000 个仓库合计 20,000 件，余额 25,000.00。将集成手册的完整成功响应 JSON 去掉 `query_id`，将 `rows` 改成 `[["1","20000","25000.00"]]`，保留 `publication=1`、`revision=1`、`binding_version=7` 和完整 `schema`，保存为 `expected.json`。从仓库根执行以下示例。

```sh
python3 scripts/managed_load.py --port 8080 --expected expected.json --clients 1 --seconds 60
python3 scripts/managed_load.py --port 8080 --expected expected.json --clients 2 --seconds 1800
```

`--seconds 86400 --window 300` 可按 5 分钟分窗运行一天。使用与生产相同的客户端并发和配额。每个客户端在上一笔完成后立即提交下一笔。QPS 是成功响应数除以实际墙钟耗时，包含新建 HTTP 连接和最后在途请求。延迟按毫秒向上取整。出现任何非 200、超时或结果不符立即停止新增请求并非零退出。核对 `total`、实际持续时间和退出码，不能仅凭最后一个窗口放行。

同步采集 `systemctl show metric.service -p MainPID -p NRestarts -p MemoryCurrent`、进程 RSS、文件描述符、数据库连接数、磁盘余量和审计状态。对照相同负载下预热后与最后一小时的延迟、资源增长和审计失败。按业务约定的峰值吞吐、尾延迟、错误预算与持续时间判定，另做突发流量和超额拒绝测试。复测前核实 `active=0`、`blocked=false`、`pending_review=[]`。单个库存计划无法代表订单、广告和不同基数的热点分布。

## 8. 恢复验收

分别计时进程重启、首次可核验查询和全量恢复。记录备份完成时间、源库最后成功写入、恢复库最后成功写入，列出备份后缺失的任务、发布和事件。对账须核实撤销和退役，避免恢复旧备份使失效权限重新生效。未核清前保持摘流。若业务要求的 RPO 小于备份间隔，需另外配置并演练时间点恢复。

仓库 `scripts/systemd_drill.py` 仅用于可销毁的无网络 Docker 容器，会建库、修改测试角色权限、终止实验进程和改名隔离样例表。禁止在业务主机或挂载生产数据卷时运行。演练恢复 PostgreSQL 目录和三行 Doris 样例，并核对恢复点之后的差异。样例导出只适用于手册中的固定字段和数据，不支持生产数据的备份与恢复。

目标环境演练应从独立保存的备份恢复主机配置、密钥引用、角色、目录和 Doris 明细，记录各自的恢复点。先在隔离网络核对明细水位、行数、去重键数、分区校验值、发布与绑定指纹，再用受限账号对照核准的业务结果。单独核实备份后发生的撤销、授权、退役和未决任务。任一核对失败时维持摘流并保留原库。以故障发生至恢复对外服务的时间和实际丢失的业务时间窗口分别对照 RTO、RPO。

## 9. 目录验收（063）

`crates/metric-cli/tests/catalog/acceptance/` 下的验收需要外部环境，默认忽略，不在门禁内运行；每条命令都从仓库根执行。门禁只运行 `external_integrations_stay_optional`，它核对验收模块不引用真实外部系统的镜像与客户端、只有三份文件启动后端容器、其余测试都写明依赖。

| 验收 | 额外依赖 | 命令 |
|---|---|---|
| 独立部署升级恢复 | `pg_dump`、`pg_restore`、`shasum` | `cargo test --locked -p metric-cli --test catalog packaged_upgrade_and_restore -- --ignored --nocapture` |
| 目录规模 | 语句日志（测试自行开启） | `cargo test --locked -p metric-cli --test catalog catalog_scale -- --ignored --nocapture` |
| 故障隔离与恢复 | Docker 与 `apache/doris:all-in-one-4.1.3` | `cargo test --locked -p metric-cli --test catalog fault_isolation -- --ignored --nocapture` |
| 审计与运行观测 | Docker 与 `apache/doris:all-in-one-4.1.3` | `cargo test --locked -p metric-cli --test catalog audit_and_status -- --ignored --nocapture` |
| 端到端正确性 | Docker 与 `apache/doris:all-in-one-4.1.3` | `cargo test --locked -p metric-cli --test catalog stock_detail_end_to_end -- --ignored --nocapture` |

所有验收都需要本机的 `initdb`、`pg_ctl`、`psql`，并在临时目录里建库；不触碰现有数据库与运行中的容器。升级恢复验收把工具与四个 SQL 组装成服务包布局并校验 `SHA256SUMS`；给出 `METRIC_TEST_SERVICE_PACKAGE` 时改用解包后的服务包目录，`METRIC_TEST_UPGRADE_BIN` 可指定已有的升级工具。规模验收不设性能阈值，只打印冷暖 p50/p95/p99、每次请求的数据库语句数和服务进程内存峰值；结构性断言是列表的语句数与页长无关、少量资产账号只看到授权对象、目录读取不连接后端。实测值与已知限制见 [063 证据](../specs/063-catalog-acceptance/evidence.md)。
