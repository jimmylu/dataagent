# genie-chat Specification

## Purpose

对话式问数：在 Web 中与 Genie One 或某个 Genie Agent 多轮对话，实时看到回答、命中的 agent、SQL 调用与结果。

## Requirements

### Requirement: 入口选择
问数页面 SHALL 提供 Genie One 与当前身份可访问的每个 Genie Agent 作为入口；不可访问的 agent 不出现在入口列表中。

#### Scenario: 列出入口
- **WHEN** 用户打开问数页面
- **THEN** 页面列出 Genie One 与当前身份可访问的每个 agent

#### Scenario: 没有可访问的 agent
- **WHEN** 当前身份没有任何可访问的 agent
- **THEN** 页面说明 Genie One 暂时无法使用，不提供 agent 入口

#### Scenario: 打开已有会话时仍列出入口
- **WHEN** 用户打开一个已有会话
- **THEN** 页面仍列出 Genie One 与当前身份可访问的每个 agent，并标出该会话所属的入口

### Requirement: 会话管理
问数页面 SHALL 支持新建、切换、重命名与删除会话，会话列表按最近更新时间排列。

#### Scenario: 新建并切换
- **WHEN** 用户新建会话后又在列表中点开另一个会话
- **THEN** 主区域显示所选会话的消息，输入框回到可输入状态

#### Scenario: 重命名
- **WHEN** 用户给会话输入新名称
- **THEN** 会话列表显示新名称

#### Scenario: 删除会话
- **WHEN** 用户删除一个会话并确认
- **THEN** 该会话从列表中消失，不再显示其消息

### Requirement: 会话持久化
会话及其消息 SHALL 保存在服务端，刷新页面或服务重启后仍可查看并继续；选中的会话 SHALL 反映在地址栏中。

#### Scenario: 刷新页面
- **WHEN** 用户在会话中提问后刷新页面
- **THEN** 会话列表与消息仍在，可继续提问

#### Scenario: 服务重启
- **WHEN** 服务重启后用户打开该会话
- **THEN** 历史消息完整显示，后续问题仍包含之前的上下文

#### Scenario: 选中会话写入地址栏
- **WHEN** 用户选中某个会话
- **THEN** 地址栏包含该会话的标识，可直接复制分享

#### Scenario: 刷新后回到原会话
- **WHEN** 用户选中某个会话后刷新页面
- **THEN** 页面重新打开该会话，而不是落在新会话或最近一个会话

### Requirement: 流式回答
回答文本 SHALL 在生成过程中增量显示，一轮结束后回到可输入状态。

#### Scenario: 生成过程中
- **WHEN** agent 正在生成回答
- **THEN** 文本在生成过程中逐步出现

#### Scenario: 回答完成
- **WHEN** 一轮回答完成
- **THEN** 输入框恢复可用，等待下一轮

### Requirement: 命中的 agent
Genie One 会话在路由决定委派时 SHALL 立即显示命中的 agent，随后显示该 agent 的执行过程。

#### Scenario: 路由委派
- **WHEN** 路由决定把问题委派给某个 agent
- **THEN** 在该 agent 开始执行之前显示其名称与标识

#### Scenario: 路由未委派
- **WHEN** 路由没有委派给任何 agent
- **THEN** 会话不显示命中 agent，只显示路由的回复

#### Scenario: 委派失败
- **WHEN** 路由尝试委派给不存在或当前身份无权访问的 agent
- **THEN** 会话显示无法委派的说明，不执行任何查询

### Requirement: SQL 调用与结果
agent 调用 SQL 工具时，问数页面 SHALL 显示该次调用的 SQL，执行完成后显示结果；查询被拒绝或失败时 SHALL 显示错误信息且不显示结果表。

#### Scenario: 查询成功
- **WHEN** agent 执行一次查询并返回结果
- **THEN** 页面显示该查询的 SQL，随后显示列名与结果行

#### Scenario: 查询被拒绝或失败
- **WHEN** 查询被授权策略拒绝或数据库执行失败
- **THEN** 页面显示错误信息，不显示结果表

#### Scenario: 一轮多次查询
- **WHEN** 一轮中 agent 执行了多次查询
- **THEN** 每次查询各自显示 SQL 与结果

#### Scenario: 调用可信资产
- **WHEN** agent 调用一个可信资产
- **THEN** 页面显示该资产的名称、传入的参数与实际执行的 SQL，随后显示结果

### Requirement: 结果表格
查询结果 SHALL 以表格显示，包含列名与数据行，并支持按列排序；行数较多时 SHALL 只渲染可见区域的行。

#### Scenario: 显示结果
- **WHEN** 查询返回结果
- **THEN** 页面以表格显示列名与所有返回行

#### Scenario: 按列排序
- **WHEN** 用户点击某一列的表头
- **THEN** 结果按该列重新排序，再次点击切换升降序

#### Scenario: 达到行数上限
- **WHEN** 查询结果达到行数上限
- **THEN** 页面显示已截断的提示与实际返回行数

