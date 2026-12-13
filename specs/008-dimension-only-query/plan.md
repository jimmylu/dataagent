# 008 实施设计

1. 更新 001 消费查询合同。将 H110 中合法的纯维度拒绝用例转为 H801 内存执行测试，保留缺少 GROUP BY 的反例。PG 解析器接受空投影，单独覆盖 `SELECT FROM sales_metrics`。
2. `metric-compiler/src/query.rs` 在既有分组集合检查后验证输出非空。复用公开名称解析、过滤、排序和限制。`metric_view.rs` 继续验证定义的度量列表。
3. `lib.rs` 已按 SELECT 维度构造分组并只展开选中度量。验证 DataFusion 55.2.0 使用非空分组与空聚合列表的计划、schema、NULL 和实际行。通过未选的除零度量检测意外求值。沿用现有依赖和生产零扫描路径。
4. 对照 Spark `MetricViewSuite.scala` 单维和多维参考，记录序号分组差异。用 `metric-cli` 夹具核对 Router、CLI 和真实 HTTP，再运行全量门禁。

## 实施记录

生产改动仅涉及 `query::bind`。绑定后 `outputs.is_empty()` 拒绝空投影。维度集合相等的检查保证纯维度查询至少有一个分组键。`lib.rs` 直接生成带分组键和空聚合列表的计划，沿用输出 schema 核对。未改动定义、API、CLI 传输或能力标识。
