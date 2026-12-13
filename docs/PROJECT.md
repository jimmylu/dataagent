# 当前产品边界

更新于 2026-12-13。

- Rust纯后端，只提供API与CLI；不建设Web前端。
- [001首个语义编译切片](../specs/001-semantic-compile/spec.md)状态为`implemented`。H101—H111已通过[本地验收](../specs/001-semantic-compile/evidence.md)，含真实HTTP与CLI冒烟。[依赖审计](../specs/001-semantic-compile/dependencies.md)仍因3项传递依赖停维而未通过。
- API与CLI接收Spark metric_view 0.1结构的YAML定义。`source` 接受表名和受限的 SELECT，物理表schema由请求内catalog提供。[002 SQL 来源](../specs/002-sql-source/spec.md)状态为 `ready`，支持显式列投影、别名、WHERE 和一次 INNER 或 LEFT 等值 JOIN。消费查询仍拒绝 JOIN。当前不连接数据目录、不持久化模型。`CREATE VIEW ... WITH METRICS` DDL 及完整metric_view管理工作流延后。
- 查询及表达式采用PG风格；001已引入固定版本DataFusion/Arrow验证计算基座，不把parser覆盖等同PG语义一致。
- 后端目标Doris、Druid、PrestoDB；Presto详细验证按用户决定推迟至实际适配实现。
- Spark metric_view是能力参照，迁移不要求Spark原SQL逐字兼容；最终能力下限仍需对照证明。
- 001输出类型化逻辑计划的调试文本和稳定的结果schema。生产路径不扫描数据。后端SQL生成、查询执行与本地补偿后续另立切片。

旧设计中的DDL/UI优先级和Presto即刻验证要求以本页为准。[验证报告](plans/2026-12-11-semantic-layer-validation.md)保存历史结果。
