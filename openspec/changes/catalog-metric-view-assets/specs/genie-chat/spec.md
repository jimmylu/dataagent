# Spec Delta

## ADDED Requirements

### Requirement: 口径来源可见
每条答案 SHALL 指回它所依据的 metric_view 后端限定名与实际使用的版本；Genie One 答案 SHALL 展示后端给出的自然语言口径说明且不含表达式；口径来源 SHALL 能跳到目录里的 metric_view 详情。

#### Scenario: 答案带口径来源
- **WHEN** 一轮回答完成
- **THEN** 该轮每条答案显示所依据的 metric_view 后端限定名与实际使用的版本

#### Scenario: 口径说明可见
- **WHEN** 用户在 Genie One 会话查看答案
- **THEN** 页面展示后端给出的自然语言口径说明，不含表达式；平台不改写、不转述成新的口径

#### Scenario: 后端没有给出自然语言说明
- **WHEN** 后端只给出表达式、没有给出自然语言口径说明
- **THEN** Genie One 答案不展示口径说明，并提示口径说明见 metric_view 详情；平台不把表达式转述成自然语言（呈现方式待裁决，开放问题 O15）

#### Scenario: Genie Agent 会话的答案
- **WHEN** 用户在 Genie Agent 会话查看答案
- **THEN** 页面显示 metric_view 后端限定名与实际使用的版本，以及后端生成的受管查询 SQL；不展示表达式

#### Scenario: 跳到目录详情
- **WHEN** 用户点击答案里的口径来源
- **THEN** 页面打开该 metric_view 的目录详情

#### Scenario: 查询记录可回指
- **WHEN** 用户之后查看该轮的查询记录
- **THEN** 记录里带同样的 metric_view 后端限定名与版本

#### Scenario: 过渡期标注
- **WHEN** 身份透传与跨层合同尚未落地，答案来自平台现有冻结路径
- **THEN** 页面标注该结果只作演示、不作为口径依据

### Requirement: Genie One 零 SQL
Genie One 会话 SHALL 不向用户暴露 SQL；Genie Agent 会话归 Analytics and AI 视图，不受零 SQL 约束；两个视图的智能体路径 SHALL 只使用受管查询工具，自由 SQL 留在 SQL 工作区由人写。

#### Scenario: 不显示 SQL
- **WHEN** 用户在 Genie One 会话中提问并得到结果
- **THEN** 页面不显示任何 SQL 文本

#### Scenario: 只用受管查询工具
- **WHEN** 智能体需要取数
- **THEN** 它只调用受管查询工具，不生成或执行自由 SQL

#### Scenario: 自由 SQL 在 SQL 工作区
- **WHEN** 用户要自己写 SQL
- **THEN** 入口是 SQL 工作区，不是问数会话

#### Scenario: Genie Agent 会话显示 SQL
- **WHEN** 用户在 Genie Agent 会话中提问并得到结果
- **THEN** 页面显示后端生成的受管查询 SQL 与口径来源

## MODIFIED Requirements

### Requirement: SQL 调用与结果
智能体调用受管查询工具时，问数页面 SHALL 显示该次调用的口径来源（metric_view 后端限定名与版本），执行完成后显示结果；Genie One 会话不显示 SQL，Genie Agent 会话显示后端生成的受管查询 SQL；查询被拒绝或失败时 SHALL 显示错误信息且不显示结果表。过渡期内平台现有 SQL 路径按冻结条款运行，显示 SQL 并标注为演示。

#### Scenario: 查询成功
- **WHEN** agent 执行一次受管查询并返回结果
- **THEN** 页面显示该次查询的口径来源（metric_view 后端限定名与版本），随后显示列名与结果行；Genie One 会话不显示 SQL，Genie Agent 会话显示后端生成的受管查询 SQL

#### Scenario: 查询被拒绝或失败
- **WHEN** 查询被授权策略拒绝或数据库执行失败
- **THEN** 页面显示错误信息，不显示结果表

#### Scenario: 一轮多次查询
- **WHEN** 一轮中 agent 执行了多次查询
- **THEN** 每次查询各自显示口径来源与结果；Genie Agent 会话另显示各自的 SQL

#### Scenario: 调用可信资产
- **WHEN** 过渡期内 agent 调用一个已有的可信资产
- **THEN** 页面显示该资产的名称、传入的参数与实际执行的 SQL，随后显示结果，并标注为演示

#### Scenario: 过渡期冻结路径
- **WHEN** 身份透传与跨层合同尚未落地
- **THEN** 页面显示实际执行的 SQL，并标注问数结果只作演示、不计入评测与试点验收
