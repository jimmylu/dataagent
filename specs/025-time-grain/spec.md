# 025 日历时间分桶

状态为 `implemented`，见[验收记录](evidence.md)。模型作者可在两类来源的维度和聚合参数中使用 `DATE_TRUNC('week', recorded_on)`。沿用 [004 标量函数](../004-scalar-dimensions/spec.md) 的作用域、嵌套、预算与调用限制。消费查询通过公开名进行分组、排序及 NULL 过滤。沿用原 HTTP、CLI、语义 profile、能力标识和零扫描合同。

粒度为单引号字符串，忽略 ASCII 大小写，仅接受 `day`、`week`、`month`、`quarter`、`year`。返回所在公历日、周一、月初、自然季度首日或 1 月 1 日。区间包含起点，不含下一个起点。跨年周仍取实际周一。`date` 返回 `date`，`timestamp` 按 UTC 计算并返回 UTC 零点的微秒时间点。NULL 传递且继承输入可空性。按地区分桶时先用 [024](../024-temporal-types/spec.md) 的 `CAST(ts AT TIME ZONE 'America/New_York' AS DATE)` 转成业务日期。超出可表示日历或结果范围的计算报执行错误。

未知粒度、非时间类型和无类型 NULL 报 `TYPE_ERROR`，动态粒度、错误参数个数和修饰符报 `UNSUPPORTED_SYNTAX`，不可见列报 `UNKNOWN_FIELD`。阶段 `definition`，路径定位维度或度量的 `expr`，包括未使用的定义。来源 SQL、消费 SQL 不增加直接函数调用。[026](../026-temporal-filter/spec.md) 支持时间区间过滤和定义层分桶条件。小时、财年、自定义周起点延后。

- H2501 两类来源均保留输出类型和可空性。验证函数组合、跨年周、纳秒范围外日期及越界错误。
- H2502 错误粒度、签名、隐藏列和不支持的位置按合同拒绝。
- H2503 API 与四种 CLI 输入的成功和失败响应一致。
- H2504 Doris 记录粒度、类型、时区与血缘，拒绝信息损失及非 UTC 会话。生产零扫描。
- H2505 DataFusion 执行五种分桶，对照跨年、闰日、季末、负时间点、NULL、精确去重和空集的手工预期。
- H2506 固定构建 Doris 执行自动候选，对照类型、顺序、值与 NULL，保留协议差异。生产证据仍为 `Unverified`。
