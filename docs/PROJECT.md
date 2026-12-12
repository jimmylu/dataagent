# 当前产品边界

更新：2026-12-12。

- Rust纯后端，只提供API与CLI；不建设Web前端。
- 工程harness与传输骨架已建立；当前推进[001首个语义编译切片](../specs/001-semantic-compile/spec.md)的编译器核心实现，状态draft：H101—H107、H111已通过，H108—H110及API/CLI入口待实现。定义体采用Spark metric_view 0.1的YAML结构，物理表元数据由独立的catalog文档提供（生产中来自数据目录接口）；`CREATE VIEW ... WITH METRICS` DDL、SQL来源及完整metric_view管理工作流延后。
- 查询及表达式采用PG风格；001已引入固定版本DataFusion/Arrow验证计算基座，不把parser覆盖等同PG语义一致。
- 后端目标Doris、Druid、PrestoDB；Presto详细验证按用户决定推迟至实际适配实现。
- Spark metric_view是能力参照，迁移不要求Spark原SQL逐字兼容；最终能力下限仍需对照证明。
- 001以YAML定义体、请求内catalog和PG查询编译为类型化逻辑计划，提供API/CLI合同；编译器核心已实现并由H101—H107、H111验证；手写SQL依赖探针不计入业务验收，API/CLI的compile入口尚未接入。后端SQL生成与执行后续另立切片。

旧设计中的DDL/UI优先级和Presto即刻验证要求以本页为准。[验证报告](plans/2026-12-11-semantic-layer-validation.md)保存历史结果。
