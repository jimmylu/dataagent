# Doris 执行、许可与本机验证

本文说明如何评估编译结果的后端能力、生成 Doris SQL，以及在本机 Doris 上验证只读执行、许可计划、查询 CLI 与 HTTP API 和业务模型。命令从仓库根目录运行；需要 Docker 的测试使用 `apache/doris:all-in-one-4.1.3` 镜像。对应规格：012—014、027—037。

## 评估后端能力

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

评估不连接数据库，不改变 HTTP 或 CLI 的编译响应。数据保真与本地读取前提见 [012 合同](../../specs/012-backend-capabilities/spec.md)，测试范围见[验收记录](../../specs/012-backend-capabilities/evidence.md)。

## 生成 Doris SQL

沿用同一份 `compiled` 和 `target`，Rust 调用方可取得用于差分验证的候选。

```rust
let candidate = compiled.emit_doris(&target)?;
assert_eq!(candidate.output_schema, compiled.output_schema());
assert_eq!(candidate.report, report);
```

`candidate.sql` 是单条 SELECT，`candidate.params` 按占位符顺序提供类型化值。使用绑定协议传值，避免直接替换字符串。构建或时区不匹配、已知数据损失、精确去重只能降级为近似等情形返回 `DorisError`。生成成功仍须检查报告中的未验证条件，尤其是除零、溢出、宽累加和定点舍入。见 [013 合同](../../specs/013-doris-sql-emitter/spec.md)与[本地测试](../../specs/013-doris-sql-emitter/evidence.md)。

## 在本机验证 Doris 只读执行

[027 只读执行](../../specs/027-doris-readonly-execution/spec.md) 使用独立的 `metric-doris` 库。测试需要本机 Docker 和已存在的 `apache/doris:all-in-one-4.1.3` 镜像。运行以下命令会启动临时容器，在 `readonly_lab` 装载合成明细，授予临时账号查询权限，结束后删除容器。

```bash
cargo test --locked -p metric-doris --lib -- --include-ignored --nocapture
```

[示例请求](../../crates/metric-doris/src/items.json) 经编译、参数绑定和只读执行，返回加权单价 `8.5000`、金额合计 `2.006` 和去重人数 `2`。测试还检查分组、空集、写入拒绝、超时、结果预算及错误后的重新查询。见[验收记录](../../specs/027-doris-readonly-execution/evidence.md)。

027 验证整数与 Decimal 参数及结果，限定回环地址、专用测试库和账号。`metric compile` 经 `POST /v1/compile` 只生成计划，服务端无需连接数据库。

## 独立校验模型

Rust 调用方可用 [037b](../../specs/037b-model-validation/spec.md) 的 `metric_compiler::validate_model` 校验定义及其引用的 catalog 表，无需提供消费查询。`ModelInput` 借用 `input_dialect`、`semantic_profile`、`metric_view` 和 `catalog`。已有请求可通过 `ModelInput::from(&request)` 传入。

```rust
let model = metric_compiler::validate_model((&request).into())?;
let first = model.compile(&request.query)?;
let next = model.compile("SELECT MEASURE(margin) AS margin FROM sales_metrics")?;
```

示例使用 `crates/metric-cli/tests/fixtures/derived_measures.json`。`ValidatedModel` 只在进程内复用绑定结果，每次编译独立构建只读计划。校验成功不会授权执行。HTTP 与 CLI 的请求格式保持不变。

## Doris 数据源绑定与执行许可

[028](../../specs/028-doris-execution-policy/spec.md) 将执行权限限定在 `metric-doris` 的 `BoundReader`。部署侧调用 `LocalReader::bind_items` 时提供 `ItemsBinding`，其中 `table` 是 `internal.readonly_lab` 下的物理表名，`grain` 声明是否保留原始明细，`columns` 按逻辑列名声明值是否保真。`false` 表示已损失，缺失表示未知。两种情况都会阻止依赖该信息的查询。部署方需另行核实上游装载过程。

查询侧向 `BoundReader::execute` 传入原 `CompileRequest`。默认 `items` 只接受全局计划、追加 `WHERE category > 100` 的计划和按 `category` 升序分组的加权单价计划。每次执行都用只读连接检查 FE/BE 构建、会话、DUP 表模型和有序列定义。`emit_doris` 生成的候选本身没有执行权限。

[内置清单](../../crates/metric-doris/src/models/permits.rs) 按 11 个模型列出 52 个许可计划。绑定时校验每组定义，拒绝空清单、重复 ID 和重复逻辑计划。执行时仍逐项比较完整逻辑计划和输出合同。计划 ID 仅供维护与测试定位。

