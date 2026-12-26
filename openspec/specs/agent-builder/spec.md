# agent-builder Specification

## Purpose

Agent 构建与评测：在界面上创建、配置、校验 Genie Agent，并通过基准评测衡量效果。

## Requirements

### Requirement: Agent 列表
Agent 构建器 SHALL 列出已注册的 agent，显示名称、描述与所涉及的表，并标出当前身份是否可访问。

#### Scenario: 列出 agent
- **WHEN** 用户打开 Agent 构建器
- **THEN** 页面列出每个已注册 agent 的名称、描述与表

#### Scenario: 标注可访问性
- **WHEN** 当前身份无权访问某个 agent 的任何表
- **THEN** 该 agent 在列表中标注为当前身份不可访问

### Requirement: 创建 Agent
Agent 构建器 SHALL 支持新建 agent；标识必须唯一，名称、描述与表必须填写。

#### Scenario: 创建成功
- **WHEN** 用户填写标识、名称、描述与表并保存
- **THEN** 该 agent 出现在列表中，其定义文件被创建

#### Scenario: 标识重复
- **WHEN** 用户使用的标识已被占用
- **THEN** 保存被拒绝，页面说明标识重复

#### Scenario: 表不存在
- **WHEN** 用户填写的表在数据目录中不存在
- **THEN** 保存被拒绝，页面指出不存在的表

### Requirement: 配置定义
Agent 构建器 SHALL 支持编辑 agent 的表、知识库、业务规则、示例 SQL、可信资产与基准题。

#### Scenario: 编辑知识库
- **WHEN** 用户增删业务词、关联关系、指标定义或取值字典
- **THEN** 定义草稿随之更新

#### Scenario: 编辑示例与可信资产
- **WHEN** 用户添加一条示例 SQL 或一个可信资产及其参数
- **THEN** 定义草稿包含新增内容

#### Scenario: 编辑基准题
- **WHEN** 用户添加或修改基准题及其期望 SQL
- **THEN** 定义草稿包含基准题

### Requirement: 保存前校验
保存 agent 定义前 SHALL 执行与加载时相同的校验，校验失败时给出字段级错误且不保存。

#### Scenario: 示例 SQL 非法
- **WHEN** 某条示例 SQL 不是单条只读查询或引用了 agent 之外的表
- **THEN** 保存被拒绝，页面在示例 SQL 字段下显示错误

#### Scenario: 可信资产参数不一致
- **WHEN** 可信资产声明的参数与 SQL 中的占位符不一致
- **THEN** 保存被拒绝，页面在该资产下显示错误

#### Scenario: 校验通过
- **WHEN** 所有校验通过
- **THEN** 定义被保存，后续问数按新定义执行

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

### Requirement: 对话式生成定义
在 Agent 构建页通过 Genie Code 用自然语言生成的定义 SHALL 实时反映在构建表单中。

#### Scenario: 生成新定义
- **WHEN** 用户在 Agent 构建页用自然语言描述一个 agent
- **THEN** 表单字段被填充为生成的定义，用户可继续手工修改

#### Scenario: 修改已有字段
- **WHEN** 用户通过对话要求修改定义中的某个字段
- **THEN** 表单中对应字段更新

### Requirement: 运行评测
Agent 构建器 SHALL 能运行该 agent 的基准评测，显示准确率与逐题结果。

#### Scenario: 评测完成
- **WHEN** 用户对一个包含基准题的 agent 运行评测
- **THEN** 页面显示准确率，以及每道题的通过情况、问题、生成的 SQL 与结果

#### Scenario: 没有基准题
- **WHEN** agent 没有基准题
- **THEN** 页面说明无法评测，并提示先添加基准题

#### Scenario: 评测进行中
- **WHEN** 评测正在运行
- **THEN** 页面显示进行中状态，运行按钮不可用

#### Scenario: 评测出错
- **WHEN** 评测过程中某道题执行出错
- **THEN** 该题标记为失败并显示错误，评测继续完成其余题目

### Requirement: 评测历史
评测结果 SHALL 保存在服务端，页面显示该 agent 的历史评测记录。

#### Scenario: 查看历史
- **WHEN** 用户打开某个 agent 的评测页签
- **THEN** 页面按时间列出历史评测的准确率与时间

#### Scenario: 重启后仍可查看
- **WHEN** 服务重启后用户查看评测历史
- **THEN** 历史评测记录仍然存在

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

### Requirement: 试用 Agent
Agent 构建器 SHALL 提供入口，用当前定义打开该 agent 的问数会话。

#### Scenario: 试用
- **WHEN** 用户点击某个 agent 的试用入口
- **THEN** 问数页面打开并新建该 agent 的会话

#### Scenario: 当前身份不可访问
- **WHEN** 当前身份无权访问该 agent
- **THEN** 试用入口不可用，并说明原因
