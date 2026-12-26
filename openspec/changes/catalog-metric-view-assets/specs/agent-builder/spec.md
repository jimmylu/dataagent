# Spec Delta

## ADDED Requirements

### Requirement: 口径定义冻结
平台侧 SHALL 过渡期按字段整体冻结 `knowledge_store.sql_expressions`、`knowledge_store.synonyms`、`knowledge_store.joins`、`knowledge_store.column_values`、`instructions`、`example_sql`、`trusted_assets`、`benchmarks`（八个字段，`knowledge_store` 四个子字段全部只读）为不新增、不修改；冻结 SHALL 落到所有写入路径（动作层与直接写存储的路由）；删除已冻结字段的条目同样 SHALL 被拒绝（过渡期，删除视同修改），已有内容 SHALL 保留可读。

#### Scenario: 动作层写入被拒
- **WHEN** 用户或 Genie Code 通过动作新增或修改任一被冻结字段
- **THEN** 写入被拒绝，返回明确错误说明该字段已冻结

#### Scenario: 整份定义写入被拒
- **WHEN** 保存整份定义或更新定义时，被冻结字段与已保存的定义不同
- **THEN** 写入被拒绝；被冻结字段与已保存定义相同时不因冻结被拒

#### Scenario: 删除被冻结字段的条目被拒
- **WHEN** 用户或 Genie Code 通过动作删除 `example_sql`、`trusted_assets` 或 `benchmarks` 里的条目
- **THEN** 写入被拒绝，返回明确错误说明该字段已冻结；已有内容保留可读

#### Scenario: 草稿路由写入被拒
- **WHEN** 直接写草稿的接口收到被冻结字段的变更
- **THEN** 写入被拒绝，返回明确错误说明该字段已冻结

#### Scenario: instructions 整字段只读
- **WHEN** 用户新增或修改 `instructions`
- **THEN** 写入被拒绝；解冻顺序由 ADR-009 或迁移计划写明，解冻由产品负责人确认

#### Scenario: 已有内容保留可读
- **WHEN** 用户打开一个已有被冻结字段的 agent 定义
- **THEN** 八个被冻结字段的原有内容仍然可见，不被删除

#### Scenario: 前端编辑禁用
- **WHEN** 用户打开 Agent 构建页
- **THEN** 八个被冻结字段显示为只读，并说明口径定义由后端 metric_view 承载

#### Scenario: 被拒写入记录审计
- **WHEN** 一次被冻结字段的写入被拒绝
- **THEN** 审计日志新增一条 `rejected` + `state` 的记录，包含动作与所针对的资源（冻结是状态闸门，不是主体授权判定，INV-15）；主体无写权限时才是 `denied` + `authz`

#### Scenario: 冻结不依赖跨层合同
- **WHEN** 跨层合同尚未落地
- **THEN** 冻结仍然生效

### Requirement: 引用 metric_view
Agent 定义 SHALL 能引用后端 metric_view（后端限定名与版本）；引用 SHALL 能在目录里定位到该 metric_view，引用后端不存在的 metric_view 或版本时保存 SHALL 被拒绝。

#### Scenario: 添加引用
- **WHEN** 用户在 Agent 定义里添加一个 metric_view 的后端限定名与版本
- **THEN** 定义草稿包含该引用

#### Scenario: 引用可跳转
- **WHEN** 用户在 Agent 定义里点击一个引用
- **THEN** 页面打开目录里该 metric_view 的详情

#### Scenario: 引用不存在的 metric_view
- **WHEN** 定义引用的 metric_view 或版本在后端不存在
- **THEN** 保存被拒绝，页面指出该引用

#### Scenario: 引用不改写口径
- **WHEN** 平台按引用装配提示词
- **THEN** 注入的口径说明来自后端，平台不改写其语义

## MODIFIED Requirements

### Requirement: 配置定义
过渡期可编辑的只有 agent 的名称、描述与表（`name`、`description`、`tables`）；`knowledge_store.sql_expressions`、`knowledge_store.synonyms`、`knowledge_store.joins`、`knowledge_store.column_values`、`instructions`、`example_sql`、`trusted_assets`、`benchmarks` SHALL 过渡期整体只读（不新增、不修改），已有内容 SHALL 保留可读。示例 SQL 与基准题的形态按 O13，O13 的改造要等 ADR-009 裁定后解冻才能落地。

#### Scenario: 编辑知识库
- **WHEN** 用户新增或修改关联关系或取值字典
- **THEN** 写入被拒绝，返回明确错误说明该字段已冻结；`knowledge_store.joins` 与 `knowledge_store.column_values` 按 O17 结论过渡期按字段整体冻结

#### Scenario: 指标定义只读
- **WHEN** 用户查看知识库里的指标定义、业务词、关联关系或取值字典
- **THEN** `sql_expressions`、`synonyms`、`joins` 与 `column_values` 显示为只读，不提供新增、修改与删除

#### Scenario: 编辑示例与可信资产
- **WHEN** 用户查看示例 SQL
- **THEN** `example_sql` 显示为只读，不提供新增、修改与删除

#### Scenario: 可信资产只读
- **WHEN** 用户查看已有的可信资产
- **THEN** `trusted_assets` 显示为只读，不提供新增、修改与删除

#### Scenario: 业务规则只读
- **WHEN** 用户查看 `instructions`
- **THEN** 该字段显示为只读，并说明过渡期按字段整体冻结

#### Scenario: 示例 SQL 与基准题的形态
- **WHEN** ADR-009 裁定后 `example_sql` 与 `benchmarks` 解冻，用户再添加示例 SQL 或基准题
- **THEN** 基准题的期望按「期望口径来源（metric_view 名 + 版本）+ 期望结果」记录，示例 SQL 按受管查询示例记录

#### Scenario: 编辑基准题
- **WHEN** 用户查看基准题
- **THEN** `benchmarks` 显示为只读，不提供新增与修改；已有内容保留可读
