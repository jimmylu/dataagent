# Spec Delta

## ADDED Requirements

### Requirement: 口径来源可见
每条答案 SHALL 指回它所依据的 metric_view 后端限定名与实际使用的 revision（ADR-009 决策 5）；Genie One 答案的结构化引用 SHALL 标出所用 metric_view 的 revision；Genie One 答案 SHALL 展示后端给出的自然语言口径说明且不含表达式，后端没有给出时 SHALL 显示「口径说明未提供」，读口径结构被拒时 SHALL 显示「口径说明无权查看」；Genie One 的口径来源 SHALL 在视图内以口径卡片展示；口径卡片跟随读权限，本 change 不设独立的「目录详情权限」：没有读权限时只隐藏口径明细，metric_view 后端限定名与 revision 照常显示；口径明细 SHALL 在生成答案时按最终用户身份读一次（C2），随答案返回，打开卡片不产生单独事件。口径说明是 metric view 作者可控的文本，会被注入提示词并展示在答案里：平台 SHALL 把它作为数据注入、不作为指令，展示时按纯文本转义。

#### Scenario: 答案带口径来源
- **WHEN** 一轮回答完成
- **THEN** 该轮每条答案的结构化引用显示所依据的 metric_view 后端限定名与实际使用的 revision

#### Scenario: 结构化引用标出 revision
- **WHEN** 用户在 Genie One 会话查看答案里的结构化引用
- **THEN** 引用里标出所用 metric_view 的 revision；引用不是只出现在自然语言叙述里

#### Scenario: 口径说明可见
- **WHEN** 用户在 Genie One 会话查看答案
- **THEN** 页面展示后端给出的自然语言口径说明，不含表达式；平台不改写、不转述成新的口径，模型也不生成口径说明

#### Scenario: 口径说明作为数据注入
- **WHEN** 平台把后端给出的口径说明注入提示词或展示在答案、口径卡片里
- **THEN** 口径说明作为数据注入、不作为指令，不改变智能体的行为约束；展示时按纯文本转义，不按富文本或指令解析

#### Scenario: 后端没有给出自然语言说明
- **WHEN** 后端只给出表达式、没有给出自然语言口径说明
- **THEN** Genie One 答案显示「口径说明未提供」、metric_view 名与 `revision`（后端版本号）与跳转入口，不展示表达式；平台不把表达式转述成自然语言，模型也不生成口径说明

#### Scenario: Genie Agent 会话的答案
- **WHEN** 用户在 Genie Agent 会话查看答案
- **THEN** 页面显示 metric_view 后端限定名与实际使用的 `revision`，以及后端生成的受管查询 SQL；不展示表达式

#### Scenario: Genie Agent 会话的口径来源跳转
- **WHEN** 用户在 Genie Agent 会话点击答案里的口径来源
- **THEN** 页面打开目录里该 metric_view 的详情

#### Scenario: Genie One 的口径卡片
- **WHEN** 用户在 Genie One 会话点击答案里的口径来源
- **THEN** 页面在 Genie One 视图内显示口径卡片：自然语言说明、维度与度量名称列表、revision、语义差异提示，不含表达式，不跨视图跳转；卡片内容随答案返回，打开卡片不产生单独的读取事件

#### Scenario: 口径卡片上的语义差异提示
- **WHEN** 口径卡片显示语义差异提示
- **THEN** 有已确认差异时显示差异说明，后端没有给出差异判定时显示「未评估」

#### Scenario: 从口径卡片查看完整口径
- **WHEN** 用户在口径卡片上点击「查看完整口径」且有读权限
- **THEN** 页面打开 Analytics and AI 视图里该 metric_view 的目录详情；该次跳转属目录详情路径的另一次读取

#### Scenario: 无读权限时
- **WHEN** 用户可见且可执行该 metric_view、但没有读权限
- **THEN** 答案仍按后端受管查询结果给出并指回 metric_view 后端限定名与实际使用的 revision；口径明细不返回——正文不展示口径说明，显示「口径说明无权查看」；卡片只显示 metric_view 后端限定名与 revision（不显示口径说明、维度与度量列表、语义差异提示，不提供「查看完整口径」入口）；读口径结构被拒记 `denied` + `authz` + `forbidden`（403），该事件不带资产名与口径来源

#### Scenario: 口径明细随答案读取一次
- **WHEN** 平台生成一条基于某个 metric_view 的答案
- **THEN** 平台按最终用户身份读一次该 metric_view 已发布 revision 的口径结构（C2），落一条 action 为 `read_published_model` 的事件；口径明细随答案返回，之后打开卡片不产生单独事件

#### Scenario: 过渡期无身份时
- **WHEN** 身份透传切片未落地
- **THEN** 不做权限判定；口径明细按平台现有冻结路径取得，卡片与正文按演示标注（与「过渡期标注」场景一致）

#### Scenario: 查询记录可回指
- **WHEN** 用户之后查看该轮的查询记录
- **THEN** 记录里带同样的 metric_view 后端限定名与 `revision`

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
智能体调用受管查询工具时，问数页面 SHALL 显示该次调用的口径来源（metric_view 后端限定名与 `revision`），执行完成后显示结果；Genie One 会话不显示 SQL，Genie Agent 会话显示后端生成的受管查询 SQL；查询被拒绝或失败时 SHALL 显示错误信息且不显示结果表。过渡期内平台现有 SQL 路径按冻结条款运行，显示 SQL 并标注为演示。

#### Scenario: 查询成功
- **WHEN** agent 执行一次受管查询并返回结果
- **THEN** 页面显示该次查询的口径来源（metric_view 后端限定名与 `revision`），随后显示列名与结果行；Genie One 会话不显示 SQL，Genie Agent 会话显示后端生成的受管查询 SQL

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
