# data-catalog Specification

## Purpose

数据目录：浏览与检索库表，查看列、注释与样例数据，并从表跳到问数或 SQL 工作区。

## Requirements

### Requirement: 库表浏览
数据目录 SHALL 按库列出当前身份可访问的表，并显示每张表的注释与列数。

#### Scenario: 浏览目录
- **WHEN** 用户打开数据目录
- **THEN** 页面按库分组列出当前身份可访问的表，并显示表注释与列数

#### Scenario: 无权访问的表
- **WHEN** 某张表不在当前身份的权限内
- **THEN** 该表不出现在目录中

### Requirement: 表详情
表详情 SHALL 显示列名、数据类型与注释，并提供受当前身份策略约束的样例行。

#### Scenario: 查看列
- **WHEN** 用户打开一张表
- **THEN** 页面列出该表的全部列、数据类型与注释

#### Scenario: 查看样例行
- **WHEN** 用户查看样例数据
- **THEN** 页面显示若干行样例，且样例遵守当前身份的行过滤与列掩码

#### Scenario: 样例加载失败
- **WHEN** 样例数据查询失败
- **THEN** 页面显示错误信息，列信息仍然可见

### Requirement: 目录检索
数据目录 SHALL 支持按表名、列名与注释检索表。

#### Scenario: 按表名检索
- **WHEN** 用户输入表名的一部分
- **THEN** 目录只显示表名匹配的表

#### Scenario: 按列名或注释检索
- **WHEN** 用户输入某个列名或注释中的词
- **THEN** 目录显示包含该列或该注释的表

#### Scenario: 没有匹配
- **WHEN** 检索词没有任何匹配
- **THEN** 页面显示没有匹配的提示

### Requirement: 从表跳到 SQL
表详情 SHALL 提供入口，用预填的查询打开 SQL 工作区。

#### Scenario: 用 SQL 打开
- **WHEN** 用户在表详情点击用 SQL 打开
- **THEN** SQL 工作区打开，编辑器预填对该表的查询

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
