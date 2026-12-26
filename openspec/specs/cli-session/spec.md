# cli-session Specification

## Purpose

为用户提供产品级的交互式问数入口：选择 Genie One 或某个 Genie Agent，在多轮会话中实时看到模型回答、SQL 执行过程与结果。

## Requirements

### Requirement: 交互首页
裸 `genie` 启动后 SHALL 进入交互首页，列出可选入口：Genie One，以及当前用户可访问的每个 Genie Agent。

#### Scenario: 首页列出入口
- **WHEN** 用户运行 `genie` 且配置与数据库可用
- **THEN** 进入首页，并列出 Genie One 与当前用户可访问的每个 agent

#### Scenario: 从首页进入会话
- **WHEN** 用户在首页选择某个入口
- **THEN** 进入该入口的会话

#### Scenario: 从首页退出
- **WHEN** 用户在首页选择退出
- **THEN** 进程以成功状态退出

### Requirement: 直达子命令
`genie one` SHALL 直接进入 Genie One 会话；`genie agent` SHALL 直接进入 Genie Agent 会话，当前用户只有一个可访问 agent 时直接选中它。

#### Scenario: 直达 Genie One
- **WHEN** 用户运行 `genie one`
- **THEN** 直接进入 Genie One 会话，不显示首页

#### Scenario: 只有一个可访问 agent
- **WHEN** 用户运行 `genie agent` 且当前用户只有一个可访问的 agent
- **THEN** 直接进入该 agent 的会话

#### Scenario: 多个可访问 agent
- **WHEN** 用户运行 `genie agent` 且当前用户有多个可访问的 agent
- **THEN** 提示用户选择其中一个，再进入会话

#### Scenario: 没有可访问的 agent
- **WHEN** 用户运行 `genie agent` 且当前用户没有可访问的 agent
- **THEN** 显示说明并以非零状态退出

### Requirement: 多轮对话与上下文
会话 SHALL 持续接收用户输入，同一会话内的后续问题 SHALL 在包含之前轮次的上下文中处理。

#### Scenario: 后续问题引用前文
- **WHEN** 用户在同一会话中先后输入两个问题
- **THEN** 第二个问题在包含第一个问题的上下文中处理

#### Scenario: 清除上下文
- **WHEN** 用户输入 `/clear`
- **THEN** 之前的对话上下文被清除，后续问题不再引用之前的轮次

### Requirement: 取消当前轮次
会话 SHALL 在等待回答时响应 Ctrl-C：取消当前轮次并回到输入提示，会话不退出。

#### Scenario: 轮次进行中按 Ctrl-C
- **WHEN** 用户在某一轮回答生成过程中按 Ctrl-C
- **THEN** 该轮被取消，显示已取消的提示并回到输入提示

#### Scenario: 空闲时按 Ctrl-C
- **WHEN** 用户在输入提示处按 Ctrl-C
- **THEN** 会话不退出，输入缓冲被清空并重新显示输入提示

### Requirement: 退出
会话 SHALL 在用户输入 `/exit` 或按 Ctrl-D 时结束，并以成功状态退出。

#### Scenario: 斜杠命令退出
- **WHEN** 用户输入 `/exit`
- **THEN** 会话结束，进程以成功状态退出

#### Scenario: Ctrl-D 退出
- **WHEN** 用户在输入提示处按 Ctrl-D
- **THEN** 会话结束，进程以成功状态退出

### Requirement: 流式输出模型文本
会话 SHALL 在生成过程中增量输出模型文本，不等待整段回答完成。

#### Scenario: 回答生成中
- **WHEN** agent 正在生成回答
- **THEN** 文本在生成过程中增量显示

#### Scenario: 回答完成
- **WHEN** 某一轮回答完成
- **THEN** 回到输入提示等待下一轮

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

### Requirement: Genie One 显示命中的 agent
Genie One 会话 SHALL 在路由决定委派对象时立即显示命中的 Genie Agent，随后流式输出该 agent 的执行过程与回答。

