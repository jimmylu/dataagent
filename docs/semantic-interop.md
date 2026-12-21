# 语义互操作支持矩阵

外部语义定义能不能等价地搬进本地模型，由评估器按下表的规则给出判定。评估器只读、无状态：不导入、不发布、不访问外部目录或任何后端。规格见 [062](../specs/062-semantic-interoperability/spec.md)，实测记录见其 [evidence.md](../specs/062-semantic-interoperability/evidence.md)。

## 入口

| 入口 | 用法 |
|---|---|
| HTTP | `POST /v1/interop/assess`，`Content-Type: application/json`，请求体不超过 256 KiB，不需要令牌 |
| CLI | `bin/metric assess --format <格式> --document <文件> [--catalog <文件>]`，或 `bin/metric assess --request <文件>`；`-` 表示标准输入 |
| Rust SDK | `metric_client::Client::assess(body)` |

请求体：

```json
{
  "format": "unity_metric_view",
  "document": "version: 0.1\nsource: main.shop.orders\nmeasures:\n  - name: revenue\n    expr: SUM(amount)\n",
  "catalog": {"tables": [{"name": "main.shop.orders", "columns": [{"name": "amount", "type": "decimal(12,2)", "nullable": false}]}]}
}
```

- `format`：`unity_metric_view`（Unity Catalog 与 Spark 的 Metric View YAML，版本 `0.1` 与 `1.1`）或 `ossie`（Gravitino 2.0.0 导出的 Apache Ossie `0.2.0.dev0`，YAML 或 JSON）。
- `document`：外部定义原文，不超过 64 KiB。不接受锚点、别名、显式 tag、多文档、重复键与非文本键。
- `catalog`：可选，形状与 `/v1/compile` 的 `catalog` 相同。不提供时至多得到 `unverified`。

应答：

```json
{
  "format": "unity_metric_view",
  "version": "0.1",
  "basis": "differential:apache-spark-4.3.0",
  "verdict": "equivalent",
  "findings": [],
  "draft": "version: 0.1\nsource: \"main.shop.orders\"\nmeasures:\n  - name: revenue\n    expr: \"SUM(amount)\"\n"
}
```

CLI 把应答写到标准输出并以 0 退出，判定为 `rejected` 也是一次成功的评估。输入错误与 HTTP 4xx 退出 2，服务不可达与 HTTP 5xx 退出 1，错误体与 `metric compile` 相同。

## 判定

| 判定 | 含义 | 草稿 |
|---|---|---|
| `equivalent` | 没有任何条目：每种写法都在已验证集合内，草稿通过了本地模型校验 | 有 |
| `unverified` | 没有已知差异，但缺少执行依据或本地校验 | 无 |
| `rejected` | 至少一条 `divergent` 或 `unsupported` | 无 |

| 条目种类 | 含义 | 对判定的影响 |
|---|---|---|
| `divergent` | 两侧执行过，结果不同 | `rejected` |
| `unsupported` | 本地无法表达，或草稿没有通过本地校验 | `rejected` |
| `unverified` | 没有执行依据 | `unverified` |
| `dropped` | 不影响结果的声明或描述，本地没有对应位置 | 不改变判定 |

`basis` 说明结论的来源：`unity_metric_view` 是与 Apache Spark 4.3.0（ANSI 开启）的差分执行，`ossie` 只有 Gravitino 2.0.0 的接口行为可作依据，没有执行器，因此 Ossie 文档至多得到 `unverified`，也不生成草稿。版本 `1.1` 的 Metric View 同理：Spark 4.3.0 只接受 `0.1`。

条目的 `rule` 是稳定的机器合同，`path` 是指向外部文档的 JSON Pointer。`message` 只供阅读，不要按它分支。

## 规则

差分用例一栏是 [`validation/interop/cases.json`](../validation/interop/cases.json) 中钉住该规则的用例；没有用例的规则由 [`crates/metric-interop/tests/fixtures/`](../crates/metric-interop/tests/fixtures/) 的样本覆盖。下表与代码里的规则目录由测试逐行核对。

