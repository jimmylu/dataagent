# 037b 独立模型校验

Rust 新增 ModelInput 借用方言、语义 profile、MetricViewInput 与 Catalog。validate_model 返回字段私有的 ValidatedModel，可用 compile(&str) 多次生成只读逻辑计划。模型不借用请求中的查询，不保留数据连接或 provider。既有 compile、注入来源、HTTP 与 CLI 的合同和错误顺序不变。无持久化、版本、发布或执行授权。

- H3721 无查询校验及复用与旧入口一致。
- H3722 无效模型和列变化在消费查询前被拒绝。