#### Scenario: 路由委派时显示命中 agent
- **WHEN** 路由决定把问题委派给某个 agent
- **THEN** 在该 agent 开始执行之前显示其名称

#### Scenario: 命中 agent 的输出
- **WHEN** 被委派的 agent 执行查询并生成回答
- **THEN** 会话流式显示其 SQL、结果与回答文本

#### Scenario: 路由未委派
- **WHEN** 路由没有委派给任何 agent
- **THEN** 会话不显示命中 agent，只显示路由的回复

### Requirement: Genie One 委派失败
路由尝试委派给不存在或当前用户无权访问的 agent 时，会话 SHALL 不执行任何查询，并显示无法委派的说明。

#### Scenario: 委派给不可用的 agent
- **WHEN** 路由尝试委派给不存在或当前用户无权访问的 agent
- **THEN** 不执行任何查询，会话显示无法委派的说明

### Requirement: 模式切换
Genie Agent 会话 SHALL 默认使用 Chat mode，并 SHALL 提供 `/mode` 命令在 Chat 与 Agent 两种模式之间切换；切换在下一轮生效，对话上下文保留。

#### Scenario: 默认模式
- **WHEN** 用户进入 Genie Agent 会话且未指定模式
- **THEN** 会话使用 Chat mode

#### Scenario: 切换到 Agent mode
- **WHEN** 用户输入 `/mode agent`
- **THEN** 后续轮次使用 Agent mode，对话上下文保留

#### Scenario: 切换回 Chat mode
- **WHEN** 用户输入 `/mode chat`
- **THEN** 后续轮次使用 Chat mode，对话上下文保留

#### Scenario: 不带参数
- **WHEN** 用户输入 `/mode` 且不带参数
- **THEN** 显示当前模式与用法提示

### Requirement: 会话内命令
会话 SHALL 识别以 `/` 开头的命令：`/help`、`/exit`、`/clear`、`/mode`、`/agents`；不以 `/` 开头的输入 SHALL 作为问题发送给 agent。

#### Scenario: 帮助
- **WHEN** 用户输入 `/help`
- **THEN** 显示可用命令及其说明

#### Scenario: 未知命令
- **WHEN** 用户输入一个未定义的斜杠命令
- **THEN** 提示该命令不存在，并建议使用 `/help`

#### Scenario: 普通问题
- **WHEN** 用户输入不以 `/` 开头的文本
- **THEN** 该文本作为问题发送给 agent

### Requirement: 用户身份
会话 SHALL 以 `--user` 指定的用户身份运行（未指定时默认为 `alice`），所有查询按该用户的策略执行。

#### Scenario: 指定用户
- **WHEN** 用户以 `--user bob` 进入会话并提问
- **THEN** 查询按 bob 的行过滤与列掩码执行

#### Scenario: 默认用户
- **WHEN** 用户进入会话时未指定 `--user`
- **THEN** 会话以 `alice` 身份运行

#### Scenario: 未知用户
- **WHEN** 用户指定的 `--user` 不存在
- **THEN** 显示错误并以非零状态退出

### Requirement: 单轮失败不退出
某一轮执行失败时，会话 SHALL 显示错误信息并回到输入提示，会话不退出。

#### Scenario: 轮次执行出错
- **WHEN** 某一轮因模型错误、数据库错误或工具调用上限而失败
- **THEN** 显示错误信息并回到输入提示

### Requirement: 启动失败
启动阶段的失败 SHALL 显示可操作的错误信息并以非零状态退出，不进入会话。

#### Scenario: 缺少 API Key
- **WHEN** 启动时未配置 API Key
- **THEN** 显示如何配置的说明并以非零状态退出

#### Scenario: 数据库不存在
- **WHEN** 启动时演示数据库尚未生成
- **THEN** 提示先运行 `genie seed` 并以非零状态退出

### Requirement: 现有开发命令不变
`seed`、`agents`、`ask`、`evaluate`、`serve` 的行为 SHALL 保持不变。

#### Scenario: 原有命令
- **WHEN** 用户运行 `genie ask sales "问题"`
- **THEN** 输出答案、SQL 与结果行，与变更前一致
