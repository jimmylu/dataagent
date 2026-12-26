# 证据

## 验证记录

| 项目 | 结果 |
|---|---|
| 门禁 `python3 scripts/check.py` | 退出码 0；九阶段全部通过，`cargo test --workspace --all-features --locked` 通过 307 项、失败 0 项 |
| 差分对照 | 87 个用例、94 条结果；对照类别与 `validation/interop/cases.json` 钉住的值逐条相同 |
| 样本 | 61 个：`unity_metric_view` 33 个评估样本加 1 个 catalog 错误样本，`ossie` 27 个 |
| 变异核对 | 26 项，全部使对应验收失败，见下文 |

## 环境

| 组件 | 版本 |
|---|---|
| 主机 | macOS 15.7.7，x86_64 |
| Rust | rustc 1.98.1、cargo 1.98.1 |
| 参考引擎 | PyPI `pyspark==4.3.0`（`py4j==0.10.9.9`），Python 3.12.14，OpenJDK 21.0.10，`spark.sql.ansi.enabled` 保持默认 `true` |
| 本地引擎 | 工作区的 DataFusion 55.2.0，经 `metric_compiler::compile_with_source` 编译后在内存表上执行 |
| Gravitino | 镜像 `apache/gravitino:2.0.0`，摘要 `sha256:db5e6f1be8b43ce47c1e37b04149d38799c24bc7576b6283bad715a6a96420f7`，`gitCommit` `8c686b88569e9416f5802cc2d53ba4763fde094a` |
| Doris | 镜像 `apache/doris:all-in-one-4.1.3`，摘要 `sha256:4d3aef8f4fe63f6e32b493b4fd7b2a682d19e2c800d1d812131e67aaba0d212a` |
| Docker | 29.9.3 |

参考引擎虚拟环境与 Gravitino 探测脚本在仓库之外，没有提交。重跑参考结果的命令见 [validation/README.md](../../validation/README.md)。

提交资产的 SHA-256：

| 文件 | SHA-256 |
|---|---|
| `validation/interop/cases.json` | `ded204ce3996e28760e55607f89167c43bb5414eb5abf102607c483af3def4d0` |
| `validation/interop/spark-4.3.0.json` | `9ed50a69440a0620211cba937fb9400c3e5e418bbcd3ef9ab6a0667c93995282` |
| `validation/interop/run_spark.py` | `b7a1764cf38e519b0dc417b2f05f99067f1c38fa3058aa644431148b920e842a` |
| `validation/interop/requirements.lock` | `6e678804a54b80a142b93239927286e65a0d8e391765ae957202f2431d23ffc9` |
| `crates/metric-interop/tests/fixtures/samples.json` | `60e0d52ce15bde484958fa01506221de04fffeb0e4416bafb40cb1e68b09bb51` |
| `crates/metric-interop/tests/fixtures/gravitino/order_metrics.ossie.yaml` | `2bf82c05de585b9667041854a15188f6ac51c348a79d91a16fc22adccbc570e1` |
| `crates/metric-interop/tests/fixtures/gravitino/order_metrics.ossie.json` | `27bbb3186abddc6cfc0a8dd5860bc94c8bf42ebf6c74f534fe186d0b97f48ff4` |
| `crates/metric-interop/tests/fixtures/gravitino/sales_model.ossie.yaml` | `ca0335462a3ae04b77ade24cf074a48bec67f273a7845d8f53fc91cc860f34e0` |
| `crates/metric-interop/tests/fixtures/gravitino/sales_model.ossie.json` | `0a38bed3f0a9d7c825d8c1b49380269ac4b6252246140fd9cb816cb5dc95a7f4` |

## 实测行为

**Spark 4.3.0 对 Metric View 的执行**（`run_spark.py` 在 `validation/interop/cases.json` 上运行，退出码 0，输出 `cases=87 results=94`）：

