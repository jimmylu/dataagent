# 019 HAVING 度量过滤

状态为 `implemented`，见[验收记录](evidence.md)。两类来源的消费查询可以按基础或派生度量筛选分组。API、CLI、能力标识和生产零扫描保持不变。

```sql
SELECT m.category, MEASURE(m.revenue) AS total
FROM sales_metrics AS m
WHERE m.category >= 1
GROUP BY m.category
HAVING MEASURE(m.margin) >= 50.00
ORDER BY total DESC LIMIT 1
```

来源、定义过滤和消费 WHERE 在分组前生效。按查询粒度计算所需聚合，HAVING 只保留结果为 TRUE 的组，FALSE 和 UNKNOWN 均丢弃。随后投影、排序并应用 LIMIT。全局聚合也可筛选，包括空输入的单行结果。分组空输入仍无行。

HAVING 使用 `MEASURE(name)`，允许 FROM 限定名和 001 的标识符折叠。可引用未输出的度量，允许 SELECT 仅输出分组维度。相同聚合共享，隐藏依赖不进入输出。SELECT 别名只用于输出和 ORDER BY。每个 HAVING 引用与 SELECT 共同消耗 018 查询展开预算。未使用的度量只校验定义。

支持度量与单个字面量双向比较 `= <> < <= > >=`、度量 `IS [NOT] NULL`、AND、OR、NOT 和谓词括号。按度量结果类型精确绑定数值，不隐式舍入。非法 MEASURE 调用、限定名、未知度量或维度参数报 `INVALID_MEASURE`。裸度量同码。其他裸名称含别名、维度、来源列，以及原生聚合、算术、两度量比较和 `= NULL` 报 `UNSUPPORTED_SYNTAX`。以上阶段 `query_bind`。错型、越界或精度损失报 `TYPE_ERROR/plan`，预算超限报 `RESOURCE_LIMIT/request`。路径 `/query`，HTTP 422，CLI 退出 2。来源 SQL 仍拒绝 HAVING。

## 验收

- H1901 两类来源按 WHERE、分组、派生度量筛选、排序和截断顺序执行，隐藏度量不改变 schema。验证 NULL、反向比较、逻辑组合与纯维度输出。
- H1902 全局和分组空集分别验证，过滤前发生的溢出不能静默丢失。
- H1903 核对非法引用、别名、作用域、形状、字面量精度和累计展开预算的错误三元组。
- H1904 后端识别聚合后过滤及隐藏列依赖，保留共享聚合、参数顺序、零扫描和 `Unverified`，已知数据丢失阻断候选。
- H1905 Router 与四种 CLI 输入的成功结果和精度错误一致。
- H1906 固定 014 明细执行 DataFusion 和 Doris 自动候选，逐项核对值、类型、NULL、空集及错误。