| 规则 | 种类 | 适用格式 | 含义 | 差分用例 |
|---|---|---|---|---|
| `division.operator` | divergent | unity_metric_view、ossie | 除法的结果类型、舍入与除零行为不同 | ratio_int64、ratio_int64_zero、ratio_decimal、ratio_decimal_zero、ratio_decimal_count、dim_int_division |
| `aggregate.avg` | divergent | unity_metric_view、ossie | AVG 只在参数是精度不超过 34 的 Decimal 列时一致 | avg_int64 |
| `decimal.scale` | divergent | unity_metric_view、ossie | Decimal 算术的标度可能超过 6，结果精度超过 38 时两侧的标度不同 | dim_decimal_scale |
| `time.session_zone` | divergent | unity_metric_view、ossie | 结果依赖外部会话时区，本地固定按 UTC | time_cast_date、filter_timestamp |
| `time.date_trunc` | divergent | unity_metric_view、ossie | DATE_TRUNC 的结果类型与时区不同 | time_week_timestamp、time_week_date、time_month_date |
| `expression.unverified` | unverified | unity_metric_view、ossie | 写法不在已验证集合内 | aggregate_filter_clause、fn_try_divide、fn_count_if、fn_approx_distinct、fn_trunc_week、dim_concat、dim_simple_case、filter_in_list、filter_between、filter_like、dimension_reference、measure_over_dimension |
| `expression.unparsed` | unsupported | unity_metric_view、ossie | 本地解析器无法解析 | fn_div_operator |
| `name.unsupported` | unsupported | unity_metric_view、ossie | 名称不是 1—63 字节的小写 ASCII 标识符 | name_mixed_case |
| `structure.unknown_key` | unsupported | unity_metric_view、ossie | 该版本没有定义的键 | — |
| `structure.invalid` | unsupported | unity_metric_view、ossie | 必需的键缺失或类型不符 | — |
| `metadata.dropped` | dropped | unity_metric_view、ossie | 描述性元数据在本地没有对应位置 | — |
| `local.validation` | unsupported | unity_metric_view | 草稿没有通过本地模型校验 | aggregate_filter_clause、dim_boolean、fn_try_divide、fn_count_if、fn_approx_distinct、fn_trunc_week、count_literal、min_max_date、min_text、dim_concat、dim_simple_case、filter_in_list、filter_between、filter_like、filter_int_decimal_literal、filter_date_text、filter_timestamp_text、dimension_reference、measure_over_dimension、fn_div_operator |
| `local.unvalidated` | unverified | unity_metric_view | 没有提供 catalog，草稿未经本地模型校验 | — |
| `unity.version_unexecuted` | unverified | unity_metric_view | 该版本没有可执行的参考：Apache Spark 4.3.0 只接受 0.1 | version_1_1 |
| `unity.version_unknown` | unsupported | unity_metric_view | 不认识的版本 | — |
| `unity.joins` | unsupported | unity_metric_view | 1.1 的 joins 没有自动映射，草稿是 0.1 的单一 source 结构 | — |
| `unity.window` | unsupported | unity_metric_view | 窗口度量没有自动映射 | — |
| `unity.parameters` | unsupported | unity_metric_view | 本地模型没有参数 | — |
| `unity.materialization` | dropped | unity_metric_view | 物化配置在本地没有对应位置 | — |
| `unity.source_query` | unverified | unity_metric_view | SQL 来源不是已验证的单表 SELECT 形态 | — |
| `unity.measure_reference` | unverified | unity_metric_view | 0.1 的度量引用度量在参考引擎上建视图失败，没有可对照的结果 | measure_reference |
| `ossie.unexecuted` | unverified | ossie | Ossie 没有可执行的参考：Gravitino 2.0.0 保存定义但不计算指标 | — |
| `ossie.version` | unverified | ossie | 版本不是 Gravitino 2.0.0 导出的 0.2.0.dev0 | — |
| `ossie.datasets` | unsupported | ossie | 本地模型只有单一来源，文档必须恰有一个数据集 | — |
| `ossie.relationships` | unsupported | ossie | 数据集间关系在草稿的单一 source 里没有对应位置 | — |
| `ossie.source` | unsupported | ossie | 来源不是三段的小写标识符 | — |
| `ossie.dialect_missing` | unsupported | ossie | 表达式没有 ANSI_SQL 方言 | — |
| `ossie.dialect_ignored` | dropped | ossie | 其他方言的表达式不参与评估 | — |
| `ossie.unknown_field` | unsupported | ossie | 指标引用的不是已声明的 数据集.字段 | — |
| `ossie.computed_field` | unsupported | ossie | 指标引用了计算字段，本地度量不能引用维度 | — |
| `ossie.datatype` | unsupported | ossie | 本地没有对应的类型 | — |
| `ossie.declaration` | dropped | ossie | 类型、时间维度与键的声明不参与映射，本地类型取自表元数据 | — |