| 观察 | 证据 |
|---|---|
| Spark 4.3.0 只接受 `version: 0.1`；`1.1` 报 `INVALID_METRIC_VIEW_YAML` | 用例 `version_1_1` 的类别 `reference_rejects` |
| 整数 `/`、Decimal 相除、除零的结果类型或舍入与本地不同 | `division` 主题 7 条：3 条 `differs`、2 条 `reference_fails`、2 条 `local_rejects` |
| `AVG(int64)` 两侧类型与值不同 | `avg_int64` 为 `differs` |
| `decimal(20,10)` 自乘：Spark 标度降为 17 并舍入（`1.52415787526596568`），本地保留 20 位 | `dim_decimal_scale` 为 `differs` |
| `decimal(30,2)` 自乘与 `SUM(decimal(30,2) * decimal(12,2))`：精度封顶到 38、标度 4，两侧相同；`SUM`、`AVG` 作用于 `decimal(30,2)` 列也相同 | 新增的 4 个用例均为 `same`；原 90 条结果重跑后逐条不变 |
| 依赖会话时区的写法在 `UTC` 与 `America/Los_Angeles` 下结论相反 | `time` 主题 12 个用例的 19 条结果中 6 条 `differs`；7 个用例在两个时区各跑一次 |
| Spark 接受而本地拒绝的写法（`FILTER (WHERE …)`、`try_divide`、`count_if`、`IN`、`BETWEEN`、`LIKE` 等） | 20 条 `local_rejects` |
| Spark 在建视图时拒绝度量引用度量、维度引用维度、度量引用维度 | `composition` 主题：1 条 `reference_rejects`、2 条 `both_reject` |

94 条结果的类别分布：`same` 52、`same_values` 2、`both_fail` 2、`differs` 12、`reference_fails` 2、`local_rejects` 20、`reference_rejects` 1、`both_reject` 3。

**Gravitino 2.0.0 的语义模型接口**（容器 `metric-probe-gravitino` 与 `metric-probe-doris` 在独立网络 `metric-probe-062` 中，脚本经其 REST 接口建模型、导出再导入）：

| 观察 | 证据 |
|---|---|
| 导出的文档版本固定为 `0.2.0.dev0`，根部扁平，表达式是 `expression.dialects[{dialect, expression}]` | 提交的两份 YAML 与两份 JSON 导出 |
| 导入时 `version` 接受任意非空文本，再导出仍是 `0.2.0.dev0` | 探测脚本的第二轮输出 |
| 未定义的键（`semantic_model`、数据集级 `metrics`、根部 `filters`）、查询来源、两段名称、未知 `datatype`、指标重名被拒 | 同上 |
| 表达式文本不解析：乱写的文本、只有 `SNOWFLAKE` 方言、引用未声明字段的指标都导入成功 | 同上；评估器自行检查方言与字段引用 |
| `label` 只在字段上被接受；根部、数据集、指标上的 `label` 与 `display_name` 被拒；`expression` 与 dialect 条目上的五个描述性键都被拒 | 探测三至五：每种位置各导入一次 |
| 描述性键的取值形状：`description`、`label` 必须是字符串，`ai_context` 是字符串或对象，`custom_extensions` 是对象数组（空数组可以） | 探测三、六 |
| 任何键取 null 都被拒（`must not be null`）；未定义的键取 null 同样是“property is not defined” | 探测七、八：17 个键逐一导入 |
| 没有执行接口：Gravitino 保存并分发定义，不计算指标 | 接口只有模型的增删改查与导入导出 |

上游 Ossie 的 schema 文档描述的是更新的形状（`sql`、`nonportable_dialects`、`nonportable_extensions`），与 Gravitino 2.0.0 的导出不同，只作背景，没有作为评估依据。

## 映射差异

规格正文按实现回改，以下是规格初稿与实现之间的差异：