在上述本机 Docker 环境中单独运行绑定、表结构漂移与撤权测试。

```sh
cargo test --workspace --all-features --locked --lib -- executes_bound_queries --ignored --nocapture
```

## Doris 查询 CLI

[029 查询合同](../../specs/029-doris-query-cli/spec.md) 要求显式选择 `--source local`。`local` 是独立查询的逻辑来源名。服务端配置实际地址，固定数据库 `readonly_lab` 和账号 `metric_reader`。部署方负责进程环境、数据装载、只读权限及密码注入。客户端参数和请求均不能指定数据库连接信息。

以下示例假定本机端口 9030，物理表 `sales_detail` 已按 [014 明细](../../specs/014-doris-execution-parity/plan.md) 建好，且已核实粒度和各列保真。按实际部署设置端口、表名和声明。`max_bytes` 按 [027](../../specs/027-doris-readonly-execution/spec.md) 的单元格预算计量，`timeout_secs` 是 Doris 单条语句的查询时限。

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

## Doris 查询 HTTP API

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

提交期间可从另一个终端对同一个 URL 发送带相同认证头的 `DELETE`。202 只表示已受理，原 POST 返回 409 `CANCELLED` 才表示取消完成。两个工作名额独立于编译接口。`timeout_secs` 同时约束整个 HTTP 查询，504 后清理可能仍在进行。若返回 `CANCEL_UNCONFIRMED`，需核查后端会话、控制权限和连接状态，确认清理完成后重启服务。详见 [030 查询合同](../../specs/030-doris-query-api/spec.md)。

为避免静默截断，CLI 和 HTTP 都要求 Doris 会话保留 `sql_select_limit=9223372036854775807` 与 `default_order_by_limit=-1`。其他设置会返回 `SESSION_FAILED`，应用不会覆盖部署方的行数限制。

## Doris 业务模型

[031](../../specs/031-doris-business-e2e/spec.md) 在 `METRIC_DORIS_CONFIG` 中增加可选的 `model`。每个进程绑定一张逻辑表，`table` 仍是部署方核验过的物理表。修改配置后需重启 HTTP 服务。业务模型每个绑定最多保留一条空闲连接，复用时重新检查会话和物理表。失败的查询不会自动重试。

| `model` | 已验证请求 |
|---|---|
| `items`（默认） | 028 的三个计划 |
| `order_lines`、`ad_events` | [订单](../../crates/metric-doris/src/models/commerce_metrics.json)与[广告](../../crates/metric-doris/src/models/advertising_metrics.json)各六个计划，含分组、空集及溢出 |
| `calendar_events` | [季度过滤](../../crates/metric-doris/src/models/temporal_filter.json)、闰日、纪元前一微秒及空集，共六个计划 |
| `temporal_events` | [纽约春秋时间区间、业务日和重复小时](../../crates/test-support/oracle/calendar.rs)，共五个计划 |
| `period_sales` | [纽约业务日 GMV](../../crates/metric-doris/src/models/period_sales.json)、月度、单日和空集，共四个同比环比计划 |
| `activity_events` | [月初与年初至今](../../crates/metric-doris/src/models/activity_events.json)、跨年、单日和空集，共四个累计计划 |
| `rolling_events` | [近 7 日与 30 日销售额和活跃用户](../../crates/metric-doris/src/models/rolling_events.json)，覆盖春秋夏令时、全 NULL 和空集，共四个计划 |
| `store_sales` | [各区域销售额前两名](../../crates/metric-doris/src/models/store_sales.json)、全部名次、连续排名、全局截断和空集，共五个计划 |
| `store_lines` | [门店占区域销售额比重](../../crates/metric-doris/src/models/store_lines.json)、单店过滤、全局截断和空集，共四个计划 |
| `inventory_snapshots` | [分区域期末库存与余额](../../crates/metric-doris/src/models/inventory_snapshots.json)、全局汇总、闰日截止和两种空集，共五个计划 |

以下示例要求 `detail_order_lines` 已按 [020 明细](../../specs/020-business-metric-parity/plan.md) 装载并核实保真，端口和账号沿用本机查询配置。全局 GMV 为 `46.01`，净销售额为 `29.01`。下列各模型的 `export METRIC_DORIS_CONFIG` 仅在服务端终端执行，随后重启 `target/debug/metric-server --enable-query`。所有 `metric` 命令在客户端终端执行。

