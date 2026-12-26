# Spec Delta

## MODIFIED Requirements

### Requirement: 显示 SQL 工具事件
会话在 agent 调用 SQL 工具时 SHALL 显示该次调用的 SQL，并在执行完成后显示结果表；查询被拒绝或失败时 SHALL 显示错误信息且不显示结果表。

#### Scenario: 查询成功
- **WHEN** agent 执行一次查询并返回结果
- **THEN** 显示该查询的 SQL，随后以表格形式显示列名与结果行

#### Scenario: 查询被拒绝或失败
- **WHEN** 查询被授权策略拒绝或数据库执行失败
- **THEN** 显示错误信息，不显示结果表

#### Scenario: 一轮多次查询
- **WHEN** 某一轮中 agent 执行了多次查询
- **THEN** 每次查询各自显示 SQL 与结果

#### Scenario: 调用可信资产
- **WHEN** agent 调用一个可信资产
- **THEN** 显示该资产的名称、传入的参数与实际执行的 SQL，随后显示结果