| 初稿 | 实现 | 原因 |
|---|---|---|
| 83 个用例、90 条结果 | 87 个用例、94 条结果 | 标度规则改为逐节点推算后，补了 4 个宽 Decimal 用例验证依据 |
| 规则目录 28 条 | 32 条 | Ossie 与 Metric View 的结构规则在写样本时补全 |
| 标度上界按“因子数 × 最大标度”估算 | 逐节点推算 | 旧算法会把 `price * qty` 这类标度不超过 6 的写法误判为有差异 |
| 未知列触发 `decimal.scale` | 未知列记 `expression.unverified` | 来源列未知时无法判断标度，报有差异属于臆测 |
| `ossie` 文档以 `{` 开头时按 JSON 读取 | JSON 作为 YAML 的流式写法读取，两种格式皆然 | 一条读取路径；两种编码的同一模型结果相同 |
| `findings` 按文档顺序排列 | 按固定的评估顺序排列 | 文档顺序在表达式与结构规则之间没有定义 |
| 所有层级都可带五个描述性键，值为 null 的键忽略 | 描述性键按层级允许（字段另有 `label`），`expression` 与 dialect 条目不接受；未定义的键、null 与形状不符各有规则 | 门禁通过后的补充探测发现初稿与 Gravitino 2.0.0 的导入行为不符 |
| H6203 同时覆盖表达式与文档读取 | H6203 映射到 `tests/samples.rs::metric_view_samples`；表达式与文档读取另有单元测试 | 映射要求一个验收对应一个测试名 |

## 流程说明

本切片没有严格按“先写失败测试再实现”执行：评估器核心（`document`、`expression`、`unity`、`ossie`）先于正式测试写成，之后才写差分、样本与目录测试。期望值（对照类别、规则集合、样本条目）是在运行前按设计与两侧输出手写的，评估器与手写期望一次吻合。红灯状态由下面的变异核对补证：每项变异都使对应验收失败。

门禁首次通过后，又对 Gravitino 做了补充探测（描述性键的层级、取值形状、null），发现评估器把 `label` 与 `display_name` 在所有层级都当作可丢弃的描述性键，而 Gravitino 实际上拒绝其中大部分位置。评估器按探测结果修正了 `keys()`（按层级判定、校验取值形状、null 不再忽略），新增 4 个样本，门禁重跑。补充探测共五轮脚本，其中三轮的首版因缩进或变量名写错而输出作废（YAML 解析错误、接口地址被覆盖），修正后重跑；证据只采用重跑的结果。

手写期望在运行后修正过 6 处，都是期望本身写错，不是放宽断言：

| 样本 | 修正 | 原因 |
|---|---|---|
| `v01_equivalent` | 去掉过滤条件里的反斜杠字符串 | 含反斜杠的字符串按规则就是 `expression.unverified` |
| `v11_measure_reference` | 换成两侧类型相同的度量 | 原定义被本地类型检查拒绝两次（Decimal 减 int64；标度不同的 Decimal 相减） |
| `v01_source_query_grouped` | 追加 `local.validation@/source`，判定改为 `rejected` | 分组来源被本地校验拒绝 |
| `v01_source_filter_division` | 追加 `local.validation@/source` | 草稿经本地校验时被拒绝 |
| 样本计数 | Metric View 样本 34 改为 33 | catalog 错误样本不产生评估结果 |
| `descriptive_in_expression` | 调整条目顺序：datatype 声明排在表达式条目之前 | 字段的评估顺序是键、声明、datatype、name、expression |

## 变异核对

脚本逐项把实现或参考资产临时改坏，运行对应验收，确认失败后按 SHA-256 还原。

