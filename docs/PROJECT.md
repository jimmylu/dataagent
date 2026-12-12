# 当前产品边界

更新：2026-12-12。

- Rust纯后端，只提供API与CLI；不建设Web前端。
- 工程harness与传输骨架已建立；当前推进[001首个语义编译切片](../specs/001-semantic-compile/spec.md)的依赖前提验证，状态draft，业务编译尚未实现。YAML导入及完整metric_view管理工作流延后，不影响未来保留定义能力的目标。
- 查询及表达式采用PG风格；001已引入固定版本DataFusion/Arrow验证计算基座，不把parser覆盖等同PG语义一致。
- 后端目标Doris、Druid、PrestoDB；Presto详细验证按用户决定推迟至实际适配实现。
- Spark metric_view是能力参照，迁移不要求Spark原SQL逐字兼容；最终能力下限仍需对照证明。
- 001拟以请求内JSON定义和PG查询编译为类型化逻辑计划，提供API/CLI合同；当前仅验证依赖前提，不将规格或手写SQL探针视为业务编译已实现。后端SQL生成与执行后续另立切片。

旧设计中的YAML/UI优先级和Presto即刻验证要求以本页为准。[验证报告](plans/2026-12-11-semantic-layer-validation.md)保存历史结果。
