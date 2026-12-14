# 033 月初至今与年初至今

状态为 `implemented`。见[验收记录](evidence.md)、[自动 SQL 与参数](results.txt)和[双入口实测](results.jsonl)。在消费 SELECT 中增加 `MTD(name)` 和 `YTD(name)`，引用同模型度量，必须指定输出别名。可与 `MEASURE(name)` 共用日分组。沿用原请求、结果类型、可空性和展开预算。

首版限定表名来源、单个公开业务日期维度和基于 SUM 的度量，支持 int64、Decimal 和以 SUM 为基础的派生表达式。接受原始 DATE、时区转换后的日期及日分桶。沿用 032 的日期等值或非空左闭右开区间。允许 ORDER BY 和 LIMIT。拒绝 HAVING、比较函数混用、非日粒度、无界日期和非 SUM 聚合，报 `INVALID_QUERY/query_bind`，路径 `/query`。错误参数沿用 `INVALID_MEASURE`。

模型过滤约束全部历史。按业务日合并明细，累计包含本日，分别在自然月初和年初重置。只返回展示区间内有获准记录的日期，缺日不补零。SUM 忽略 NULL，全 NULL 返回 NULL。按累计 SUM 重算派生表达式，零分母返回 NULL。先算窗口再筛展示日期、排序和截断，保留受检缩位。执行仅增加 `model=activity_events` 的固定许可计划，通用后端保持 `Unverified`。

- H3301 手算对照 DataFusion，核对跨年、跨月、闰日、同日多行、缺日、零分母、全 NULL、空集和部分展示区间。
- H3302 编译 HTTP 与四种 CLI 输入一致，拒绝越界组合和非法参数。
- H3303 自动 Doris SQL 复用日聚合与累计窗口，参数化日期，保留时间、过滤和分子分母血缘，拒绝数据损失。
- H3304 临时 Doris 对照全部自动候选的值、类型、精度和行序。
- H3305 真实 CLI 与 HTTP 对照手算结果，未获准日期在连接前拒绝。