| 变异 | 位置 | 运行的验收 | 结果 |
|---|---|---|---|
| 参考结果里 `sum_decimal_30` 的一个值改错一位 | `validation/interop/spark-4.3.0.json` | H6201 `reference_differential` | 失败：reference_differential @ crates/metric-interop/tests/differential.rs:308:5 |
| 除法不再记 `division.operator` | `metric-interop/src/expression.rs` | H6202 `assessment_matches_differential` | 失败：assessment_matches_differential @ crates/metric-interop/tests/differential.rs:370:13 |
| `AVG` 不再检查参数列 | `metric-interop/src/expression.rs` | H6202 `assessment_matches_differential` | 失败：assessment_matches_differential @ crates/metric-interop/tests/differential.rs:370:13 |
| 标度安全上界由 6 改为 60 | `metric-interop/src/expression.rs` | H6202 `assessment_matches_differential` | 失败：assessment_matches_differential @ crates/metric-interop/tests/differential.rs:370:13 |
| `TIMESTAMP` 字面量不再记 `time.session_zone` | `metric-interop/src/expression.rs` | H6202 `assessment_matches_differential` | 失败：assessment_matches_differential @ crates/metric-interop/tests/differential.rs:370:13 |
| `DATE_TRUNC` 不再记 `time.date_trunc` | `metric-interop/src/expression.rs` | H6202 `assessment_matches_differential` | 失败：assessment_matches_differential @ crates/metric-interop/tests/differential.rs:370:13 |
| 草稿不经本地模型校验 | `metric-interop/src/unity.rs` | H6202 `assessment_matches_differential` | 失败：assessment_matches_differential @ crates/metric-interop/tests/differential.rs:386:13（left: Unverified，right: Rejected） |
| 没有差异条目时判为 `equivalent` 而不是 `unverified` | `metric-interop/src/lib.rs` | H6202 `assessment_matches_differential` | 失败：assessment_matches_differential @ crates/metric-interop/tests/differential.rs:397:9（left: Equivalent，right: Equivalent） |
| 草稿不限于 `equivalent` | `metric-interop/src/lib.rs` | H6203 `metric_view_samples` | 失败：metric_view_samples @ crates/metric-interop/tests/samples.rs:96:9 |
| `1.1` 不记 `unity.version_unexecuted` | `metric-interop/src/unity.rs` | H6203 `metric_view_samples` | 失败：metric_view_samples @ crates/metric-interop/tests/samples.rs:76:9 |
| 文档读取不拒绝重复键 | `metric-interop/src/document.rs` | H6203 `metric_view_samples` | 失败：metric_view_samples @ crates/metric-interop/tests/samples.rs:147:13（left: None，right: Some(InvalidDefinition)） |
| 非 ANSI_SQL 方言不记 `ossie.dialect_ignored` | `metric-interop/src/ossie.rs` | H6204 `ossie_samples` | 失败：ossie_samples @ crates/metric-interop/tests/samples.rs:76:9 |
| 不记 `ossie.unexecuted` | `metric-interop/src/ossie.rs` | H6204 `ossie_samples` | 失败：ossie_samples @ crates/metric-interop/tests/samples.rs:76:9 |
| 字段不再接受 `label` | `metric-interop/src/ossie.rs` | H6204 `ossie_samples` | 失败：ossie_samples @ crates/metric-interop/tests/samples.rs:76:9 |
| 值为 null 的键不再记 `structure.invalid` | `metric-interop/src/ossie.rs` | H6204 `ossie_samples` | 失败：ossie_samples @ crates/metric-interop/tests/samples.rs:76:9 |
| `custom_extensions` 不校验取值形状 | `metric-interop/src/ossie.rs` | H6204 `ossie_samples` | 失败：ossie_samples @ crates/metric-interop/tests/samples.rs:76:9 |
| 值为 null 的未定义键被忽略 | `metric-interop/src/ossie.rs` | H6204 `ossie_samples` | 失败：ossie_samples @ crates/metric-interop/tests/samples.rs:76:9 |
| 草稿不再转义反斜杠 | `metric-interop/src/unity.rs` | 单元测试 `quoted_text_round_trips` | 失败：`cargo test --locked -p metric-interop --lib` 1 项失败 |
| `metadata.dropped` 的种类改为 `unverified` | `metric-interop/src/rules.rs` | H6205 `rule_catalog` | 失败：rule_catalog @ crates/metric-interop/tests/catalog.rs:142:9 |
| `aggregate.avg` 不引用用例 | `metric-interop/src/rules.rs` | H6205 `rule_catalog` | 失败：rule_catalog @ crates/metric-interop/tests/catalog.rs:64:9（left: {}，right: {"avg_int64"}） |
| 支持矩阵里 `unity.window` 的种类写错 | `docs/semantic-interop.md` | H6205 `rule_catalog` | 失败：rule_catalog @ crates/metric-interop/tests/catalog.rs:142:9 |
| 不注册 `/v1/interop/assess` | `metric-api/src/lib.rs` | H6206 `assess_endpoint` | 失败：`cargo test --locked -p metric-api --test assess` 1 项失败 |
| 没有 catalog 时不记 `local.unvalidated` | `metric-interop/src/unity.rs` | H6206 `assess_endpoint` | 失败：assess_endpoint @ crates/metric-api/tests/assess.rs:107:9（left: String("equivalent")，right: "unverified"） |
| 请求体接受未知键 | `metric-interop/src/lib.rs` | H6206 `assess_endpoint` | 失败：assess_endpoint @ crates/metric-api/tests/assess.rs:37:5（left: 200，right: 400） |
| SDK 按编译应答的外形校验评估应答 | `metric-client/src/lib.rs` | H6207 `assess_command` | 失败：assess_command @ crates/metric-cli/tests/assess.rs:55:5（left: Some(1)，right: Some(0)） |
| CLI 把 `ossie` 发成 `unity_metric_view` | `metric-cli/src/input.rs` | H6207 `assess_command` | 失败：assess_command @ crates/metric-cli/tests/assess.rs:135:13 |