## 已验证的写法

以下写法在 87 个差分用例里两侧的类型与值相同，出现在定义中不产生条目：

- 未加引号的列名；整数与不带指数的小数字面量；不含反斜杠的单引号字符串；`DATE 'yyyy-mm-dd'`。
- `+`、`-`、`*`、`%`，比较，`AND`、`OR`、`NOT`，一元正负，`IS [NOT] NULL`，搜索式 `CASE WHEN`。
- `SUM`、`MIN`、`MAX`（单参数，无 `DISTINCT`），`COUNT(*)`、`COUNT(x)`、`COUNT(DISTINCT x)`，`ROUND(x, 整数字面量)`，`COALESCE`，`UPPER`、`LOWER`。
- `AVG(列)`：仅当提供了 `catalog` 且该列是精度不超过 34 的 Decimal。
- SQL 来源：`SELECT <列名或 *> FROM <表名> [WHERE 条件]`，条件按同样的规则检查。

Decimal 算术按节点推算标度上界：列取 `catalog` 中的标度，乘法为两侧之和，加减与取余取较大者，`AVG` 加 4。任一算术节点的标度超过 6 时记 `decimal.scale`，因为 Spark 在结果精度超过 38 时会把标度缩减到不低于 6 并舍入，本地则保留。精度超过 38 而标度不超过 6 的情形两侧相同（用例 `dim_decimal_wide_product`、`sum_decimal_wide_product`）。

其余写法一律记 `expression.unverified`，哪怕本地能够编译：没有执行过的对照不算依据。

## 依据与复跑

| 资产 | 内容 |
|---|---|
| [`validation/interop/cases.json`](../validation/interop/cases.json) | 一张 12 列的表、87 个定义与查询，每个用例钉住各会话时区的对照类别与应触发的规则 |
| [`validation/interop/spark-4.3.0.json`](../validation/interop/spark-4.3.0.json) | Apache Spark 4.3.0 的 94 条参考结果（时间相关用例在 `UTC` 与 `America/Los_Angeles` 各跑一次） |
| [`validation/interop/run_spark.py`](../validation/interop/run_spark.py) | 生成参考结果的脚本，重跑方式见 [validation/README.md](../validation/README.md) |
| `crates/metric-interop/tests/fixtures/gravitino/` | Gravitino 2.0.0 实际导出的 Ossie 文档 |

94 条对照的类别分布：`same` 52、`same_values` 2（仅 Decimal 精度宽度不同）、`both_fail` 2、`differs` 12、`reference_fails` 2、`local_rejects` 20、`reference_rejects` 1、`both_reject` 3。门禁里的测试只读提交的参考结果，不运行 Spark。

## 限制

- 参考引擎是开源的 Apache Spark 4.3.0，不是 Databricks 托管版；`1.1` 的结构按公开文档识别，未执行。
- 只覆盖 ANSI 开启的配置。关闭 ANSI 的部署在除零与溢出上行为不同。
- 只评估定义，不评估消费查询的方言差异，例如 `ORDER BY` 的 NULL 默认位置。
- 不翻译方言：`try_divide`、`count_if`、`||`、`IN`、`BETWEEN`、窗口度量等不会被改写成本地写法。
- 评估结果不是导入：草稿只是应答里的一段文本，发布仍走既有的目录流程。