```sh
export METRIC_DORIS_CONFIG='{"model":"order_lines","port":9030,"table":"detail_order_lines","grain":true,"columns":{"region":true,"channel":true,"order_id":true,"user_id":true,"paid":true,"unit_price":true,"quantity":true,"discount":true,"refund":true,"line_cost":true},"max_rows":100,"max_bytes":65536,"timeout_secs":15}'
target/debug/metric query --source local --request crates/metric-doris/src/models/commerce_metrics.json
```

时间表要求 `recorded_on` 为 DATE，`occurred_at` 为存放 UTC 微秒的 DATETIME(6)。只有与许可计划匹配的时间边界可执行。日期输出 `YYYY-MM-DD` 计 10 字节。用本机临时容器复验全部业务请求及连接恢复，无需手动配库。

```sh
cargo test --workspace --all-features --locked --test query -- --include-ignored http::business --test-threads=1 --nocapture
```

## GMV 同比与环比

[032](../../specs/032-period-comparison/spec.md) 支持对单表的一个 Decimal SUM 按日或月比较。下面的消费查询只展示 3 月 1 日，编译器按业务日读取前一天和上一年同期。各期都应用模型中的 `paid = 1`。

```sql
SELECT business_day, MEASURE(gmv) AS gmv,
       PREVIOUS_PERIOD(gmv) AS prior, YEAR_AGO(gmv) AS last_year,
       POP_GROWTH(gmv) AS pop, YOY_GROWTH(gmv) AS yoy
FROM sales_metrics
WHERE business_day = DATE '2024-03-01'
GROUP BY business_day ORDER BY business_day
```

[合成明细](../../crates/test-support/oracle/period.rs) 的本期、前日和去年同期 GMV 分别为 `20.00`、`15.00` 和 `25.00`。增长率 `0.333333`、`-0.200000` 为小数，基数缺失或为零时返回 NULL。缺日不向前补值，闰日同比取上一年 2 月 28 日。区间使用 `>=` 与 `<`，月粒度端点取月初。

以下完整请求按日展示 2 月 28 日至 3 月 4 日。首条命令仅编译。查询要求服务端已配置凭据，`detail_period_sales` 已装载并核实 `ordered_at DATETIME(6)` 存储 UTC 微秒、`paid BIGINT NOT NULL`、`amount DECIMAL(12,2)`。CLI 和 HTTP 仅放行四个固定计划，含日期常量。

```sh
target/debug/metric compile --request crates/metric-doris/src/models/period_sales.json
export METRIC_DORIS_CONFIG='{"model":"period_sales","port":9030,"table":"detail_period_sales","grain":true,"columns":{"ordered_at":true,"paid":true,"amount":true},"max_rows":100,"max_bytes":65536,"timeout_secs":15}'
target/debug/metric query --source local --request crates/metric-doris/src/models/period_sales.json
```

## 月初至今与年初至今

[033](../../specs/033-period-to-date/spec.md) 的 `MTD` 和 `YTD` 引用基于 SUM 的度量，按业务日累计至当天。只看闰日的查询仍会从年初读取获准的明细。

```sql
SELECT business_day, MEASURE(gmv) AS daily,
       MTD(gmv) AS month_gmv, YTD(gmv) AS year_gmv,
       MTD(conversion_rate) AS month_rate, YTD(conversion_rate) AS year_rate
FROM activity_metrics
WHERE business_day = DATE '2024-02-29'
GROUP BY business_day ORDER BY business_day
```

[样本](../../crates/test-support/oracle/to_date.rs) 按纽约业务日合并明细。2 月 29 日的月累计 GMV 为 `30.00`，年累计为 `50.00`。转化率按累计转化数除以累计点击数重算，月累计 `3/10` 得 `0.3000`，年累计 `5/14` 得 `0.3571`。零分母返回 NULL，缺日不补行。

完整请求展示 2 月 1 日至 3 月 3 日。第一条命令只编译。执行查询前需按模板核实本机明细表与凭据，`occurred_at` 按 UTC 微秒存入 DATETIME(6)，`amount` 为可空 DECIMAL(12,2)，其余列为非空 BIGINT。更改日期或输出后需重新验证计划。

```sh
target/debug/metric compile --request crates/metric-doris/src/models/activity_events.json
export METRIC_DORIS_CONFIG='{"model":"activity_events","port":9030,"table":"detail_activity_events","grain":true,"columns":{"occurred_at":true,"approved":true,"amount":true,"converted":true,"click_count":true},"max_rows":100,"max_bytes":65536,"timeout_secs":15}'
target/debug/metric query --source local --request crates/metric-doris/src/models/activity_events.json
```

## 近 7 日与 30 日销售额和活跃用户