## H6201 `reference_differential`

命令：`cargo test --locked -p metric-interop --test differential reference_differential`

结果：通过 1 项。断言引擎为 Apache Spark 4.3.0 且 ANSI 开启；87 个用例、每个（用例，时区）恰一条参考结果；对照类别等于钉住值；八种类别都出现。

覆盖：差分对照的完整性；参考结果的引擎声明。

## H6202 `assessment_matches_differential`

命令：`cargo test --locked -p metric-interop --test differential assessment_matches_differential`

结果：通过 1 项。断言规则集合等于用例钉住的集合；判为 `equivalent` 的用例类别仅为 `same`、`same_values`、`both_fail`，且草稿经本地编译执行后与参考结果相同；`differs` 或 `reference_fails` 必有 `divergent` 条目；`local_rejects` 判为 `rejected`；`reference_rejects` 判为 `unverified`；不提供 catalog 时没有 `equivalent` 也没有草稿；`equivalent` 不少于 40 个。

覆盖：规则与差分事实一致；等价判定可执行。

## H6203 `metric_view_samples`

命令：`cargo test --locked -p metric-interop --test samples metric_view_samples`

结果：通过 1 项。逐样本比对条目（规则、路径、顺序）、判定、版本与草稿全文；另含经 `assess` 的文档读取错误（空、根为列表、语法错、锚点、别名、tag、重复键、多文档、NUL、64 KiB 边界、嵌套 16 层）。同文件的单元测试 `classifies_expressions`、`classifies_source_queries`、`reads_restricted_tree`、`quoted_text_round_trips` 覆盖表达式分类、SQL 来源形态、文档读取与草稿引号转义。

覆盖：Metric View 的结构规则、草稿生成、文档读取错误。

## H6204 `ossie_samples`

命令：`cargo test --locked -p metric-interop --test samples ossie_samples`

结果：通过 1 项。27 个样本均非 `equivalent`、无草稿，首条为 `ossie.unexecuted`；两个 Gravitino 真实导出的 YAML 与 JSON 结果相等。

覆盖：Ossie 的结构规则、方言选择、字段引用、数据类型声明。

## H6205 `rule_catalog`

命令：`cargo test --locked -p metric-interop --test catalog`

结果：通过 1 项。断言规则标识唯一；每条规则的用例集合等于 `cases.json` 中钉住它的用例集合；`divergent` 规则的每个用例至少一个时区为 `differs` 或 `reference_fails`；`unsupported` 规则的用例各时区只能是 `local_rejects` 或 `both_reject`；`unverified` 规则的用例没有任何时区取得相同结果；每条规则至少被一个用例或样本触发；专属规则不出现在另一种格式里；`docs/semantic-interop.md` 规则表的 32 行与目录逐行相同。

覆盖：规则目录、差分记录、样本与支持矩阵文档一致。

## H6206 `assess_endpoint`

命令：`cargo test --locked -p metric-api --test assess` 与 `cargo test --locked -p metric-api --lib assess_shares_compiler_capacity`

