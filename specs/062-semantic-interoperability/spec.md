# 062 语义互操作评估

落实 [ADR-005](../../docs/decisions/005-catalog-providers.md)（2026-12-22 已接受）对 062 的要求：评估外部指标定义与本地模型在过滤、粒度、时间语义、NULL、Decimal 和精确去重上的差异，不能无损映射的项列出差异并拒绝自动转换。承接 [M9 整体设计](../../docs/plans/2026-12-16-m9-unified-catalog/README.md) 第 6 节的 062 `semantic-interoperability`（前置“有真实交换样本”）。[060](../060-gravitino-integration/spec.md) 与 [061](../061-unity-catalog-integration/spec.md) 当作输入，不重新设计。

本切片交付三样东西：一份由两侧实际执行支撑的差分记录，一个按规则目录给出判定的评估器，以及把二者对应起来的[支持矩阵](../../docs/semantic-interop.md)与拒绝样本。评估器只读、无状态，不导入、不发布、不访问外部目录。

## 范围

1. `validation/interop/`：差分用例（一张表、87 个定义与查询）、在 Apache Spark 4.3.0 上执行的参考结果与可重复的运行脚本。
2. 新 crate `metric-interop`：读取外部定义文本，按规则目录给出判定、差异清单与本地定义草稿。接受两种格式：
   - `unity_metric_view`：Unity Catalog 与 Spark 的 Metric View YAML，版本 `0.1` 与 `1.1`。
   - `ossie`：Apache Ossie 文档，形状以 Gravitino 2.0.0 实际导出的 `0.2.0.dev0` 为准，YAML 或 JSON。
3. 入口：`POST /v1/interop/assess`、SDK `Client::assess` 与 `metric assess`。
4. [支持矩阵](../../docs/semantic-interop.md)：每条规则的种类、依据与对应的差分用例；拒绝样本在 `crates/metric-interop/tests/fixtures/`。

## 非目标

- 不导入、不关联、不发布外部定义，不写本地目录，不读 059—061 的同步结果。草稿只是应答里的一段文本。
- 不写回外部目录，不向 Gravitino 导入 Ossie 文档，不生成 Ossie 或 Metric View 文本（本地到外部的方向）。
- 不为 Ossie 文档生成草稿：没有参考执行器，见决定 S3。
- 不翻译方言：`try_divide`、`count_if`、`||`、`IN`、`BETWEEN`、窗口度量等不改写成本地写法。
- 不扩展本地编译器的语法、类型或语义；评估发现的本地缺口只记录。
- 不评估消费查询的方言差异（例如 `ORDER BY` 的 NULL 默认位置）；只评估定义。
- 不把 Spark 加入门禁：参考结果是提交进仓库的夹具，重跑方式见 [validation/README.md](../../validation/README.md)。
- 不接触 Databricks 托管版；`1.1` 只按公开文档识别结构，未执行。

## 实测依据

2026-12-18 在本机取得，完整记录见 [evidence.md](evidence.md)。

**参考引擎**：PyPI 的 `pyspark==4.3.0`（OpenJDK 21，`spark.sql.ansi.enabled` 为默认的 `true`），用 `CREATE VIEW … WITH METRICS LANGUAGE YAML` 建视图后查询。87 个用例、94 条结果（时间相关用例在 `UTC` 与 `America/Los_Angeles` 两个会话时区各跑一次）。**本地**：同一份定义与查询经 `metric_compiler::compile_with_source` 编译，在内存表上执行。