[034](../../specs/034-rolling-window/spec.md) 的 `ROLLING_7D` 和 `ROLLING_30D` 以展示日为最后一天，分别包含此前 6 和 29 个业务日。展示日期可以只选一天，模型过滤仍约束整个窗口。缺日不补行。

```sql
SELECT business_day, MEASURE(gmv) AS daily,
       ROLLING_7D(gmv) AS sales_7d, ROLLING_30D(gmv) AS sales_30d,
       ROLLING_7D(active_users) AS users_7d, ROLLING_30D(active_users) AS users_30d
FROM rolling_metrics
WHERE business_day >= DATE '2024-03-09' AND business_day < DATE '2024-03-13'
GROUP BY business_day ORDER BY business_day
```

[纽约样本](../../crates/test-support/oracle/rolling.rs) 中，3 月 10 日的近 7 日销售额为 `15.00`。用户 1 在 3 月 4 日和 10 日都有交易，窗口内只计一次，活跃用户共 2 人。近 30 日销售额为 `28.00`，活跃用户共 4 人。

第一条命令仅编译。执行前需配置服务端凭据并核实表中 `occurred_at` 为 UTC 微秒 DATETIME(6)，`approved` 为非空 BIGINT，`amount` 和 `user_id` 分别为可空 DECIMAL(12,2) 和 BIGINT。

```sh
target/debug/metric compile --request crates/metric-doris/src/models/rolling_events.json
export METRIC_DORIS_CONFIG='{"model":"rolling_events","port":9030,"table":"detail_rolling_events","grain":true,"columns":{"occurred_at":true,"approved":true,"amount":true,"user_id":true},"max_rows":100,"max_bytes":65536,"timeout_secs":15}'
target/debug/metric query --source local --request crates/metric-doris/src/models/rolling_events.json
```

## 门店排名与 Top N

[035](../../specs/035-ranking-top-n/spec.md) 支持按度量排名。以下查询按区域取销售额前两名，第二名有并列时保留全部并列门店。

```sql
SELECT region, store_id, MEASURE(gmv) AS sales,
       RANK() OVER (PARTITION BY region ORDER BY MEASURE(gmv) DESC NULLS LAST) AS place
FROM store_metrics WHERE store_id < 90
GROUP BY region, store_id
QUALIFY place <= 2
ORDER BY region, place
```

在[样本](../../crates/test-support/oracle/ranking.rs)的区域 1，销售额 `50.00`、`30.00`、`30.00`、`20.00`、NULL 对应 `RANK` 名次为 1、2、2、4、5，`DENSE_RANK` 名次为 1、2、2、3、4。分组后先按 HAVING 筛选，再排名。`QUALIFY` 按排名别名筛选，每个分区分别取前 N 名。外层排序自动追加分组键稳定并列顺序，LIMIT 最后对全部结果截断。

第一条命令只编译。执行前需配置本机凭据并核实 `region`、`store_id` 为可空 BIGINT，`paid` 为非空 BIGINT，`amount` 为可空 DECIMAL(12,2)。

```sh
target/debug/metric compile --request crates/metric-doris/src/models/store_sales.json
export METRIC_DORIS_CONFIG='{"model":"store_sales","port":9030,"table":"detail_store_sales","grain":true,"columns":{"region":true,"store_id":true,"paid":true,"amount":true},"max_rows":100,"max_bytes":65536,"timeout_secs":15}'
target/debug/metric query --source local --request crates/metric-doris/src/models/store_sales.json
```

## 固定粒度与占比

[036](../../specs/036-fixed-grain-share/spec.md) 的 `FIXED(度量, 维度)` 在指定分组维度重新聚合明细。`SHARE(度量, 维度)` 限直接 Decimal SUM，返回六位小数的占比。分母为零或 NULL 时返回 NULL。单表查询中所有固定粒度表达式共用一个分组维度，还需至少一个更细的分组维度。暂不支持 HAVING 或混用其他高级分析函数。

```sql
SELECT region, store_id, MEASURE(gmv) AS sales,
       FIXED(gmv, region) AS regional_sales, SHARE(gmv, region) AS fraction,
       FIXED(weighted_price, region) AS regional_price,
       FIXED(buyers, region) AS regional_buyers
FROM line_metrics WHERE store_id < 90
GROUP BY region, store_id ORDER BY region, store_id
```

模型过滤和 WHERE 同时约束门店与区域。在[样例明细](../../crates/test-support/oracle/fixed.rs)中，区域 1 的两家门店销售额为 30 和 60，销量为 2 和 6。区域加权单价为 `90 / 8 = 11.25`，跨店去重后有 3 名买家。追加 `LIMIT 1` 后首店占比仍为 `0.333333`。改用 `WHERE store_id = 11` 后，分母变为 30，占比为 `1.000000`。

