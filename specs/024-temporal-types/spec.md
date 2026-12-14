# 024 时间类型与时区

状态为 `implemented`，见[验收记录](evidence.md)。两类来源均可声明 `date` 和 `timestamp`，输出沿用相同标签及来源可空性。`date` 表示无时区的日历日期，精确对应 Arrow Date32。`timestamp` 表示 UTC 时间点，精确对应 Timestamp(Microsecond, UTC)。provider 必须匹配单位与时区。沿用既有语义 profile、能力标识、请求字段和 CLI。

定义的行表达式接受 `CAST(ts AS DATE)` 和 `CAST(ts AT TIME ZONE 'America/New_York' AS DATE)`。输入为来源的 timestamp 列，省略时区按 UTC 取日。显式时区仅接受单引号 UTC 或 Arrow 可解析的带斜线 IANA 名称。按时间点应用当时的偏移量，NULL 仍为 NULL。结果为 date。允许原列及转换结果分组、排序、空值判断、同类型 CASE 与 COALESCE、COUNT 和精确 COUNT DISTINCT。沿用数值聚合限制。后续扩展见 [025 分桶](../025-time-grain/spec.md) 与 [026 时间过滤](../026-temporal-filter/spec.md)。通用 CAST 和无时区时间戳类型延后。

非法标签报 `UNSUPPORTED_TYPE/catalog`，provider 不一致报 `INVALID_REQUEST/request`。错误类型、未知时区报 `TYPE_ERROR/definition`，动态时区、独立 AT TIME ZONE 等语法报 `UNSUPPORTED_SYNTAX/definition`。沿用 [001](../001-semantic-compile/spec.md) 错误路径。

- H2401 核对两类来源的时间标签、可空性和 provider 精度及时区。
- H2402 拒绝错误标签、时区、输入类型、数值运算和不支持的语法，定位到对应字段。
- H2403 API 和四种 CLI 输入得到一致的成功和时区错误响应。
- H2404 Doris 候选保留转换时区及时间列血缘，按位置绑定参数。两种策略均拒绝错误会话设置和已知精度损失。
- H2405 DataFusion 执行纽约和 UTC 取日、原始时间点及日期、精确计数与空值，对照手算结果。
- H2406 本地 Doris 执行自动生成的同批候选，核对日期、微秒、NULL、类型和顺序。生产结论保留 `Unverified`。