| 观察 | 设计上的处理 |
|---|---|
| Spark 4.3.0 只接受 `version: 0.1`；`1.1` 报 `INVALID_METRIC_VIEW_YAML` | `1.1` 没有可执行的参考，至多判为 `unverified` |
| `0.1` 只有 `version`、`source`、`filter`、`dimensions`、`measures`，条目只有 `name` 与 `expr` | 其余键在 `0.1` 中一律拒绝 |
| 整数 `/`：Spark 返回 double（`7/2` 为 `3.5`），本地行级向零截断（`3`），聚合后为 `decimal(23,4)` | `/` 一律判为有差异 |
| 分母为零：Spark 报 `DIVIDE_BY_ZERO`，本地聚合后的商为 NULL | 同上 |
| Decimal 相除：Spark `decimal(38,16)` 得 `2.5666666666666667`，本地 `decimal(38,6)` 得 `2.566667` | 同上 |
| `AVG(int64)`：Spark double `0.3333333333333333`，本地 `decimal(23,4)` 的 `0.3333`；`AVG(decimal(12,2))` 与 `AVG(decimal(20,10))` 两侧类型与值相同 | `AVG` 只在参数是精度不超过 34 的 Decimal 列时放行 |
| `decimal(20,10)` 自乘：Spark 结果精度超过 38，标度降为 17 并舍入（`1.52415787526596568`），本地保留 20 位（`…567801`） | 算术表达式的标度上界超过 6 时判为有差异 |
| `decimal(30,2)` 自乘、`SUM(decimal(30,2) * decimal(12,2))`：结果精度封顶到 38、标度为 4，两侧类型与值相同；`SUM` 与 `AVG` 作用于 `decimal(30,2)` 列也相同 | 精度超过 38 而标度不超过 6 的算术不记差异 |
| `SUM`、`COUNT`、`COUNT(DISTINCT)`、`MIN`/`MAX`（数值）、`ROUND`、`COALESCE`、`CASE WHEN`、`UPPER`/`LOWER`、整数加减乘与取余、比较与布尔逻辑、`IS NULL`、`DATE '…'`：两侧类型与值相同；溢出两侧都报错 | 进入已验证集合 |
| `SUM(amount) * 100`、`amount * qty`：值相同，Decimal 精度不同（26 对 38，33 对 31） | 视为值相同；精度宽度不计入差异 |
| `CAST(ts AS DATE)`、`DATE_TRUNC('week', ts)`、`TIMESTAMP '…'`：`UTC` 会话下相同，`America/Los_Angeles` 下不同 | 依赖会话时区的写法判为有差异 |
| `DATE_TRUNC('week', date列)`：Spark 返回 timestamp，本地保留 date | `DATE_TRUNC` 判为有差异 |
| 度量里写 `MEASURE(x)`、维度引用维度、度量引用维度：Spark 4.3.0 在建视图时拒绝；本地支持第一种 | `0.1` 中的 `MEASURE()` 判为未执行 |
| `FILTER (WHERE …)`、`try_divide`、`count_if`、`approx_count_distinct`、`div`、`trunc`、`||`、简单 `CASE`、`IN`、`BETWEEN`、`LIKE`、`COUNT(1)`、日期与文本的 `MIN`、布尔维度、大小写混合的名称：Spark 接受，本地拒绝 | 不在已验证集合内；草稿经本地校验后拒绝 |

**Gravitino 2.0.0**（镜像 `apache/gravitino:2.0.0`，摘要 `sha256:db5e6f1b…a96420f7`，`gitCommit` `8c686b88…`）的语义模型接口：

| 观察 | 设计上的处理 |
|---|---|
| 导出的文档版本固定为 `0.2.0.dev0`，根部扁平；表达式是 `expression.dialects[{dialect, expression}]` | 只识别这一形状 |
| 导入时 `version` 接受任意非空文本（`0.1.1`、`0.3.0.dev0`、`9.9` 都成功），再导出仍是 `0.2.0.dev0` | 其他版本文本判为未验证 |
| `semantic_model` 数组、数据集级 `metrics`、根部 `filters` 等键被拒绝（“property is not defined by Apache Ossie”） | 未定义的键判为不支持 |
| 来源必须是三段标识符且对象存在；查询来源与两段名称被拒绝 | 来源只接受三段名称 |
| 表达式文本不解析：乱写的文本、只有 `SNOWFLAKE` 方言、引用未声明字段的指标都导入成功 | 评估器自行检查方言与字段引用 |
| 主键引用未声明字段、未知 `datatype`、指标重名被拒绝；`datatype` 取值为 String、Integer、Decimal、Float、Boolean、Date、Time、DateTime、DateTimeTz、Opaque，Decimal 不带精度与标度 | 类型声明不参与映射；本地没有对应类型的声明判为不支持 |
| `label` 只在字段上被接受；`display_name` 在任何层级都被拒；描述性键出现在 `expression` 与 dialect 条目上也被拒 | 描述性键按层级允许，其余记 `structure.unknown_key` |
| 描述性键的取值有形状要求：`description`、`label` 是字符串，`ai_context` 是字符串或对象，`custom_extensions` 是对象数组；任何键取 null 都被拒（未定义的键取 null 同样是“未定义”） | 形状不符或为 null 记 `structure.invalid` |
| 没有执行接口：Gravitino 保存并分发定义，不计算指标 | Ossie 没有可执行的参考，至多判为 `unverified` |

## 已确认的决定

以下各项 owner 于 2026-12-22 按推荐批准。正文与验收按推荐项展开并已按推荐项实现，规格状态转为 `implemented`。