第一条命令仅编译。执行查询前需配置服务端凭据并核实明细表。`region` 和 `buyer_id` 为可空 BIGINT，`amount` 为可空 DECIMAL(12,2)，其余列为非空 BIGINT。

```sh
target/debug/metric compile --request crates/metric-doris/src/models/store_lines.json
export METRIC_DORIS_CONFIG='{"model":"store_lines","port":9030,"table":"detail_store_lines","grain":true,"columns":{"region":true,"store_id":true,"paid":true,"amount":true,"units":true,"buyer_id":true},"max_rows":100,"max_bytes":65536,"timeout_secs":15}'
target/debug/metric query --source local --request crates/metric-doris/src/models/store_lines.json
```

## 期末库存与余额

[037](../../specs/037-semi-additive/spec.md) 的 `CLOSING_SUM(度量, 实体维度, 日期维度)` 先应用模型过滤和 WHERE，再在每个输出分组内分别取各实体最后一个有快照的业务日，汇总当天全部明细。只支持单表、直接 SUM、非空 int64 实体列和日粒度 DATE。末日数值为 NULL 时不回填，区间外不回溯。

```sql
SELECT region, CLOSING_SUM(stock, warehouse, snapshot_day) AS units,
       CLOSING_SUM(balance, warehouse, snapshot_day) AS amount
FROM inventory_metrics
WHERE snapshot_day >= DATE '2024-02-28' AND snapshot_day < DATE '2024-03-03'
GROUP BY region ORDER BY region
```

在[库存样例](../../crates/test-support/oracle/closing.rs)中，区域 1 的仓库 11 在闰日有两条明细，合计 7 件。仓库 12 在 3 月 1 日有 5 件。区域 1 合计 12 件，余额 `12.60`。第一条命令仅编译。查询前需配置服务端凭据，核实明细表与[模型列定义](../../crates/metric-doris/src/models/inventory_snapshots.json)一致。

```sh
target/debug/metric compile --request crates/metric-doris/src/models/inventory_snapshots.json
export METRIC_DORIS_CONFIG='{"model":"inventory_snapshots","port":9030,"table":"detail_inventory_snapshots","grain":true,"columns":{"region":true,"warehouse":true,"snapshot_day":true,"approved":true,"quantity":true,"amount":true},"max_rows":100,"max_bytes":65536,"timeout_secs":15}'
target/debug/metric query --source local --request crates/metric-doris/src/models/inventory_snapshots.json
```

## 在本机对照 Doris 与 DataFusion

[014 差分测试](../../specs/014-doris-execution-parity/spec.md) 需要本机 Docker 和已有镜像 `apache/doris:all-in-one-4.1.3`。请使用本机 Docker 上下文。测试只在临时容器内写入合成商品、订单、广告和时间事件数据，通过回环地址上的随机端口访问，结束后删除容器。常规门禁只执行本地对照。

```bash
cargo test --workspace --all-features --locked --test doris_execution_parity -- --include-ignored --nocapture
```

集成测试始终严格核对适配后的结果和错误。[111 个用例](../../specs/037a-analysis-regression/evidence.md) 已在固定构建上通过，覆盖行级除零、取余、整数溢出、Decimal 折扣、比例舍入、聚合后条件、派生度量、HAVING、空集、[两套业务模型](../../specs/020-business-metric-parity/evidence.md)、来源子查询、CTE 重复引用、UNION、微秒精度、夏令时边界、日历分桶、时间过滤、同比环比、月度年度累计、滚动窗口、排名、固定粒度、占比与期末汇总。时间点按 UTC 存入 DATETIME(6)，会话固定为 `+00:00`。生成 SQL 的 `SET_VAR` 设置必须随语句保留，包括严格转换和 Decimal 分母所需的 `enable_decimal256=true`。

51 个用例的 Doris MySQL 协议缺少非空标记，包括 5 个执行成功的固定粒度用例。`candidate.validate_result(&wire_schema, &rows)` 对直接计数列、排名列、直接输出且末参数为非空数字常量的聚合后 COALESCE 和固定粒度内连接左侧直接输出的非空分组键，按绑定位置逐行检查后恢复缺失的逻辑非空约束。意外 NULL 或其他 schema 差异会报错。`DORIS_STRICT_WIRE=1` 额外要求原始协议完全匹配。生产编译仍不连接数据库。
