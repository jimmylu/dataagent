# 聚合后谓词的作用域

沿用 PG 风格，HAVING 通过 MEASURE 查模型，避免输出别名与模型名称冲突。WHERE 继续处理维度。度量只用于筛选时也按查询粒度计算。来源 SQL 保留原有行级限制。

在 DataFusion 的 Aggregate 和 Projection 之间过滤。Doris 候选在聚合子查询外按内部列过滤，避免在同层引用 SELECT 别名，保留聚合后的类型转换和舍入。[Spark 研究](../../metric_view_research.md) 未证明等价的 HAVING 行为，本切片只承诺规格覆盖的语义。