#### Scenario: 大量行只渲染可见区域
- **WHEN** 查询返回的行数超过表格的渲染阈值
- **THEN** 表格只渲染可见区域的行，滚动时按需显示其余行，全部返回行仍可浏览

#### Scenario: 大量行下排序
- **WHEN** 用户在行数超过渲染阈值的结果上按列排序
- **THEN** 排序作用于全部返回行，滚动到任意位置都保持该排序

### Requirement: 结果图表
当结果同时包含维度列与数值列时，问数页面 SHALL 允许把结果切换为图表，并可选择图表类型。

#### Scenario: 切换为图表
- **WHEN** 用户对包含维度列与数值列的结果选择图表视图
- **THEN** 页面按所选图表类型绘制图表，维度列为分类轴，数值列为数值轴

#### Scenario: 不适合图表
- **WHEN** 结果只有数值列或只有一列
- **THEN** 图表入口不可用，并说明原因

#### Scenario: 切回表格
- **WHEN** 用户从图表视图切回表格视图
- **THEN** 页面再次显示结果表格

### Requirement: 模式切换
Genie Agent 会话 SHALL 默认使用 Chat 模式，并提供 Chat 与 Agent 两种模式的切换；切换在下一轮生效且保留对话上下文。

#### Scenario: 默认模式
- **WHEN** 用户进入 Genie Agent 会话且未指定模式
- **THEN** 会话使用 Chat 模式

#### Scenario: 切换到 Agent 模式
- **WHEN** 用户切换到 Agent 模式后提问
- **THEN** 该轮按 Agent 模式执行，且能引用之前轮次的对话

#### Scenario: 切换回 Chat 模式
- **WHEN** 用户切换回 Chat 模式后提问
- **THEN** 该轮按 Chat 模式执行，对话上下文仍然保留

#### Scenario: Genie One 不支持模式切换
- **WHEN** 用户在 Genie One 会话中查看模式
- **THEN** 页面显示 Genie One 固定使用路由模式，不提供切换

### Requirement: 多轮上下文
同一会话中的后续问题 SHALL 在包含之前轮次的上下文中处理。

#### Scenario: 后续问题引用前文
- **WHEN** 用户在同一会话中先后输入两个问题，第二个引用第一个的结果
- **THEN** 第二个问题基于第一个问题的上下文作答

### Requirement: 停止生成
回答生成过程中，问数页面 SHALL 允许用户停止本轮；已生成的内容保留，会话回到可输入状态。

#### Scenario: 停止本轮
- **WHEN** 用户在回答生成过程中点击停止
- **THEN** 生成停止，已显示的内容保留，输入框恢复可用

### Requirement: 单轮失败不退出
某一轮执行失败时，问数页面 SHALL 显示错误信息并回到可输入状态，会话不退出。

#### Scenario: 轮次执行出错
- **WHEN** 某一轮因模型错误、数据库错误或工具调用上限而失败
- **THEN** 页面显示错误信息，输入框恢复可用，会话仍在

### Requirement: 提问输入
提问输入框 SHALL 支持多行输入，Enter 发送、Shift+Enter 换行；生成过程中禁用发送。

#### Scenario: 发送问题
- **WHEN** 用户输入问题后按 Enter
- **THEN** 问题作为新的一轮发送

#### Scenario: 多行输入
- **WHEN** 用户按 Shift+Enter
- **THEN** 输入框换行，不发送

#### Scenario: 生成过程中
- **WHEN** 回答正在生成
- **THEN** 发送不可用，停止按钮可用

### Requirement: 推荐问题
新会话 SHALL 显示可点击的推荐问题，点击后作为问题发送。

#### Scenario: 显示推荐问题
- **WHEN** 用户打开一个没有任何消息的新会话
- **THEN** 页面显示与所选入口相关的推荐问题

#### Scenario: 点击推荐问题
- **WHEN** 用户点击某个推荐问题
- **THEN** 该问题作为新的一轮发送

### Requirement: 回答渲染
回答中的 Markdown SHALL 被渲染，表格、列表与代码块按格式显示，代码块可复制。

#### Scenario: 渲染 Markdown
- **WHEN** 回答包含标题、列表、表格或代码块
- **THEN** 页面按对应格式显示，而不是原样输出符号

#### Scenario: 复制代码块
- **WHEN** 用户点击回答中代码块的复制按钮
- **THEN** 代码内容被复制到剪贴板

### Requirement: 按身份执行
每一轮问题 SHALL 按发送时的当前身份执行，并在该轮消息上显示所用身份。

#### Scenario: 指定身份的效果
- **WHEN** 用户以 `bob` 身份提问
- **THEN** 查询结果按 `bob` 的行过滤与列掩码返回，消息上显示 `bob`

#### Scenario: 切换身份后提问
- **WHEN** 用户切换身份后在新会话中提问
- **THEN** 该轮按新身份执行，消息上显示新身份