| 编号 | 决定 | 推荐 | 影响 | 批准 |
|---|---|---|---|---|
| S1 | “无损”的判据 | 对参考引擎成功返回的结果，本地返回相同的行与值；类型族相同，Decimal 标度相同，精度宽度不计。参考引擎报错的输入不在比较范围内 | `SUM` 在 Spark 以 `p+10` 位为界而本地以 38 位为界，这类只影响报错边界的差异不拒绝 | owner 于 2026-12-22 按推荐批准 |
| S2 | 结论由什么支撑 | 只有两侧都执行过并且结果相同的写法才能得到 `equivalent`；只有文档依据的判为 `unverified`，与“未执行不计为通过”的既有约定一致 | `1.1` 与 Ossie 目前都得不到 `equivalent`。取得可执行的参考后可放宽 | owner 于 2026-12-22 按推荐批准 |
| S3 | 何时给草稿 | 仅 `equivalent` | `unverified` 与 `rejected` 的文档没有草稿，调用者不会把未经证实的转换结果拿去发布 | owner 于 2026-12-22 按推荐批准 |
| S4 | 参考引擎与配置 | Apache Spark 4.3.0，ANSI 模式开启（默认值） | 关闭 ANSI 的部署在除零与溢出上行为不同，本切片未覆盖 | owner 于 2026-12-22 按推荐批准 |
| S5 | 会话时区 | 定义不得依赖会话时区：在两个时区下结果不同的写法一律拒绝 | 外部部署恰好使用 UTC 时这些写法其实一致，但定义本身不携带时区，无法确认 | owner 于 2026-12-22 按推荐批准 |
| S6 | 描述性元数据 | 列为 `dropped`，本切片不单独形成判定档位 | `0.1` 没有这类键；`1.1` 与 Ossie 已因 S2 止于 `unverified`。后续导入切片需决定丢失描述是否阻断 | owner 于 2026-12-22 按推荐批准 |
| S7 | Ossie 的评估范围 | 只评估 Gravitino 2.0.0 导出的 `0.2.0.dev0` 形状，单数据集、无关系、`ANSI_SQL` 方言 | 多数据集与关系涉及连接粒度，本地没有连接，直接拒绝 | owner 于 2026-12-22 按推荐批准 |
| S8 | 是否提供入口 | 提供无状态的 HTTP、SDK 与 CLI 入口，不需要令牌，与 `/v1/compile` 相同 | 评估不读任何受管数据。若需限制，可在后续切片加权限 | owner 于 2026-12-22 按推荐批准 |

## 判定

| 判定 | 含义 | 草稿 |
|---|---|---|
| `equivalent` | 没有任何差异条目：文档里的每种写法都在已验证集合内，并且草稿通过了本地模型校验 | 有 |
| `unverified` | 没有已知差异，但缺少执行依据或本地校验 | 无 |
| `rejected` | 至少一条 `divergent` 或 `unsupported` | 无 |

差异条目的种类：

| 种类 | 含义 | 对判定的影响 |
|---|---|---|
| `divergent` | 两侧执行过，结果不同 | `rejected` |
| `unsupported` | 本地无法表达，或草稿没有通过本地校验 | `rejected` |
| `unverified` | 没有执行依据 | `unverified` |
| `dropped` | 不影响结果的声明或描述，本地没有对应位置 | 不改变已有判定；与其他条目同时出现 |

规则目录共 32 条，标识、种类、适用格式、依据与对应用例见[支持矩阵](../../docs/semantic-interop.md)。规则标识是稳定的机器合同；`message` 不作为匹配依据。

## 评估规则

条目按固定顺序产生：版本、根部的键（按文档顺序）、来源、过滤、维度、度量，最后是草稿的本地校验。Ossie 文档的首条恒为 `ossie.unexecuted`。

Ossie 的键按层级校验是否定义：根部、数据集与指标接受 `description`、`ai_context`、`custom_extensions`，字段另接受 `label`，`expression` 与 dialect 条目不接受描述性键。未定义的键记 `structure.unknown_key`；值为 null 或描述性键的取值形状不符记 `structure.invalid`。

**表达式**。用本地的 SQL 解析器（PostgreSQL 方言）读取，逐节点对照已验证集合：

