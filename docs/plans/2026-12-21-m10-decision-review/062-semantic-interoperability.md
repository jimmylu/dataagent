# 062 语义互操作评估：S1—S8

M10 决策评审包（[索引](README.md)）。062 状态为 `draft`，S1—S8"按推荐项实现、待 owner 确认"（`specs/062-semantic-interoperability/spec.md:66`）。字段含义见 [058 文件](058-schema-evolution.md)开头。

062 的八项全部影响 M10 导入范围：评估器的判定、草稿与规则目录就是导入的前置检查。

## S1 "无损"的判据

- **决策**：什么算"两侧等价"。
- **当前推荐**：对参考引擎成功返回的结果，本地返回相同的行与值；类型族相同，Decimal 标度相同，精度宽度不计。参考引擎报错的输入不在比较范围内（`specs/062-semantic-interoperability/spec.md:70`）。
- **影响**：`SUM` 在 Spark 以 `p+10` 位为界而本地以 38 位为界，这类只影响报错边界的差异不拒绝。
- **反对意见**：
  - "精度宽度不计"意味着 `decimal(26,2)` 与 `decimal(38,2)` 视为相同（`specs/062-semantic-interoperability/spec.md:44`）。
  - 本地 Decimal 上限 38 位；导入后若再与 Doris 差分，宽度差异可能变成溢出边界差异。本项目与 Doris 的对照目前只做到"适配后对照"（`docs/PROJECT.md:42`）。
  - 备选：要求 Decimal 精度也相同。
- **不改会怎样**：判定标准如上；M10 导入以该标准接受或拒绝。
- **影响 M10 导入范围**：是（直接：决定导入的接受标准）。
- **难以回退**：是。导入并发布后若收紧标准，已导入的模型要回溯复核。
- **若改推荐会触及**：`crates/metric-interop/src/rules.rs`、`crates/metric-interop/src/expression.rs`、`crates/metric-interop/src/lib.rs:85`、`validation/interop/cases.json`、`validation/interop/spark-4.3.0.json`、`docs/semantic-interop.md`；测试 `crates/metric-interop/tests/differential.rs`、`crates/metric-interop/tests/catalog.rs`。
- **依据**：`specs/062-semantic-interoperability/spec.md:39-44,70`；`specs/062-semantic-interoperability/evidence.md:55`（94 条结果的类别分布）。

## S2 结论由什么支撑

- **决策**：`equivalent` 需要什么依据。
- **当前推荐**：只有两侧都执行过并且结果相同的写法才能得到 `equivalent`；只有文档依据的判为 `unverified`（`specs/062-semantic-interoperability/spec.md:71`）。
- **影响**：`1.1` 与 Ossie 目前都得不到 `equivalent`；取得可执行的参考后可放宽。
- **反对意见**：
  - Spark 4.3.0 只接受 `version: 0.1`，`1.1` 报 `INVALID_METRIC_VIEW_YAML`（`specs/062-semantic-interoperability/spec.md:35`），所以 `1.1` 的文档永远停在 `unverified`。
  - Gravitino 2.0.0 保存定义但不计算指标，Ossie 没有执行器（`specs/062-semantic-interoperability/spec.md:62`）。
  - 这条规则把两类格式整体排除在导入之外，直到有可执行的参考。
  - 备选：对 `1.1` 与 Ossie 用"结构与规则检查通过"作为较弱的档位，允许导入但标注未经执行验证。
- **不改会怎样**：只有 `0.1` 的 Metric View 可能得到 `equivalent`；`1.1` 与 Ossie 最多 `unverified`。
- **影响 M10 导入范围**：是（直接：决定 `1.1` 与 Ossie 能否进入导入）。**待 A2**：Metric View 1.1 是否有可执行参考、Apache Ossie 有无可执行引擎。
- **难以回退**：否。按推荐项，导入只接受有执行依据的定义；放宽是向后兼容的。
- **若改推荐会触及**：`crates/metric-interop/src/lib.rs:243-257`、`crates/metric-interop/src/rules.rs:98,114`、`crates/metric-interop/src/unity.rs:217-240`、`crates/metric-interop/src/ossie.rs:197`；测试 `crates/metric-interop/tests/differential.rs`、`crates/metric-interop/tests/samples.rs`。
- **依据**：`specs/062-semantic-interoperability/spec.md:35,62,71,81-85`；`specs/062-semantic-interoperability/evidence.md:46,68`。

## S3 何时给草稿

- **决策**：哪些判定给出本地定义草稿。
- **当前推荐**：仅 `equivalent`（`specs/062-semantic-interoperability/spec.md:72`）。
- **影响**：`unverified` 与 `rejected` 的文档没有草稿，调用者不会把未经证实的转换结果拿去发布。
- **反对意见**：
  - `unverified` 的文档里可能只有一处写法没被执行过（例如 `IN` 列表），其余都验证过；不给草稿意味着导入方要自己重写整份定义。
  - 备选：给"带标注的草稿"，未验证的条目以注释标出，由导入方决定是否接受。草稿文本本身不构成发布。
