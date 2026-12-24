# Tasks

## 1. 依赖

- [x] 1.1 在 `pyproject.toml` 增加 `rich` 依赖并运行 `uv sync`；验证：`uv run python -c "import rich"` 无报错，`uv.lock` 已更新

## 2. 事件与渲染

- [x] 2.1 实现会话事件类型与渲染层（`src/genie/session/events.py`、`src/genie/session/render.py`）：文本分片、SQL 工具调用、结果表、错误、命中的 agent；验证：`uv run pytest tests/test_session_render.py` 通过，覆盖查询成功、查询被拒绝或失败、一轮多次查询、命中 agent、非 TTY 输出
- [x] 2.2 实现流适配层（`src/genie/session/stream.py`）：把 agent 与 router 的 `stream` 事件转成会话事件，区分路由层与子 agent，工具调用取自 `updates` 的完整消息，文本取自 `messages` 分片；验证：`uv run pytest tests/test_session_stream.py` 通过（脚本化假模型，覆盖路由委派、子 agent 工具调用、文本不重复打印）

## 3. 会话循环

- [x] 3.1 实现会话状态与循环（`src/genie/session/loop.py`）：自己维护历史、每轮调用流适配层、Ctrl-C 取消当前轮次、`/exit` 与 Ctrl-D 退出、单轮失败后回到输入提示；验证：`uv run pytest tests/test_session_loop.py` 通过（注入输入流与假模型）
- [x] 3.2 实现会话内命令 `/help`、`/clear`、`/mode`、`/agents` 与未知命令提示，`/mode` 在下一轮生效且保留上下文；验证：`uv run pytest tests/test_session_loop.py` 中的命令用例通过
- [x] 3.3 实现启动检查与身份：缺少 API Key、数据库不存在、未知用户时显示可操作信息并以非零状态退出；`--user` 默认 `alice`，查询按该用户策略执行；验证：`uv run pytest tests/test_session_startup.py` 通过

## 4. 入口、文档与回归

- [x] 4.1 改造 `src/genie/cli.py`：裸 `genie` 进入首页（列出 Genie One 与可访问 agent、选择、退出），`genie one` 与 `genie agent` 直达，`genie agent` 在 0 / 1 / 多个可访问 agent 时分别给出说明、直接进入、提示选择；验证：`uv run pytest tests/test_cli.py` 通过
- [x] 4.2 更新 README：入口与子命令、会话内命令、模式切换、流式输出内容、已知限制；验证：`uv run genie --help` 与文档描述一致
- [x] 4.3 回归现有命令 `seed`、`agents`、`ask`、`evaluate`、`serve`；验证：`uv run pytest` 全绿

## 5. 集成验收

- [x] 5.1 真实模型端到端（Genie One）：`uv run genie one` 提问，确认先显示命中的 agent，再流式输出其 SQL、结果表与回答；验证：输出符合 spec 中「Genie One 显示命中的 agent」的场景
- [x] 5.2 真实模型端到端（Genie Agent）：`uv run genie agent` 提问后用 `/mode agent` 切换再提问，确认模式切换生效且上下文保留；验证：输出符合 spec 中「模式切换」的场景

## Workflow follow-up

- 用户审阅通过后进入 apply；实现完成并验证后再归档变更。
- 推送 `feat/interactive-cli` 并创建到 `main` 的 PR。