- 放行：未加引号的 ASCII 标识符；整数与不带指数的小数字面量；不含反斜杠的单引号字符串；`DATE 'yyyy-mm-dd'`；`+`、`-`、`*`、`%`、比较、`AND`、`OR`、`NOT`、一元正负、`IS [NOT] NULL`、搜索式 `CASE`；`SUM`、`MIN`、`MAX`（单参数，无 `DISTINCT`）、`COUNT(*)`、`COUNT([DISTINCT] x)`、`ROUND(x, 无符号整数字面量)`、`COALESCE`、`UPPER`、`LOWER`。
- `/` 记 `division.operator`；`CAST(… AS DATE)` 与 `TIMESTAMP '…'` 记 `time.session_zone`；`DATE_TRUNC` 记 `time.date_trunc`。
- `AVG`：参数是来源表中精度不超过 34 的 Decimal 裸列时放行，否则（包括没有 `catalog`）记 `aggregate.avg`。
- 标度：逐节点推算值的标度上界。列取 `catalog` 中的 Decimal 标度（非 Decimal 为 0），小数字面量取小数位数，乘法为两侧之和，加、减与取余取较大者，`SUM`、`MIN`、`MAX`、`ROUND` 传递参数的标度，`AVG` 为参数标度加 4，`COALESCE` 与 `CASE` 取各分支的最大值，其余为 0。任一算术节点的上界超过 6 且来源列已知时记 `decimal.scale`。
- `MEASURE(x)`：`0.1` 的度量里记 `unity.measure_reference`；`1.1` 的度量里不单独记（文档已因版本止于 `unverified`）；其他位置记 `expression.unverified`。
- 来源列已知而标识符不是其中一列：记 `expression.unverified`。没有 `catalog`、`catalog` 中没有来源表、或 SQL 来源不是已验证形态时，来源列视为未知，不判标度也不报未知列。
- 其余能解析的写法记 `expression.unverified`；不能解析的记 `expression.unparsed`。

**SQL 来源**。已验证的形态只有 `SELECT <列名或 *>… FROM <表名> [WHERE 条件]`：投影是裸列名或 `*`，表名是不带别名的标识符，没有其他子句；条件按表达式规则检查，条目的路径为 `/source`。别名、计算列、限定列、`DISTINCT`、连接、子查询、分组等记 `unity.source_query`。

**本地校验**。提供了 `catalog` 且草稿可以构造时，草稿经 `metric_compiler::validate_model` 校验；失败记 `local.validation`，路径映射回外部文档。`catalog` 自身不合法是请求错误而不是条目。没有提供 `catalog` 而草稿可以构造时记文档级的 `local.unvalidated`。Ossie 不生成草稿，`catalog` 只用于 `AVG`、标度与未知列的判断。

各格式的结构规则（哪些键属于哪个版本、数据集与方言的要求）见[支持矩阵](../../docs/semantic-interop.md)的规则表与 `crates/metric-interop/tests/fixtures/samples.json` 的样本期望。

## 输入

`POST /v1/interop/assess`，`Content-Type: application/json`，请求体不超过 256 KiB，不需要令牌。

```json
{
  "format": "unity_metric_view",
  "document": "version: 0.1\nsource: main.shop.orders\n…",
  "catalog": {"tables": [{"name": "main.shop.orders", "columns": [{"name": "amount", "type": "decimal(12,2)", "nullable": false}]}]}
}
```

- `format`：`unity_metric_view` 或 `ossie`。
- `document`：外部定义的原文，不超过 64 KiB。YAML 不接受锚点、别名、显式 tag、多文档、重复键与非文本键；嵌套不超过 16 层，节点不超过 4096 个。JSON 文本作为 YAML 的流式写法读取，两种格式都接受。
- `catalog`：可选，与 `/v1/compile` 的 `catalog` 相同。提供时用其中的列判断 `AVG`、标度与未知列，草稿可以构造时再经本地模型校验；不提供时至多判为 `unverified`。`null` 等同于不提供。

CLI：`metric assess --format <格式> --document <文件> [--catalog <文件>]`，或 `metric assess --request <文件>`；`-` 表示标准输入。环境变量与 `metric compile` 相同。

## 输出

```json
{
  "format": "unity_metric_view",
  "version": "0.1",
  "basis": "differential:apache-spark-4.3.0",
  "verdict": "rejected",
  "findings": [
    {"rule": "division.operator", "kind": "divergent", "path": "/measures/1/expr", "message": "…"}
  ],
  "draft": null
}
```

