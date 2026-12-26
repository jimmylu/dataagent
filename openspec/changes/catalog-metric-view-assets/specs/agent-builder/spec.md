# Spec Delta

## ADDED Requirements

### Requirement: 口径定义冻结
平台侧 SHALL 不再新增或修改口径定义：`knowledge_store.sql_expressions`、`instructions`（过渡期整字段）与 `trusted_assets`；冻结 SHALL 落到所有写入路径（动作层与直接写存储的路由），已有内容保留可读。

#### Scenario: 动作层写入被拒
- **WHEN** 用户或 Genie Code 通过动作写入 `sql_expressions` 或新增可信资产
- **THEN** 写入被拒绝，返回明确错误说明该字段已冻结

#### Scenario: 整份定义写入被拒
- **WHEN** 保存整份定义或更新定义时，口径字段与已保存的定义不同
- **THEN** 写入被拒绝；口径字段与已保存定义相同时不因冻结被拒

#### Scenario: 草稿路由写入被拒
- **WHEN** 直接写草稿的接口收到口径字段的变更
- **THEN** 写入被拒绝，返回明确错误说明该字段已冻结

#### Scenario: instructions 整字段只读
- **WHEN** 用户新增或修改 `instructions`
- **THEN** 写入被拒绝；逐个 Agent 把口径规则迁为 metric_view 引用后，由产品负责人确认解冻

#### Scenario: 已有内容保留可读
- **WHEN** 用户打开一个已有口径字段的 agent 定义
- **THEN** 原有的 `sql_expressions`、可信资产与 `instructions` 仍然可见，不被删除

#### Scenario: 前端编辑禁用
- **WHEN** 用户打开 Agent 构建页
- **THEN** 口径字段显示为只读，并说明口径定义由后端 metric_view 承载

#### Scenario: 被拒写入记录审计
- **WHEN** 一次口径字段的写入被拒绝
- **THEN** 审计日志新增一条结果为失败的记录，包含动作与所针对的资源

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
Agent 构建器 SHALL 支持编辑 agent 的表、知识库中的说明性内容、示例 SQL 与基准题；口径字段（`sql_expressions`、`instructions`、`trusted_assets`）SHALL 只读，其中 `instructions` 过渡期整字段只读。知识库中的说明性内容是否继续可编辑取决于 O5：若 owner 确认术语、同义词、取值字典、示例纳入 metric_view 定义，则同样只读并收敛为引用。示例 SQL 与基准题的形态按 O13。

#### Scenario: 编辑知识库
- **WHEN** 用户增删业务词、关联关系或取值字典
- **THEN** 定义草稿随之更新

#### Scenario: 指标定义只读
- **WHEN** 用户查看知识库里的指标定义
- **THEN** 该字段显示为只读，不提供新增、修改与删除

#### Scenario: 编辑示例与可信资产
- **WHEN** 用户添加一条示例 SQL
- **THEN** 定义草稿包含新增内容

#### Scenario: 可信资产只读
- **WHEN** 用户查看已有的可信资产
- **THEN** 可信资产显示为只读，不提供新增、修改与删除

#### Scenario: 业务规则只读
- **WHEN** 用户查看 `instructions`
- **THEN** 该字段显示为只读，并说明口径规则迁为 metric_view 引用后由产品负责人确认解冻

#### Scenario: 示例 SQL 与基准题的形态
- **WHEN** 用户添加示例 SQL 或基准题
- **THEN** 基准题的期望按「期望口径来源（metric_view 名 + 版本）+ 期望结果」记录，示例 SQL 按受管查询示例记录

#### Scenario: 编辑基准题
- **WHEN** 用户添加或修改基准题
- **THEN** 定义草稿包含该基准题
