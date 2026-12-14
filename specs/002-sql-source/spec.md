# 002 SQL 来源编译

状态为 `implemented`。当前支持显式列投影、别名、WHERE 和一次 INNER 或 LEFT 等值 JOIN。H201—H210 已通过[本地验收](evidence.md)，包括双表内存执行、生产零扫描、语法与预算边界和 HTTP 与 CLI 跨入口一致性。

本切片扩展了 [001 的来源合同](../001-semantic-compile/spec.md#目标与边界)。订单表只有客户编号时，指标作者可以在 `source` 中关联客户表，按地区统计收入，同时让消费查询只看到公开的地区和度量。[Rust 设计的 S03](../../docs/plans/2026-12-11-semantic-layer-rust-design.md) 中的来源子查询由 021 扩展，来源 CTE 由 022 扩展。

## 合同增量

沿用 001 的 `POST /v1/compile`、`metric compile` 两种输入模式、YAML 0.1、请求内 catalog、PG 方言、语义 profile 和错误结构。仅扩展 YAML 的 `source` 文本。表名来源继续返回 `capability_set = "semantic_compile_v1"`。SQL 来源成功时返回 `"semantic_compile_sql_source_v1"`，让调用方能区分本次使用的能力。响应字段、退出码、健康检查和就绪能力保持不变。

Rust 库增加 `compile_with_sources(&CompileRequest, &BTreeMap<usize, Arc<dyn TableProvider>>)`，返回 `Result<CompiledQuery, CompileError>`。键为 `catalog.tables` 的零基索引，仅校验引用的表。`compile_with_source` 仍将唯一的 provider 用于 FROM 的第一张表。按 FROM 顺序校验，缺少 provider 时返回 `INVALID_REQUEST/request`，路径为 `/catalog/tables/{索引}`，物理 schema 不符则定位到该表的 `/columns`。生产 `compile` 仍只使用请求元数据。

以下请求可直接用作 CLI stdin 或 HTTP 正文。数据行只供测试使用。

```json
{
  "input_dialect": "postgresql",
  "semantic_profile": "metric_pg@1",
  "metric_view": {
    "name": "sales_metrics",
    "definition": "version: 0.1\nsource: |\n  SELECT c.region AS area, s.amount AS net\n  FROM sales AS s LEFT JOIN customers AS c ON s.customer_id = c.customer_id\n  WHERE s.posted = TRUE\nfilter: net IS NULL OR net >= 0\ndimensions: [{name: region, expr: area}]\nmeasures: [{name: revenue, expr: SUM(net)}, {name: orders, expr: COUNT(*)}, {name: priced, expr: COUNT(net)}]\n"
  },
  "catalog": {
    "tables": [
      {"name": "sales", "columns": [
        {"name": "customer_id", "type": "int64", "nullable": true},
        {"name": "amount", "type": "int64", "nullable": true},
        {"name": "posted", "type": "boolean", "nullable": false}
      ]},
      {"name": "customers", "columns": [
        {"name": "customer_id", "type": "int64", "nullable": true},
        {"name": "region", "type": "utf8", "nullable": false}
      ]}
    ]
  },
  "query": "SELECT region, MEASURE(revenue) AS total, MEASURE(orders) AS orders, MEASURE(priced) AS priced FROM sales_metrics GROUP BY region ORDER BY region ASC NULLS LAST"
}
```

成功返回 HTTP 200 或 CLI 退出 0。`output_schema` 按顺序为 `region:utf8` 可空、`total:int64` 可空、`orders:int64` 非空、`priced:int64` 非空。`logical_plan` 展示包含两张表及左连接的已绑定计划，`diagnostics` 为空。生产编译只读取请求内元数据，不扫描、执行或返回数据行。

## 来源语法和作用域

[023](../023-sql-source-union/spec.md) 在来源顶层允许一次 UNION，以下 SELECT 规则分别适用于两个分支。

1. 对完整标量先尝试多段表名，成功即沿用 001，即使 catalog 查无此表也不再尝试 SQL。否则按 PG 解析完整输入，只接受一条顶层 `SELECT`，允许末尾有一个分号。YAML 单行和块标量等价。
2. `FROM` 引用一张表，可再用一次 `JOIN`、`INNER JOIN` 或 `LEFT [OUTER] JOIN` 引用另一张不同的表。按 SQL 中出现顺序逐表应用 001 的全名匹配和整表列校验。保留 001 的视图名冲突检查。不存在默认 schema、外部文件扫描、表函数、会话表或视图递归展开。
3. 每张表可取别名，省略时以表名最后一段限定列。显式别名遮蔽原表名。限定名在本层必须唯一。列可写 `列` 或 `限定名.列`，未限定时必须恰好命中一张表。不带引号的标识符折为小写，双引号精确匹配。表和投影别名均可省略 AS，折叠后沿用 001 的名称规则。
4. `ON` 只接受一次两侧不同表的同类型列相等比较，两个引用均须限定，可交换左右顺序。NULL 键互不匹配。保留每一对匹配行，包括重复键。左连接对未匹配左行补一行右侧 NULL，右表投影列一律可空。内连接保留输入列可空性。过滤不收窄 schema。
5. 可选 `WHERE` 复用 001 的谓词子集，作用于连接完成后的输入列。`SELECT` 仅投影列，可取别名，按书写顺序产生唯一列名。投影别名仅供外层使用，不可在同层 `WHERE`、`ON` 或其他投影中引用。所有投影都要绑定，包括定义未使用的列。
6. 定义的 filter、维度和度量仅绑定来源投影后的非限定列。消费查询仍只看公开维度与度量。示例中的 `s.amount` 只在来源内可见，`net` 只在定义内可见。执行顺序为连接 → 来源 WHERE → 投影 → 定义 filter → 消费 WHERE → 001 的聚合、输出、排序与 LIMIT。

[021](../021-sql-source-derived-tables/spec.md) 允许带别名的受限 SELECT 子查询。[022](../022-sql-source-cte/spec.md) 允许顶层非递归 WITH，同一 CTE 可重复引用，同一 catalog 索引可复用 `compile_with_source` 的 provider。其余语法均拒绝，包括外层括号包裹的查询、星号、计算列、聚合、MEASURE、SELECT DISTINCT、无 FROM、逗号连接、直接物理表自连接、分支内多次 JOIN、USING、表达式子查询、其他集合操作、窗口、排序、分页、锁定、SELECT INTO、DDL、DML 和多语句。消费查询仍不支持 JOIN。目录持久化、DDL 管理、目标 SQL、后端执行、跨引擎关联、自动去重或粒度修正均在范围外。

## 错误与预算

以下失败均为 HTTP 422，CLI 退出 2，错误 JSON 写 stderr。默认 `stage=definition`、`path=/metric_view/definition/source`。继承 001 其余错误优先级和传输预算。先检查来源尺寸与解析深度，再检查 AST 形状和投影数量，接着按 FROM 顺序解析表与别名，然后依次绑定 ON、WHERE、投影。最后校验视图名冲突、定义字段和消费查询。

| 情形 | code | 其他定位 |
|---|---|---|
| 空白来源 / 无法解析 | `INVALID_DEFINITION` / `SQL_PARSE_ERROR` | 默认 |
| 可解析但超出白名单，含非等值 ON、同侧 ON、未限定的 ON 操作数 | `UNSUPPORTED_SYNTAX` | 默认 |
| 表不存在，限定名不存在或已被遮蔽 | `UNKNOWN_RELATION` | 默认 |
| 列不存在 | `UNKNOWN_FIELD` | 默认 |
| 未限定列有歧义、别名非法、限定名或输出列重名 | `INVALID_DEFINITION` | 默认 |
| 连接键或谓词类型不匹配 | `TYPE_ERROR` | 默认 |
| 被引用表非法、重复或列类型不支持 | `INVALID_CATALOG` / `UNSUPPORTED_TYPE` | `catalog`，指向实际 catalog 表或列字段，重复表指向第二个 name |
| 来源超过 16 KiB、表达式深度超过 64、投影超过 128 列 | `RESOURCE_LIMIT` | `request`，来源路径 |
| 任一被引用表超过 128 列 | `RESOURCE_LIMIT` | `request`，`/catalog/tables/{索引}/columns` |

来源尺寸按 YAML 解码后的 UTF-8 字节数计。表达式深度包含叶节点，每层括号和每个 `NOT` 各增加一层。投影列上限按显式输出项计，输入列上限逐表计。超过一次 JOIN 是语法超范围。定义或消费查询越界引用继续定位到具体定义字段或 `/query`。不新增数据库连接、运行时数据探测或 SQL 透传。

## 验收

按示例列顺序，`sales` 为 `(1,10,true), (1,-2,true), (2,20,true), (3,7,true), (NULL,5,true), (1,100,false), (2,NULL,true)`。`customers` 为 `(1,'east'), (2,'west'), (NULL,'ghost')`。下表为人工预期。执行类场景用测试内存表执行实际编译出的计划。错误逐项断言 `code/stage/path`。

| ID | 可观察结果 |
|---|---|
| H201 | 单表 `SELECT amount AS net FROM sales WHERE posted = TRUE`，删去维度并全局查询三个度量。定义 filter 后结果为 `(42,5,4)`。单行、块标量、末尾分号等价。`compile_with_source` 的 provider 必须匹配 catalog 中 sales 的完整物理 schema。仅提供投影列 net 时返回 `INVALID_REQUEST/request`，路径为 `/catalog/tables/{实际索引}/columns`。 |
| H202 | 示例按序得到 `('east',10,1,1), ('west',20,2,1), (NULL,12,2,2)`，无 ghost 组。改为 INNER JOIN 或 JOIN 后仅保留前两组，region 非空。交换 ON 两端结果不变。 |
| H203 | 追加第二个 `(1,'east')` 后 east 为 `(20,2,2)`。右表为空时左连接只得 `(NULL,42,5,4)`，内连接分组无行，全局为 `(NULL,0,0)`。 |
| H204 | 示例消费 WHERE 加 `region IS NULL` 只得 NULL 组。改在来源 WHERE 追加 `AND c.region IS NULL` 也只得 NULL 组。将定义 filter 改为 `amount >= 0` 报 `UNKNOWN_FIELD/definition`，路径 `/metric_view/definition/filter`。消费访问 net、消费直接 FROM sales 分别报 `UNKNOWN_FIELD`、`UNKNOWN_RELATION`，均为 `query_bind` 和 `/query`。 |
| H205 | 多段表名、限定别名、大小写折叠和精确引号按合同绑定。未限定的 customer_id、重复表别名、重复输出列均报 `INVALID_DEFINITION`。被遮蔽的限定名报 `UNKNOWN_RELATION`。WHERE 引用投影名或多投影一个未使用的未知列报 `UNKNOWN_FIELD`。 |
| H206 | 右表缺失报 `UNKNOWN_RELATION`。重复右表、右表重复列、未投影的右表列类型不支持定位到实际 catalog 索引。未引用的坏表不影响编译。连接键类型不一致报 `TYPE_ERROR`。调换 catalog 顺序结果不变。库测试注入缺失或 schema 不符的 provider 时，按[计划](plan.md)断言对应表的 `INVALID_REQUEST/request`。 |
| H207 | 语法损坏与白名单拒绝分开断言，覆盖每类禁用语法，尤其是多语句、表函数、嵌套查询、额外 JOIN 和带附加条件的 ON。消费查询 JOIN 继续拒绝。 |
| H208 | 来源 16 KiB、谓词深度 64、单表 128 列和投影 128 项各自压线通过，超一单位按合同拒绝。两张表各 128 列且仅投影两列通过。深嵌套输入不得导致栈溢出。 |
| H209 | 生产计划包含两张不同的 schema-only 表，编译及生成响应后两者扫描计数均为 0，逐个显式扫描均失败。表名来源与等价 SQL 来源的输出 schema 和内存执行结果相同，能力标识按来源区分。 |
| H210 | 同一示例经 HTTP、CLI stdin、请求文件及分文件模式得到相同成功合同。缺右表和重复投影的错误三元组一致，CLI 退出码、输出流正确。真实本机 HTTP 与 CLI 另做冒烟。 |
