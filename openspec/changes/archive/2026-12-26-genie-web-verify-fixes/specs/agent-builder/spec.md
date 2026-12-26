# Spec Delta

## MODIFIED Requirements

### Requirement: 定义草稿
编辑中的定义 SHALL 自动保存为草稿，用户可把草稿保存为正式定义或放弃草稿；自动保存尚未触发时离开页面，最后一次输入也 SHALL 被保存。

#### Scenario: 刷新页面
- **WHEN** 用户编辑定义后刷新页面
- **THEN** 表单恢复刷新前的内容

#### Scenario: 放弃草稿
- **WHEN** 用户放弃草稿并确认
- **THEN** 表单恢复为已保存的定义

#### Scenario: 有未保存的修改
- **WHEN** 草稿与已保存的定义不同
- **THEN** 页面显示有未保存修改的提示

#### Scenario: 自动保存尚未触发时刷新
- **WHEN** 用户编辑定义后在自动保存的防抖窗口内刷新页面
- **THEN** 表单恢复刷新前最后一次输入的内容

### Requirement: 删除 Agent
Agent 构建器 SHALL 支持删除 agent，删除前需要确认；Genie Code 在 Agent 构建页 SHALL 也能删除 agent，并与界面使用同一实现。

#### Scenario: 删除
- **WHEN** 用户删除一个 agent 并确认
- **THEN** 该 agent 从列表中消失，其定义文件被移除

#### Scenario: 取消删除
- **WHEN** 用户在确认框中取消
- **THEN** agent 保持不变

#### Scenario: 审计删除
- **WHEN** 用户删除一个 agent 并确认
- **THEN** 审计日志新增一条记录，包含时间、操作者、删除动作、该 agent 与结果

#### Scenario: Genie Code 删除
- **WHEN** 用户在 Agent 构建页要求 Genie Code 删除某个 agent 并确认
- **THEN** 该 agent 从列表中消失，其定义文件被移除，审计日志新增一条操作者标记为 Genie Code 的记录
