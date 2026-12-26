# Spec Delta

## MODIFIED Requirements

### Requirement: 从表跳到问数
表详情 SHALL 提供入口，用预填的问题打开问数会话，并可选择由 Genie One 或当前身份可访问的某个 Genie Agent 回答。

#### Scenario: 带着问题去问数
- **WHEN** 用户在表详情选择一个问题并点击去问数
- **THEN** 问数页面打开并新建会话，输入框预填该问题

#### Scenario: 没有可用 agent
- **WHEN** 当前身份没有任何可访问的 agent
- **THEN** 去问数入口不可用，并说明原因

#### Scenario: 选择 agent
- **WHEN** 用户在表详情选择某个 agent 并点击去问数
- **THEN** 问数页面打开并新建该 agent 的会话，输入框预填该问题

#### Scenario: 不选择 agent
- **WHEN** 用户不选择 agent 直接点击去问数
- **THEN** 问数页面打开并新建 Genie One 会话，输入框预填该问题

#### Scenario: 不可访问的 agent
- **WHEN** 某个 agent 不在当前身份的权限内
- **THEN** 该 agent 不出现在选择列表中

### Requirement: 样例行数上限
样例数据 SHALL 有行数上限，并在界面上说明显示的是样例而非全量。

#### Scenario: 达到上限
- **WHEN** 表的数据行数超过样例上限
- **THEN** 页面显示样例上限的说明与表的行数

#### Scenario: 恰好等于上限
- **WHEN** 表的数据行数恰好等于样例上限
- **THEN** 页面不显示达到上限的说明