- **不改会怎样**：只有 `equivalent` 有草稿；M10 导入只能从 `equivalent` 开始。
- **影响 M10 导入范围**：是（直接：草稿是唯一可导入的产物）。
- **难以回退**：否。
- **若改推荐会触及**：`crates/metric-interop/src/lib.rs:257`、`crates/metric-interop/src/unity.rs:148,300-314`；测试 `crates/metric-interop/tests/samples.rs`、`crates/metric-interop/tests/differential.rs`。
- **依据**：`specs/062-semantic-interoperability/spec.md:20,72,81-85,156`；`specs/062-semantic-interoperability/evidence.md:118`。

## S4 参考引擎与配置

- **决策**：差分事实以哪个引擎、哪种配置为准。
- **当前推荐**：Apache Spark 4.3.0，ANSI 模式开启（默认值）（`specs/062-semantic-interoperability/spec.md:73`）。
- **影响**：关闭 ANSI 的部署在除零与溢出上行为不同，本切片未覆盖。
- **反对意见**：
  - 选 Spark 4.3.0 是因为它能执行 Metric View 0.1；它不是 Databricks，`1.1` 的行为可能不同。
  - ANSI 开启使除零报错，与本地"分母为零返回 NULL"判为差异（`specs/062-semantic-interoperability/spec.md:38`）；若参考引擎关闭 ANSI，这一项可能一致。
  - 备选：同时保留 ANSI 关闭的参考结果，对除零单独判定。
- **不改会怎样**：差分事实以 Spark 4.3.0 加 ANSI 为准；`basis` 字段固定为 `differential:apache-spark-4.3.0`。
- **影响 M10 导入范围**：是（直接：参考引擎决定哪些写法算等价）。**待 A2**：`1.1` 的可执行参考与替代路径。
- **难以回退**：否。换引擎要重跑 87 个用例并更新 32 条规则，成本高但可重做。
- **若改推荐会触及**：`validation/interop/cases.json`、`validation/interop/spark-4.3.0.json`、`validation/interop/run_spark.py`、`validation/interop/requirements.lock`、`crates/metric-interop/src/lib.rs:35`、`crates/metric-interop/src/rules.rs`；测试 `crates/metric-interop/tests/differential.rs`。
- **依据**：`specs/062-semantic-interoperability/spec.md:31,38,73,154`；`specs/062-semantic-interoperability/evidence.md:18,42`。

## S5 会话时区

- **决策**：依赖会话时区的写法如何判定。
- **当前推荐**：定义不得依赖会话时区：在两个时区下结果不同的写法一律拒绝（`specs/062-semantic-interoperability/spec.md:74`）。
- **影响**：外部部署恰好使用 UTC 时这些写法其实一致，但定义本身不携带时区，无法确认。
- **反对意见**：
  - `CAST(ts AS DATE)`、`TIMESTAMP '…'`、`DATE_TRUNC` 是最常见的日期维度写法；本地固定按 UTC（`crates/metric-interop/src/rules.rs:70-73`）。
  - Gravitino 2.0.0 真实导出的两份样本都含 `CAST(... AS DATE)`（`crates/metric-interop/tests/fixtures/samples.json` 中 `gravitino/order_metrics.ossie.yaml` 的 `/datasets/0/fields/1`）。
  - 一律拒绝会让大量真实定义无法导入。
  - 备选：导入时由部署方声明会话时区为 UTC 则放行；或在草稿里把时区显式化。本地 024 支持按 UTC 或指定地区取日期（`docs/PROJECT.md:46`）。
- **不改会怎样**：含会话时区依赖的定义判 `rejected`。
- **影响 M10 导入范围**：是（直接）。
- **难以回退**：否。
- **若改推荐会触及**：`crates/metric-interop/src/expression.rs`、`crates/metric-interop/src/rules.rs:70-73`；测试 `crates/metric-interop/tests/differential.rs`、`crates/metric-interop/tests/samples.rs`。
- **依据**：`specs/062-semantic-interoperability/spec.md:45-46,74,107`；`specs/062-semantic-interoperability/evidence.md:51`。

## S6 描述性元数据

