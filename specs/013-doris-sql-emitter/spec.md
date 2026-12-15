# 013 生成 Doris SQL

[037](../037-semi-additive/spec.md) 使用整分区 MAX 日期窗口，过滤期末行后再聚合。

[036](../036-fixed-grain-share/spec.md) 在两个聚合之间使用 NULL 安全内连接，按分支顺序绑定相同过滤条件。

[035](../035-ranking-top-n/spec.md) 原生执行排名，分别在窗口前后生成 HAVING 和 Top N 过滤。

[034](../034-rolling-window/spec.md) 将展示日期集合与有界历史明细关联，按展示日执行条件聚合。

[033](../033-period-to-date/spec.md) 按月或年分区累计日聚合结果，展示过滤位于窗口外层。

[032](../032-period-comparison/spec.md) 对同一逻辑表的分期聚合使用相同物理绑定，按日、月或年偏移日期键执行左连接。每期独立绑定参数。

状态为 `implemented`。见[计划](plan.md)、[决策](decision.md)和[验收记录](evidence.md)。

`CompiledQuery::emit_doris(&BackendTarget) -> Result<DorisCandidate, DorisError>` 只读生成供差分使用的单条 SELECT。成功包含 `sql`、按问号出现顺序的 `params: Vec<ScalarValue>`、预期 `output_schema` 和原始 `report`。失败包含 `reason` 和同一报告，不返回部分 SQL。结果类型位于 `metric_compiler::backend`。不执行、不回退、不提升证据，不改 HTTP、CLI 或编译错误。

限定 [012 快照](../012-backend-capabilities/decision.md)。已丢失数据、未知引擎或构建、设置不符、仅近似算法无法满足精确要求、未知算子或血缘都拒绝生成。缺少存储保真证明允许生成差分候选，报告保留缺口。所有候选都未获生产执行授权。

[019 HAVING](../019-measure-filtering/spec.md) 在聚合子查询外使用 WHERE，位于排序和 LIMIT 前。过滤参数按 SQL 中的位置追加到明细参数之后。

[021 来源子查询](../021-sql-source-derived-tables/spec.md) 的右输入过滤保留在 JOIN 的 ON 内，左输入和关联后的过滤进入 WHERE。参数按最终 SQL 顺序绑定。

[023 来源 UNION](../023-sql-source-union/spec.md) 按位置合并两个 SELECT，分支内的过滤和参数独立保留。去重在明细聚合前按完整投影执行。

[024 时间类型](../024-temporal-types/spec.md) 约定 DATE 和 UTC 存储的 DATETIME(6)。业务日期按参数化时区转换后取日，UTC 直接取日。

[025 日历分桶](../025-time-grain/spec.md) 使用 `DATE_TRUNC(value, 'unit')`。粒度由已绑定的封闭枚举生成，时区仍按参数位置传递。

[026 时间过滤](../026-temporal-filter/spec.md) 将日期和 UTC 微秒分别绑定为 Date32 和 TimestampMicrosecond(UTC)，使用 `CAST(? AS DATE)` 和 `CAST(? AS DATETIME(6))` 比较。

## 可观察验收

[028](../028-doris-execution-policy/spec.md) 增加 `emit_doris_for_table(target, logical, physical)`，仅当扫描表恰为指定的单表时生成物理表候选，其他绑定返回 `ReadBlocked`。此方法本身不授予执行许可。

- H1301 两类来源的 12 个请求稳定生成，输出顺序、类型、可空性和 012 报告一致，原计划和响应不变，生产扫描次数为零。
- H1302 使用真实 catalog 表名，逐段引用，按实例绑定 JOIN 同名键，保留三层过滤、INNER 和 LEFT JOIN。值进入类型化参数，含引号、问号的字符串不能改变 SQL。
- H1303 行级受检整数除法使用 `DIV`，其余受检运算按树加括号并定型。保留截断、零错误及溢出诊断。CASE、字符串函数、空值和精确去重不降级。
- H1304 只按实际粒度聚合，共享 SUM 一次。聚合后比例用定点除法和 `NULLIF`，保留零分母返回 NULL 的条件。全局聚合、纯维度和 COUNT(*) 各自保持粒度。
- H1305 ROUND、SUM、AVG、极值保留定点类型和舍入条件，不能经浮点或输出内部类型名。
- H1306 每个排序键显式生成独立空值键和值方向，覆盖两种默认和两种显式优先级，LIMIT 最后应用。
- H1307 两种策略均拒绝远端已阻断的路径，报告可追溯。缺少证据不计为执行通过。
- H1308 受检整数计算先扩到 LARGEINT，每步严格转回 BIGINT。行级除法和取余在两端非空且分母为零时报错。聚合后比例仍用 NULLIF。参数只绑定一次。
- H1309 `DorisCandidate::validate_result(&[Column], &[Vec<Option<T>>])` 核对完整结果，返回经验证的逻辑列或 `DorisResultError`。直接输出的 COUNT(*)、COUNT(expr)、COUNT(DISTINCT expr)、排名、[017](../017-aggregate-scalar-expressions/spec.md) 末参数为非空数值常量的聚合后 COALESCE 和 [036](../036-fixed-grain-share/spec.md) 固定粒度内连接左侧的非空分组键可以补全缺失的非空标记，按位置识别并逐行检查。拒绝真实 NULL、宽度、列序、名称、类型及其他可空性差异。原始协议列不变。
