# Spec Delta

## MODIFIED Requirements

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