- `version`：文档声明的版本文本；缺失时为 `null`。
- `basis`：`unity_metric_view` 为 `differential:apache-spark-4.3.0`，`ossie` 为 `specification:gravitino-2.0.0`。
- `findings`：按“评估规则”一节的固定顺序排列，同一规则在同一路径只出现一次。`path` 是指向外部文档的 JSON Pointer；文档级条目为空串。
- `draft`：`equivalent` 时是本地定义文本（`version: 0.1`，键的顺序固定），否则为 `null`。

CLI 成功时把应答写到标准输出并以 0 退出；判定为 `rejected` 也是成功的评估。

## 错误

沿用 `/v1/compile` 的错误体 `{"error": {"code", "stage", "path", "message"}}`。

| 情形 | 状态 | `code` | `stage` | `path` |
|---|---|---|---|---|
| 不是 `application/json` | 415 | `INVALID_REQUEST` | `request` | 空 |
| 请求体超过 256 KiB | 413 | `RESOURCE_LIMIT` | `request` | 空 |
| JSON 形状不符、未知键、未知 `format` | 400 | `INVALID_REQUEST` | `request` | 空 |
| `document` 超过 64 KiB、嵌套或节点超限 | 422 | `RESOURCE_LIMIT` | `definition` | `/document` |
| `document` 读不成映射：语法错误、锚点、别名、tag、多文档、重复键、根不是映射 | 422 | `INVALID_DEFINITION` | `definition` | `/document` |
| `catalog` 不合法 | 422 | 本地校验给出的码 | `catalog` | 本地校验给出的路径 |
| 并发已满 | 503 | `COMPILER_BUSY` | `request` | 空 |

文档能读成映射之后的任何问题都是差异条目而不是错误：缺 `source`、键的类型不对、表达式无法解析，都得到 `rejected` 与对应规则。

## 验收

| ID | 可观察结果 |
|---|---|
| H6201 | 差分对照：`cases.json` 的每个用例在每个会话时区下，本地执行结果与 `spark-4.3.0.json` 的对照类别等于用例里钉住的类别（`same`、`same_values`、`both_fail`、`differs`、`reference_fails`、`local_rejects`、`reference_rejects`、`both_reject`）。参考结果声明的引擎为 Apache Spark 4.3.0 且 ANSI 开启，结果条数与用例的时区数一致 |
| H6202 | Metric View 评估与差分一致：把每个用例的定义交给评估器，条目的规则集合等于用例里钉住的集合。判为 `equivalent` 的用例在所有时区的类别只能是 `same`、`same_values` 或 `both_fail`，并且草稿经本地编译执行后与参考结果相同；类别含 `differs` 或 `reference_fails` 的用例必有 `divergent` 条目；类别含 `local_rejects` 的用例判为 `rejected`；参考引擎拒绝而本地接受的用例判为 `unverified`。不提供 `catalog` 时没有任何用例得到 `equivalent` |
| H6203 | Metric View 的结构：`1.1` 的 `joins`、`window`、`parameters`、`materialization` 与描述性键各自对应规则；`fields` 等同 `dimensions`；未知版本、未知键、缺失或类型错误的键、非法名称、SQL 来源的各种形态、`AVG` 与标度规则随 `catalog` 的变化，判定与条目逐项符合；文档读取的每一种错误返回规定的码与路径 |
| H6204 | Ossie 评估：Gravitino 2.0.0 真实导出的四份样本（两个模型各有 YAML 与 JSON 两种编码）与每个拒绝样本的判定和条目逐项符合；YAML 与 JSON 两种编码的同一模型得到相同结果；没有任何 Ossie 文档得到 `equivalent` 或草稿 |
| H6205 | 规则目录与支持矩阵：规则标识唯一；每条规则引用的用例存在且类别与规则种类相符；每条规则至少被一个用例或拒绝样本触发；[支持矩阵](../../docs/semantic-interop.md)列出的规则标识与种类同目录完全一致 |
| H6206 | HTTP 入口：成功应答的键集合与取值、错误表的每一行、并发满时的 503 |
| H6207 | CLI 与 SDK：`metric assess` 的两种输入方式经真实 `metric-server` 得到与 HTTP 相同的应答；判定为 `rejected` 时退出码为 0；输入错误退出码为 2 且标准输出为空 |

## 兼容

- 新增路由、SDK 方法与 CLI 子命令；`/readyz` 的 `capabilities` 不变，既有入口的行为不变。
- 不改数据库格式，不改部署配置。回退到 061 的版本即移除入口，没有需要清理的状态。
- 规则目录随差分证据扩充：新增规则、把 `unverified` 收紧为 `divergent` 或放宽为已验证，都要先更新用例与参考结果。
