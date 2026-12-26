# genie-code Specification

## Purpose

页面级 Genie Code：从任意页面打开，关联当前页面，通过与界面相同的动作生成或修改该页面的内容。

## Requirements

### Requirement: 随处打开
Genie Code 面板 SHALL 能从任何产品面打开与收起，收起后不遮挡主内容。

#### Scenario: 从页面打开
- **WHEN** 用户在任一产品面点击 Genie Code 入口
- **THEN** 面板打开，并显示与该页面的关联

#### Scenario: 快捷键开关
- **WHEN** 用户按下 Genie Code 的快捷键
- **THEN** 面板在打开与收起之间切换

#### Scenario: 切换页面不中断对话
- **WHEN** 面板打开时用户切换到另一个产品面
- **THEN** 面板中的对话保持不变，关联的页面更新为新页面

### Requirement: 页面关联
Genie Code SHALL 把当前页面作为上下文随每条消息发送，上下文包含页面标识、选中对象与当前资源摘要；选中对象与资源摘要 SHALL 放在系统提示中，用户消息只包含用户自己的话。

#### Scenario: 显示关联页面
- **WHEN** 用户打开面板
- **THEN** 面板顶部显示当前关联的页面名称

#### Scenario: 切换页面后的上下文
- **WHEN** 用户切换页面后发送消息
- **THEN** 该消息携带新页面的上下文，Genie Code 的回答与动作针对新页面

#### Scenario: 带选中对象
- **WHEN** 用户在页面上选中某个对象后发送消息
- **THEN** 上下文包含该对象，Genie Code 的动作针对该对象

#### Scenario: 上下文放在系统提示中
- **WHEN** 用户在选中某个对象的页面上发送消息
- **THEN** 发给模型的系统提示包含页面标识、选中对象与当前资源摘要，用户消息中不包含这些内容

### Requirement: 生成与修改页面
Genie Code SHALL 通过调用当前页面的动作创建或修改页面内容，页面随之更新，无需手动刷新。

#### Scenario: 在仪表盘页生成组件
- **WHEN** 用户在仪表盘页要求 Genie Code 生成一个图表
- **THEN** 仪表盘出现对应组件并显示其数据

#### Scenario: 在 Agent 构建页对话式生成
- **WHEN** 用户在 Agent 构建页用自然语言描述一个 agent
- **THEN** 构建表单的字段被填充为生成的定义

#### Scenario: 在 SQL 工作区生成查询
- **WHEN** 用户在 SQL 工作区要求 Genie Code 写一个查询
- **THEN** 编辑器内容被替换为生成的 SQL

#### Scenario: 修改已有内容
- **WHEN** 用户要求 Genie Code 修改页面上已有的对象
- **THEN** 该对象按要求更新，页面显示更新后的内容

### Requirement: 动作范围
Genie Code SHALL 只能执行当前页面登记的动作以及通用只读动作，不能执行其他页面的写动作。

#### Scenario: 执行未登记的动作
- **WHEN** Genie Code 尝试执行当前页面没有登记的动作
- **THEN** 该动作被拒绝，面板说明动作不可用

#### Scenario: 跨页面写操作
- **WHEN** 用户在仪表盘页要求 Genie Code 修改 Agent 定义
- **THEN** Genie Code 说明该操作属于 Agent 构建页，不在本页面的动作范围内

#### Scenario: 通用只读动作
- **WHEN** Genie Code 需要检索目录或列出 agent
- **THEN** 它可以使用与页面无关的只读动作

### Requirement: 人机同一套动作与权限
Genie Code 执行的动作 SHALL 与界面按钮使用同一实现与同一权限校验，并按当前身份执行。

#### Scenario: 界面上可完成的操作
- **WHEN** 某个操作在界面上可以通过按钮完成
- **THEN** Genie Code 在同一页面上可以完成同一操作

#### Scenario: 当前身份无权
- **WHEN** 当前身份无权完成某个动作
- **THEN** 动作被拒绝，面板说明原因，页面内容不变

### Requirement: 操作步骤可见
Genie Code 执行的每个动作 SHALL 在面板中显示为步骤，包含动作名称、入参摘要与结果摘要；步骤引用的每种对象 SHALL 可点击并定位到该对象。

#### Scenario: 显示步骤
- **WHEN** Genie Code 执行一个动作
- **THEN** 面板在回答中显示该步骤及其名称、入参摘要与结果摘要

#### Scenario: 步骤指向的对象
- **WHEN** 步骤创建或修改了页面上的对象
- **THEN** 步骤中包含该对象的引用，点击后定位到页面上的该对象

#### Scenario: 引用 agent 草稿
- **WHEN** 步骤创建或修改了 agent 定义
- **THEN** 步骤中的引用可点击，点击后打开该 agent 的构建页面