结果：分别通过 1 项。断言成功应答的键集合与取值（等价、拒绝、无 catalog、Ossie）；错误表每一行（415、413 含 256 KiB 边界、400 九种形状、422 文档超限与读取失败、422 catalog 不合法两种）；`/readyz` 不变；并发名额占满时 503，释放后 200 且名额归还。

覆盖：HTTP 入口的合同。

## H6207 `assess_command`

命令：`cargo test --locked -p metric-cli --test assess`

结果：通过 1 项，单次约 23 秒（含构建 `metric-server`）。7 个场景各用四种输入方式（`--request -`、`--request 文件`、`--format/--document/--catalog` 文件、`--document -`）经真实 `metric-server` 得到与 HTTP 相同的应答；`rejected` 退出 0；16 种输入错误退出 2 且标准输出为空；服务不可达退出 1。`crates/metric-client` 的单元测试 `assess_responses_are_validated` 覆盖 SDK 的应答外形与错误字段。

覆盖：SDK 与 CLI 入口。

## 门禁

命令：`python3 scripts/check.py`

结果：退出码 0。`test_harness`、`check_specs`、`cargo fmt --all --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --all-features --locked`（307 项通过、0 失败）、`cargo doc --workspace --no-deps --locked`、`check_split`、`check_tls`、`check_console` 全部通过。clippy 首次运行报了两处类型问题（`Facts` 的列类型、`payload` 的错误类型），已改写，没有加豁免。远端 CI 没有运行。

## 未验证项

- Databricks 托管版没有接触；Metric View `1.1` 只按公开文档识别结构，没有执行。
- Ossie 没有参考执行器：Gravitino 2.0.0 不计算指标，Ossie 文档的判定只有接口行为与本地规则支撑。
- 未加引号的标量若被 YAML 解析为数字或布尔（如 `description: 5`），Gravitino 拒绝；评估器把任何标量都当作文本，不区分这一情形。`ai_context` 取对象时的内部形状没有探测。
- 只覆盖 ANSI 开启的 Spark；关闭 ANSI 时除零与溢出的行为不同。
- 类型组合的边界没有穷举：已验证集合之外的类型组合（如文本的 `MIN`、布尔维度）一律落到 `local.validation` 或 `expression.unverified`，没有逐个在两侧执行。
- `ROUND` 只探测了小数位为 1 的情形；`MEASURE(x)` 引用其他度量时没有推算结果的标度。
- 性能没有测量：评估是纯内存计算，请求体上限 256 KiB，没有做并发或大文档的耗时记录。
- 待 owner 确认的决定 S1—S8 仍为推荐项，状态保持 `draft`。

## 2026-12-22 决策落地

- owner 于 2026-12-22 按推荐批准 S1—S8；`spec.toml` 状态由 `draft` 改为 `implemented`。状态核对的依据是以上各节记录的实际命令与结果。
- 更正 `docs/semantic-interop.md` 中 `unity.joins` 与 `ossie.relationships` 两条理由：原写“本地没有连接”，与 `docs/PROJECT.md` 第 24 行（`source` 接受表名或受限 SELECT，可带一次 INNER 或 LEFT 等值 JOIN）矛盾。两条 summary 同时在 `crates/metric-interop/src/rules.rs` 改为相同文案；规则标识、种类、适用格式、用例与评估逻辑未改。summary 会进入 `assess` 应答差异条目的 `message`，属用户可见文案。
- 命令：`cargo test --locked -p metric-interop`，结果：退出码 0。单元测试 4 项、`tests/catalog.rs` 1 项（`rule_catalog`，H6205）、`tests/differential.rs` 2 项（H6201、H6202）、`tests/samples.rs` 2 项（H6203、H6204）全部通过，0 失败；编译耗时 20 分 33 秒。
- 命令：`python3 scripts/check_specs.py`（Python 3.12.5），结果：`规格检查: 69个切片，0个错误`，退出码 0。
- 未运行：完整门禁 `python3 scripts/check.py` 由验收官统一运行，本次没有运行；H6206、H6207（`metric-api`、`metric-cli`）本次没有重跑。
