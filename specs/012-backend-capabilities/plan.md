# 012 实施设计

实现对应[合同](spec.md)与[决策](decision.md)，实际验证和限制见[验收记录](evidence.md)。

## 模块和数据流

1. `crates/metric-compiler/src/lib.rs` 在 `CompiledQuery` 旁增加评估入口。`build` 成功核对输出后保留位置与来源信息，不保存请求正文、连接信息或完整 AST。调用评估前不运行后端规则。
2. `lib.rs` 按来源顺序保存 catalog 表索引，在 `Aggregates::register` 中按首次出现顺序保存每个聚合的最终转换类型。`src/backend/requirements/expression.rs` 结合阶段和类型化表达式识别受检算术、ROUND、SUM、AVG 与比例，读取输入和中间精度。无需改变原绑定器的精度规则。
3. `src/backend/requirements.rs` 从最终输出、排序、分组、过滤和 JOIN 键反向追踪需求，再按输入到输出顺序生成明细。使用实际 `LogicalPlan`、`Expr` 和对应输入 schema。别名按列绑定还原，两表同名列按来源区分。对来源投影只追踪实际消费的列。无法识别的节点保留 `unknown_operator`，无法证明的映射保留 `unknown_lineage`，不能跳过后判为支持。
4. `src/backend/doris.rs` 以构建号、必要设置、操作阶段、类型、可空性和查询形状匹配[限定提示](decision.md)。规则返回稳定标识、前提和证据，不发起网络请求，不拼 SQL。证据引用固定的报告用例标识，运行时无需读取 `validation/`。
5. `src/backend/mod.rs` 定义目标、数据前提、策略与报告，按[归并规则](spec.md)逐条评估远端与本地可行性。输出原因至少区分 `unknown_build`、`missing_setting`、`unverified_shape`、`lossy_operation`、`missing_source_fact`、`data_loss`、`policy_blocked`。同一事实不能因哈希遍历顺序改变结论。测试专用规则只进入单元测试。

沿用现有锁定依赖。以现有字节和深度预算约束输入，按聚合和列位置复用结果，避免按每个输出复制展开后的整棵表达式树。013 在同一份计划上读取规则标识和类型条件，014 核对结果及错误后再提升证据等级。

## 用例设计

以下链接指向完整请求。各用例先执行原编译入口，核对类型化计划与报告。除特别指定外，假定逻辑列和明细粒度均保真，目标为决策中的 Doris 快照。未提供真实读取证据。

| 输入 | 变体及人工预期 |
|---|---|
| [纯维度](../../crates/metric-cli/tests/fixtures/dimension_only.json) | 消费查询加 `WHERE bucket >= 0` 和 `LIMIT 2`。保留来源 `posted`、定义 `net` 条件和消费过滤。右表 `region` 经 LEFT JOIN 后可空，`UPPER` 参与分组。未选的 `SUM(net)` 不出现。 |
| [行级除法](../../crates/metric-cli/tests/fixtures/arithmetic_dimension.json) | `net / 10` 为受检 int64。另测 `5 / 2`、`-5 / 2` 的行值对应 2、-2，除零与最小值除以 -1 报错。历史探针只覆盖首个正数样本。 |
| [组合度量](../../crates/metric-cli/tests/fixtures/composite_measures.json) | 使用 [011 输入行](../011-composite-measures/spec.md)和同一请求，另测表名 `items` 与无分组变体。销售额有一个受检乘法和一个共享 SUM，价格为可空 `decimal(23,4)`。分组单价 16.6667、5.0000，全局 8.5000，数量抵消时 NULL。仅选价格时将未使用的度量换成合法的其他表达式，判断保持不变。 |
| [定点金额](../../crates/metric-cli/tests/fixtures/decimal_semantics.json) 与 [AVG](../../crates/metric-cli/tests/fixtures/average_measures.json) | `decimal(22,3)` 的 ROUND、SUM、AVG 分别输出 `(22,2)`、`(32,3)`、`(26,7)`。int64 AVG 输出 `(23,4)`。改为 `(38,38)` 时 SUM 和 AVG 均保持 `(38,38)`，全局空集为 NULL。 |
| [类型化聚合](../../crates/metric-cli/tests/fixtures/typed_aggregates.json) | 对比 `COUNT(DISTINCT UPPER(area))` 和 `COUNT(DISTINCT net)`。保留原始整数键、只剩近似计算、原始键丢失、保真未知分别评估。去掉 `regions` 和相关依赖后，右表 `region` 的值丢失不阻断查询，JOIN 键的损失仍阻断。 |
| [组合度量](../../crates/metric-cli/tests/fixtures/composite_measures.json) 的排序变体 | `ORDER BY profit ASC LIMIT 1` 需要 NULL 末尾，`DESC` 默认 NULL 开头，显式 `NULLS LAST` 覆盖默认值。只给匹配历史形状的操作提示。改构建号、缺时区、改时区均不得复用原提示。再按合同中的成本损失示例，核对仅被过滤条件引用的列。 |

## 归并单元测试

| 受控事实 | `remote_only` | `allow_local` |
|---|---|---|
| 远端整条路径已验证，全部原生 | `native` | `native` |
| 远端整条路径已验证，含一处等价改写 | `rewrite` | `rewrite` |
| 各操作有证明，组合无证明，本地读取未知 | `unverified` | `unverified` |
| 远端只提供近似去重，无精确改写，原始行保真且本地路径已验证 | `unsupported` | `local` |
| 同上但读取能力未知 | `unsupported` | `unverified` |
| 远端和本地均有已知阻断，原始行仍在 | `unsupported` | `unsupported` |
| 必需的键、金额精度或原始行数已丢失，另有未知算子 | `data_loss` | `data_loss` |

## 验证边界

沿用现有 DataFusion 内存执行方法。对比评估前后 `logical_plan()`、`output_schema()`、`response()`、生产 `SchemaOnlySource::scan_count()` 和内存结果。专项测试包含无关列、重复别名、未知算子、混合结论和稳定顺序。全量回归保留原 HTTP 与 CLI 合同。按[语义测试约定](../../docs/engineering/semantic-tests.md)分列解析、规划、评估和执行结果。012 不新增真实后端通过项。