#### Scenario: 引用评测
- **WHEN** 步骤运行了一次评测
- **THEN** 步骤中的引用可点击，点击后打开该 agent 的评测页签并定位到该次评测

#### Scenario: 引用策略
- **WHEN** 步骤修改了策略
- **THEN** 步骤中的引用可点击，点击后打开治理页面的策略

#### Scenario: 引用执行历史
- **WHEN** 步骤执行了一次查询
- **THEN** 步骤中的执行历史引用可点击，点击后打开 SQL 工作区并定位到该条历史

### Requirement: 撤销
写动作的每个步骤 SHALL 提供撤销，撤销后资源恢复到执行前的版本；撤销 SHALL 不丢弃该步骤之后的修订。

#### Scenario: 撤销一步
- **WHEN** 用户点击某个写动作步骤上的撤销
- **THEN** 该动作修改的内容恢复到执行前的状态，页面对应更新

#### Scenario: 没有可撤销的版本
- **WHEN** 某个步骤没有可恢复的上一版
- **THEN** 该步骤不提供撤销

#### Scenario: 之后的步骤改过同一资源
- **WHEN** 后面的步骤修改了与前面某个写步骤相同的资源
- **THEN** 前面的这个步骤不提供撤销

#### Scenario: 撤销保留其他资源的修订
- **WHEN** 用户撤销某个步骤，而之后的步骤只修改了其他资源
- **THEN** 该步骤修改的资源恢复到执行前的状态，之后步骤对其他资源的修改保持不变

#### Scenario: 撤销被拒绝时不部分恢复
- **WHEN** 用户撤销包含多个写步骤的一轮，其中某个步骤已不可撤销
- **THEN** 撤销被拒绝并说明原因，这一轮中没有任何资源被恢复

### Requirement: 删除需确认
删除类动作 SHALL 先在面板中显示待确认的步骤，用户确认后才执行。

#### Scenario: 确认删除
- **WHEN** Genie Code 要删除某个对象并显示待确认步骤，用户点击确认
- **THEN** 对象被删除，页面随之更新

#### Scenario: 取消删除
- **WHEN** 用户在待确认步骤上点击取消
- **THEN** 对象保持不变，Genie Code 得知操作未执行

### Requirement: 动作失败不中断
动作执行失败时，Genie Code SHALL 在步骤中显示错误信息，会话继续。

#### Scenario: 动作失败
- **WHEN** Genie Code 执行的某个动作失败
- **THEN** 面板在对应步骤显示错误信息，之后仍可继续对话

### Requirement: 操作审计
Genie Code 执行的每个动作 SHALL 写入审计日志，操作者标记为 Genie Code 并记录其实际身份；入参不符合动作入参约定的调用也 SHALL 记录为失败。

#### Scenario: 记录写动作
- **WHEN** Genie Code 执行一个写动作
- **THEN** 审计日志新增一条记录，包含时间、动作、资源、结果、Genie Code 标记与实际身份

#### Scenario: 记录被拒绝的动作
- **WHEN** Genie Code 的某个动作被拒绝
- **THEN** 审计日志新增一条结果为失败的记录

#### Scenario: 记录入参不合法的调用
- **WHEN** Genie Code 用不符合动作入参约定的参数调用某个动作
- **THEN** 该动作不执行，审计日志新增一条结果为失败的记录，包含该动作与所针对的资源

### Requirement: 流式呈现
Genie Code 的回答 SHALL 增量显示，动作步骤在执行时实时出现。

#### Scenario: 回答生成中
- **WHEN** Genie Code 正在生成回答
- **THEN** 文本在生成过程中逐步出现

#### Scenario: 步骤实时出现
- **WHEN** Genie Code 开始执行一个动作
- **THEN** 面板立即显示该步骤的进行中状态，完成后更新为结果

### Requirement: 停止生成
生成过程中，Genie Code SHALL 允许用户停止；已完成的步骤保留，未执行的动作不再执行。

#### Scenario: 停止
- **WHEN** 用户在 Genie Code 执行过程中点击停止
- **THEN** 生成停止，已完成的步骤及其页面改动保留，输入框恢复可用

### Requirement: 会话持久化
Genie Code 的对话与步骤 SHALL 保存在服务端，重新打开面板后可继续。

#### Scenario: 重新打开面板
- **WHEN** 用户关闭面板后再次打开
- **THEN** 面板显示之前的对话与步骤，可继续对话

#### Scenario: 刷新页面
- **WHEN** 用户刷新页面后打开面板
- **THEN** 对话与步骤仍然存在

### Requirement: 动作清单
面板 SHALL 能查看当前页面可用的动作及其说明。

#### Scenario: 查看动作清单
- **WHEN** 用户在面板中打开动作清单
- **THEN** 面板列出当前页面的每个动作及其说明

#### Scenario: 切换页面后更新
- **WHEN** 用户切换到另一个页面后查看动作清单
- **THEN** 清单显示新页面的动作