- **决策**：描述、标签、`ai_context`、`custom_extensions` 等如何判定。
- **当前推荐**：列为 `dropped`，本切片不单独形成判定档位（`specs/062-semantic-interoperability/spec.md:75`）。
- **影响**：`0.1` 没有这类键；`1.1` 与 Ossie 已因 S2 止于 `unverified`。后续导入切片需决定丢失描述是否阻断。
- **反对意见**：
  - 描述、标签与 `ai_context` 是指标目录的业务资产；导入后丢失等于把"指标目录"退化为"指标 SQL"。
  - 真实样本里 `dropped` 条目很多：`order_metrics` 有 7 条 `metadata.dropped`（`crates/metric-interop/tests/fixtures/samples.json`）。
  - 备选：本地模型增加描述字段；或导入时把描述存到外部引用上。
- **不改会怎样**：`dropped` 不改变判定；M10 导入必须自己决定描述怎么处理。
- **影响 M10 导入范围**：是（直接：决定导入是否保留、是否因描述丢失而阻断）。
- **难以回退**：是。导入时若不保存描述，之后无法从本地恢复。
- **若改推荐会触及**：`crates/metric-interop/src/rules.rs:88`、`crates/metric-interop/src/unity.rs:41`、`crates/metric-interop/src/ossie.rs:31`、`crates/metric-interop/src/lib.rs`；测试 `crates/metric-interop/tests/samples.rs`、`crates/metric-interop/tests/catalog.rs`。
- **依据**：`specs/062-semantic-interoperability/spec.md:60-61,75,94`；`specs/062-semantic-interoperability/evidence.md:128`。

## S7 Ossie 的评估范围

- **决策**：评估器识别哪些 Ossie 形状。
- **当前推荐**：只评估 Gravitino 2.0.0 导出的 `0.2.0.dev0` 形状，单数据集、无关系、`ANSI_SQL` 方言（`specs/062-semantic-interoperability/spec.md:76`）。
- **影响**：多数据集与关系涉及连接粒度，本地没有连接，直接拒绝。
- **反对意见**：
  - 上游 Ossie 的 schema 文档描述的是更新的形状，与 Gravitino 2.0.0 的导出不同，只作背景（`specs/062-semantic-interoperability/evidence.md:70`）。范围锁在 `0.2.0.dev0` 意味着上游演进后评估器不认。
  - 符合 S7 范围的真实样本 `order_metrics`（单数据集、无关系、含 `ANSI_SQL`）仍被判 `rejected`，原因是 `time.session_zone` 与 `division.operator` 两条差异（`crates/metric-interop/tests/fixtures/samples.json`）。S7 的范围限制不是这份样本被拒的原因。
- **不改会怎样**：只有该形状的 Ossie 被评估；其他版本判 `unverified`，多数据集与关系判 `unsupported`。
- **影响 M10 导入范围**：是（直接：决定哪些 Ossie 文档能进入导入）。**待 A2**：Apache Ossie 有无可执行引擎、目标形状。
- **难以回退**：否。
- **若改推荐会触及**：`crates/metric-interop/src/ossie.rs:8-9,151-197`、`crates/metric-interop/src/rules.rs:114-135`；测试 `crates/metric-interop/tests/samples.rs`、`crates/metric-interop/tests/fixtures/`。
- **依据**：`specs/062-semantic-interoperability/spec.md:54-62,76,100-102`；`specs/062-semantic-interoperability/evidence.md:61-70`。

## S8 是否提供入口

- **决策**：评估器是否提供 HTTP、SDK、CLI 入口，以及是否需要令牌。
- **当前推荐**：提供无状态的 HTTP、SDK 与 CLI 入口，不需要令牌，与 `/v1/compile` 相同（`specs/062-semantic-interoperability/spec.md:77`）。
- **影响**：评估不读任何受管数据；若需限制，可在后续切片加权限。
- **反对意见**：
  - 无令牌入口对任何能访问服务的人开放。M10 导入若要求授权，评估入口是导入的前置检查，评估结果（差异条目、草稿）会暴露外部定义的语义。
  - `/readyz` 的 `capabilities` 不含 assess（`specs/062-semantic-interoperability/spec.md:190`），入口存在但未在就绪探针里声明。
  - 备选：评估入口要求令牌；或在导入切片里把评估改为内部调用，不暴露 HTTP。
- **不改会怎样**：`POST /v1/interop/assess` 与 `metric assess` 保持无令牌。
- **影响 M10 导入范围**：是（间接：决定导入前置检查的授权边界，不改变导入覆盖的对象）。
- **难以回退**：否。
- **若改推荐会触及**：`crates/metric-api/src/lib.rs:50,124`、`crates/metric-client/src/lib.rs:105`、`crates/metric-cli/src/main.rs:104`、`crates/metric-cli/src/input.rs`；测试 `crates/metric-api/tests/assess.rs`、`crates/metric-cli/tests/assess.rs`。
- **依据**：`specs/062-semantic-interoperability/spec.md:77,122,136,190`；`specs/062-semantic-interoperability/evidence.md:131-135`。
