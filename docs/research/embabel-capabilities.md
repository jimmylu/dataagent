# Embabel Agent 框架能力调研（基于 vendor 源码）

> 调研范围：仅依据仓库内 `vendor/embabel-agent/` 的源码与文档（README.md、CLAUDE.md、`embabel-agent-docs/`、`specs/`、各模块 `pom.xml` 与源码）。
> 文中所有出处均为**相对仓库根目录**的 `路径:行号`（根目录 = `/Users/jimmylu/Documents/oppotunities/embebel_project/data_agent`）。
> 无法从源码确认的内容一律写“未在源码中确认”，不做推测。

## 0. 调研基线

- vendor 源码 HEAD：`bfc53595e`（2026-12-22，提交信息 `[maven-release-plugin] prepare for next development iteration`），`git describe` = `v1.5.6-1-gbfc53595e`；最近一次发布提交为 `812e99f72 [maven-release-plugin] prepare release v1.5.6`（`vendor/embabel-agent` 的 git 历史）。
- vendor 目录被项目 `.gitignore` 忽略：`.gitignore:10`（`/vendor/**`）。
- 项目当前依赖版本：`pom.xml:21`（`<embabel-agent.version>1.5.5</embabel-agent.version>`），使用 `embabel-agent-starter`、`embabel-agent-starter-shell`、`embabel-agent-starter-openai`、`embabel-agent-test`（`pom.xml:29-51`）；Spring Boot parent 4.1.1（`pom.xml:8`），Java 21（`pom.xml:20`）。
- **vendor 版本与项目依赖版本不同**：vendor 为 `1.5.7-SNAPSHOT`，项目用 `1.5.5`。

---

## 1. 版本与许可

### 1.1 版本号

- vendor 根 POM 版本：`vendor/embabel-agent/pom.xml:11` → `1.5.7-SNAPSHOT`（groupId `com.embabel.agent`，artifactId `embabel-agent-parent`，`vendor/embabel-agent/pom.xml:9-12`）。
- 父 POM：`com.embabel.build:embabel-build-parent:2.0.6`（`vendor/embabel-agent/pom.xml:5-7`）。
- 外部 BOM 版本：`embabel-common.version = 2.0.7`（`vendor/embabel-agent/pom.xml:19`），通过 `embabel-common-dependencies` 导入（`vendor/embabel-agent/pom.xml:66-82`）。
- README 文档徽章仍指向 `1.5.0-SNAPSHOT` 文档站（`vendor/embabel-agent/README.md:5`）。

### 1.2 模块清单

根 POM 声明的 22 个模块（`vendor/embabel-agent/pom.xml:24-47`）：

`embabel-agent-api`、`embabel-agent-systemone`、`embabel-agent-typesafe`、`embabel-agent-cloudflare`、`embabel-agent-cache`、`embabel-agent-jdbc`、`embabel-agent-a2a`、`embabel-agent-autoconfigure`、`embabel-agent-code`、`embabel-agent-common`、`embabel-agent-domain`、`embabel-agent-dependencies`、`embabel-agent-mcp`、`embabel-agent-observability`、`embabel-agent-rag`、`embabel-agent-shell`、`embabel-agent-skills`、`embabel-agent-starters`、`embabel-agent-test-support`、`embabel-agent-openai`、`embabel-agent-anthropic`、`embabel-agent-onnx`。

- 文档模块 `embabel-agent-docs` 只在 profile `embabel-agent-docs` 下构建（`vendor/embabel-agent/pom.xml:228-237`）。
- 聚合子模块：
  - `embabel-agent-starters` 下 29 个 starter（目录 `vendor/embabel-agent/embabel-agent-starters/`）。
  - `embabel-agent-rag` 聚合 4 个子模块：`rag-core`、`rag-pipeline`、`rag-lucene`、`rag-tika`（`vendor/embabel-agent/embabel-agent-rag/pom.xml:22-27`）。目录 `embabel-agent-rag-neo/` 存在但只有空的 `src/tests`，且**不在** modules 列表中。
  - `embabel-agent-mcp` 含 `embabel-agent-mcpserver`、`embabel-agent-mcp-security`；`embabel-agent-common` 含 `embabel-agent-ai`、`embabel-agent-byok`、`embabel-agent-webmvc`；`embabel-agent-cache` 含 `embabel-agent-cache-core`；`embabel-agent-test-support` 含 `test`、`test-common`、`test-internal`；`embabel-agent-autoconfigure` 含 platform / shell / mcpserver / mcpserver-security / jdbc / a2a / observability / netty-client 及 `models/` 下各 provider 自动配置。
- 主源码文件数（`src/main` 下 .kt/.java，按顶层目录）：`embabel-agent-api` 547、`embabel-agent-common/embabel-agent-ai` 70、`embabel-agent-rag/embabel-agent-rag-core` 66、`embabel-agent-mcp/embabel-agent-mcpserver` 30、`embabel-agent-rag/embabel-agent-rag-pipeline` 28、`embabel-agent-skills` 26、`embabel-agent-a2a` 20、`embabel-agent-observability` 17、`embabel-agent-code` 16、`embabel-agent-jdbc` 1。

### 1.3 许可证

- Apache License 2.0：`vendor/embabel-agent/LICENSE:1-3`（`Apache License / Version 2.0, January 2004`）。
- README 中的 License 徽章指向 Apache-2.0：`vendor/embabel-agent/README.md:30`。
- 各源文件头均为 Apache 2.0 版权声明（例如 `vendor/embabel-agent/embabel-agent-api/src/main/kotlin/com/embabel/agent/api/common/Ai.kt:1-14`）。

### 1.4 README 对项目定位与成熟度的描述

- 定位（原文）：`Embabel (Em-BAY-bel) is a framework for authoring agentic flows on the JVM that seamlessly mix LLM-prompted interactions with code and domain models. Supports intelligent path finding towards goals. Written in Kotlin but offers a natural usage model from Java. From the creator of Spring.`（`vendor/embabel-agent/README.md:35-40`）
- 核心概念：Actions / Goals / Conditions / Domain model / Plan（`vendor/embabel-agent/README.md:49-62`），其中“Plans are dynamically formulated by the system, not the programmer. The system replans after the completion of each action …”（`README.md:58-61`）。
- 差异化主张：Sophisticated planning（`README.md:70-74`）、Superior extensibility and reuse（`README.md:75-78`）、Strong typing（`README.md:79-82`）、Platform abstraction（`README.md:85-87`）、Designed for LLM mixing（`README.md:88-92`）、Built on Spring and the JVM（`README.md:93-96`）、Designed for testability（`README.md:97`）。
- 成熟度（原文）：`This project is in its early stages, but we have big plans.`（`vendor/embabel-agent/README.md:769`）。
- 文档对模块状态定义了三档：Stable / Incubating / Experimental（`vendor/embabel-agent/embabel-agent-docs/src/main/asciidoc/modules/page.adoc:6-16`），并给出各模块状态，例如：
  - `embabel-agent-api` = Stable（`modules/page.adoc:30-34`）
  - `embabel-agent-domain` = Incubating（`modules/page.adoc:36-40`）
  - `embabel-agent-a2a` = Incubating（`modules/page.adoc:49-53`）
  - `embabel-agent-code` = Stable（`modules/page.adoc:55-59`）
  - `embabel-agent-mcpserver` = Stable（`modules/page.adoc:73-77`）
  - `embabel-agent-skills` = Experimental（`modules/page.adoc:103-107`）
  - `embabel-agent-rag-core` / `rag-lucene` = Stable，`rag-tika` = Incubating（`modules/page.adoc:124-140`）
  - `embabel-agent-test` = Incubating（`modules/page.adoc:288-292`）
  - 文档未列入 `embabel-agent-jdbc`、`embabel-agent-cache`、`embabel-agent-observability`、`embabel-agent-systemone`、`embabel-agent-typesafe`、`embabel-agent-cloudflare` 的状态行（`modules/page.adoc:20-326` 全表内未见）。
- 实验性 API 约定：`Any type or method annotated with the @ApiStatus.Experimental annotation is not guaranteed to be stable.`（`modules/page.adoc:328-335`）。
- API 演进策略：`We strive to avoid breaking changes.`；应用代码不应依赖 `com.embabel.agent.spi` 包（`embabel-agent-docs/src/main/asciidoc/reference/api-evolution/page.adoc:4-19`）。
- 文档模块编写规范见 `vendor/embabel-agent/CLAUDE.md:30-56`（Asciidoctor；示例代码不得编造，只能来自指定仓库）。
- “Dog Food Policy / extreme dogfooding”：`vendor/embabel-agent/README.md:555-561`。

---

## 2. 核心编程模型

### 2.1 注解模型

- `@Agent`：Spring stereotype，标注类即成为 agent 并注册为 Spring bean；必须提供 `description`（`embabel-agent-docs/src/main/asciidoc/reference/annotations/page.adoc:7-20`）。源码：`vendor/embabel-agent/embabel-agent-api/src/main/kotlin/com/embabel/agent/api/annotation/annotations.kt:79-91`，其中 `planner` 默认 `PlannerType.GOAP`（`annotations.kt:84`），还有 `actionRetryPolicy`（默认 max-attempts 5、backoff 10s、multiplier 5.0 等，`annotations.kt:62-71`）、`delay`、`opaque`、`scan`、`beanName`。
- `@EmbabelComponent`：只贡献 actions/goals/conditions，本身不是 agent，常与 Utility AI 搭配（`reference/annotations/page.adoc:22-29`；`annotations.kt:30-43`）。
- `@Action`：方法级；参数类型即前置条件（从 blackboard 绑定），返回类型即效果（`annotations.kt:150-212`）。可配置项：`pre`/`post`（`annotations.kt:202-203`）、`canRerun`（204）、`readOnly`（205）、`clearBlackboard`（206）、`trigger`（212）、`cost`/`value`/`costMethod`/`valueMethod`（`annotations.kt:172-176`）、`delayMs`（文档 `reference/annotations/page.adoc:31-58`）。文档说明“Application developers don't usually have to deal with these concepts directly, as most conditions result from data flow defined in code”（`vendor/embabel-agent/README.md:64-66`）。
- `@AchievesGoal`：加在 `@Action` 方法上，表示该 action 完成即达成某个 goal；每个被标注方法会生成一个 `Goal`（`vendor/embabel-agent/embabel-agent-api/src/main/java/com/embabel/agent/api/annotation/AchievesGoal.java:20-60`；文档 `reference/annotations/page.adoc:1033-1035`）。属性：`description`（用于根据用户输入选择 goal）、`value`、`tags`、`examples`、`export`（`AchievesGoal.java:31-59`）。
- `@Condition`（`annotations.kt:95-109`；文档 `reference/annotations/page.adoc:306-316`，含 SpEL 动态条件 `317-554`）、`@Cost`（`annotations.kt:113-141`；文档 `reference/annotations/page.adoc:172-175`）。
- `@State`：`annotations.kt:227`；状态机式工作流见 `reference/states/page.adoc:1-853`（含循环状态 `89-137`、HITL `689-732`）。
- `@Export(remote = true)`：把 goal 导出为远程（MCP）工具（`vendor/embabel-agent/embabel-agent-api/src/main/java/com/embabel/agent/api/annotation/Export.java:21-36`；`reference/integrations/page.adoc:88-100`）。
- 动作方法实现就是普通方法，唯一特殊之处是可注入 `OperationContext` 访问 blackboard 与调用 LLM（`reference/annotations/page.adoc:1026-1031`）。
- 另一种写法：Kotlin DSL `agent { }` / `action { }`（`vendor/embabel-agent/README.md:100-106`；`reference/dsl/page.adoc:1-159`）；标准工作流构建器 `RepeatUntil`、`ScatterGather` 等（`vendor/embabel-agent/embabel-agent-api/src/main/kotlin/com/embabel/agent/api/common/workflow/loop/`、`.../workflow/control/`）。
- 嵌套进程 / 子 agent：`ActionContext.asSubProcess` 与 `@RunSubagent`（`reference/annotations/page.adoc:1270-1650`）。

### 2.2 规划机制

- 规划步骤可插拔（`vendor/embabel-agent/README.md:110`），默认 GOAP（`README.md:112-115`），并内置 Utility AI（`README.md:117-122`）。
- `PlannerType` 枚举（`vendor/embabel-agent/embabel-agent-api/src/main/kotlin/com/embabel/agent/api/common/PlannerType.kt:22-51`）：`GOAP(needsGoals = true)`（默认，`:29`）、`UTILITY(needsGoals = false)`（`:35`）、`HYBRID(needsGoals = true)`（`:49`）、`SUPERVISOR(needsGoals = true)`（`:51`）。
- 文档对四种 planner 的定位（`reference/planners/page.adoc:9-30`）：
  - GOAP：Goal-oriented, deterministic planning. Plans a path from current state to goal using preconditions and effects.
  - Utility：Selects the highest-value available action at each step. Ideal when you don't know the outcome upfront.（`reference/planners/page.adoc:35-56`）
  - Hybrid：像 Utility 一样选动作，但一旦任何已注册 goal 已满足就退出（`reference/planners/page.adoc:468-517`）。
  - Supervisor：LLM-orchestrated composition. An LLM selects which actions to call based on type schemas and gathered artifacts.（`reference/planners/page.adoc:27-29`）
- 规划实现类：`AStarGoapPlanner`（`.../plan/goap/astar/AStarGoapPlanner.kt`）、`OptimizingGoapPlanner`（`.../plan/goap/OptimizingGoapPlanner.kt`）、`UtilityPlanner`、`HybridUtilityPlanner`（`.../plan/utility/`）；世界状态判定 `BlackboardWorldStateDeterminer`（`.../agent/core/support/BlackboardWorldStateDeterminer.kt`）。README-appendix 描述了 Action/Condition/Blackboard/WorldState/Plan/GoapPlanningSystem 的关系与 A* 流程（`vendor/embabel-agent/README-appendix.md:5-60`）。
- 规划循环：每个 action 执行后重新规划，形成 OODA loop（`reference/flow/page.adoc:50-75`；`vendor/embabel-agent/README.md:58-62`）。
- 进程执行：`tick()`（单步）与 `run()`（尽可能执行到完成/失败/等待）（`reference/flow/page.adoc:35-40`；`vendor/embabel-agent/embabel-agent-api/src/main/kotlin/com/embabel/agent/core/AgentProcess.kt:252`、`:261`）。
- 两种进程实现：`SimpleAgentProcess`（默认，每个 planning tick 选一个最优 action 顺序执行）与 `ConcurrentAgentProcess`（并行执行所有当前可达成 action，属性 `embabel.agent.platform.process-type=CONCURRENT`）（`reference/agent-process/page.adoc:8-92`；源码 `.../agent/core/support/SimpleAgentProcess.kt`、`ConcurrentAgentProcess.kt`）。并发模式下多个 `ReplanRequestedException` 只有第一个被采纳，其余被丢弃（`reference/agent-process/page.adoc:61-77`）。
- 进程状态：`NOT_STARTED / RUNNING / COMPLETED / FAILED / TERMINATED / KILLED / STUCK / WAITING / PAUSED`（`reference/flow/page.adoc:21-33`）。
- 轻量封装：`UtilityInvocation`（`reference/planners/page.adoc:395-467`）、`SupervisorInvocation`（`reference/planners/page.adoc:949-1232`），源码在 `.../agent/api/invocation/`。

### 2.3 `Ai` / `PromptRunner` / `LlmOptions`

- `Ai` 接口（`vendor/embabel-agent/embabel-agent-api/src/main/kotlin/com/embabel/agent/api/common/Ai.kt:33`）是“Gateway to AI functionality in the context of an operation”，同时覆盖 LLM 与 embedding：
  - `withLlm(llm: LlmOptions)`（`Ai.kt:53`）、`withLlm(model: String)`（`:60`）、`withLlmByRole(role)`（`:70`）、`withAutoLlm()`（`:79`）、`withDefaultLlm()`（`:87`）、`withFirstAvailableLlmOf(vararg llms)`（`:91`）、`withLlmService(llmService)`（`:100`，注释说明用于 BYOK、测试、动态 provider 选择）。
  - `decisions()` / `classifications()` 带 `@ApiStatus.Experimental`（`Ai.kt:116`、`:132`）。
- `PromptRunner`（`.../agent/api/common/PromptRunner.kt:62`）：不可变，`with*` 方法演进配置，可在 action 内复用（`PromptRunner.kt:51-61`）。主要能力：
  - 模型：`withLlm`（`:92`）、`withLlmService`（`:99`）
  - 工具：`withToolGroup` 系列（`:130-177`）、`withToolObject(s)`（`:186-212`）、`withTool(s)`（`:221-240`）
  - 引用/提示：`withReference(s)`（`:248-263`）、`withSystemPrompt`（`:269`）、`withPromptContributor(s)`（`:280-312`）
  - 校验与拦截：`withGuardRails`（`:331`）、`withToolLoopInspectors`（`:340`）、`withToolLoopTransformers`（`:349`）、`withToolCallInspectors`（`:361`）
  - 上下文：`withToolCallContext`（`:385`、`:393`）、`withToolNotFoundPolicy`（`:405`）、`withMaxToolIterations`（`:418`）
  - 终端操作：`creating(Class)`（`:431`）、`rendering(template)`（`:439`）、`streaming()`（`:463`）、`thinking()`（`:491`）、`respond(...)`（`:514`）
  - `Creating<T>` 支持示例、字段过滤、校验开关（`:537-690`）；扩展函数 `createObject` / `create` / `createObjectIfPossible`（`:1001-1016`）。
- `LlmOptions`（`vendor/embabel-agent/embabel-agent-common/embabel-agent-ai/src/main/kotlin/com/embabel/common/ai/model/LlmOptions.kt:217-243`）：`modelSelectionCriteria`、`model`、`role`、`temperature`、`frequencyPenalty`、`maxTokens`、`presencePenalty`、`topK`、`topP`、`thinking`、`timeout`、`extensions`（provider 私有扩展）、`reasoningEffort`；`criteria` 派生属性按 `modelSelectionCriteria → model → role → PlatformDefault` 解析（`LlmOptions.kt:292-305`）。`Thinking`（`:28-139`）与 `ReasoningEffort`（`:162-167`）为跨 provider 的思考/推理强度抽象。
- 文档中的用法示例：`ai.withLlm(OpenAiModels.GPT_41).createObjectIfPossible(...)`（`vendor/embabel-agent/README.md:233-243`）。

### 2.4 能否表达开放式、循环式、由模型自主决定下一步的 agent loop

源码与文档呈现的是**两层结构**：

1. **进程层（action 图 + planner）**：
   - 以预定义动作图为主。README 明确写道：`Even in open mode, the platform will only perform individual steps that have been specified. (Of course, steps may themselves be LLM transforms, in which case the prompts are controlled by user code but the results are still non-deterministic.)`（`vendor/embabel-agent/README.md:145-148`）；`Open mode is the most powerful, but least deterministic.`（`README.md:141`）。
   - 三种平台模式 Focused / Closed / Open（`README.md:126-140`）；Open 模式由 LLM 在所有 goal 中选一个，再动态组装一个可使用任意 agent 的 action 的 agent（`reference/invoking/page.adoc:903-912`）。
   - “Evolving”模式（运行中增删 goal/agent）被列为 **Possible future modes**，尚未实现（`README.md:150-155`）。
   - 循环可通过状态 + `clearBlackboard` 表达（`reference/annotations/page.adoc:60-113`；`reference/states/page.adoc:89-137`）。
   - 由模型决定下一步的进程级编排由 **Supervisor planner** 提供：LLM 根据类型 schema 决定调用哪个 action（`reference/planners/page.adoc:591-640`），且工具可见性受 blackboard 约束（currying，`reference/planners/page.adoc:901-929`）。文档明确其非确定性：`Unlike GOAP and Utility, the Supervisor planner is non-deterministic.`（`reference/planners/page.adoc:596-601`），并列出不推荐场景（需要可复现/可审计、严格依赖顺序、关心延迟与成本，`reference/planners/page.adoc:636-640`）。
   - Utility AI 面向“没有明确终点的探索”（`reference/planners/page.adoc:37-56`）。
   - 工具可以主动触发重规划：`ReplanningTool` 执行后把结果写入 blackboard 并抛 `ReplanRequestedException` 以终止 tool loop 并重新规划（`vendor/embabel-agent/embabel-agent-api/src/main/kotlin/com/embabel/agent/api/tool/ReplanningTools.kt:36-72`）。
2. **单次 LLM 调用层（模型自主 tool loop）**：
   - `ToolLoop`：“Execute a conversation with tool calling until completion.”（`vendor/embabel-agent/embabel-agent-api/src/main/kotlin/com/embabel/agent/spi/loop/ToolLoop.kt:32-47`）。
   - `DefaultToolLoop` 是 `while (state.iterations < maxIterations)` 的循环，模型返回 tool calls 就执行并继续（`.../spi/loop/support/DefaultToolLoop.kt:71-97`），超过上限抛 `MaxIterationsExceededException`（`:250`）；默认上限 20（`:75`；`.../api/tool/config/ToolLoopConfiguration.kt:60-71`）。
   - Agentic tools（由 LLM 编排子工具的“工具内 agent”）：`SimpleAgenticTool` / `PlaybookTool` / `StateMachineTool`（`reference/tools/page.adoc:1891-1990`；接口 `.../api/tool/agentic/AgenticTool.kt:65-111`）。文档提醒：`For complex workflows with defined outputs, branching logic, loops, or state management, use Embabel's GOAP planner, Utility AI, or @State workflows instead.`（`reference/tools/page.adoc:1988-1989`）。
   - Subagent（把 agent 交接作为工具）：`reference/tools/page.adoc:1621-1890`。

---

## 3. 工具调用

### 3.1 工具如何暴露给模型

- 两种方式：`PromptRunner` 上提供**进程内 tool instance**（方法标注 Embabel `@LlmTool` 或 Spring AI `@Tool`），或在 action / `PromptRunner` 级指定 **tool group**（`reference/tools/page.adoc:4-13`）。
- `@LlmTool`：`vendor/embabel-agent/embabel-agent-api/src/main/kotlin/com/embabel/agent/api/annotation/LlmTool.kt:24-56`（`description`、`name`、`returnDirect`、`category`、`metadata`）。工具类可以有状态，常是领域对象（`reference/tools/page.adoc:54-57`）；领域对象上的 `@Tool` 方法会在其“在作用域内”时自动暴露给 LLM（`vendor/embabel-agent/README.md:814-816`；`reference/agent-design/page.adoc:21-54`）。
- 框架无关的 `Tool` 接口：`.../api/tool/Tool.kt:44`；SPI 层适配到 Spring AI `ToolCallback` 或 LangChain4j（`Tool.kt:39`）。程序化/强类型/从注解方法创建工具见 `reference/tools/page.adoc:872-1218`；`Tool.fromInstance` / `safelyFromInstance`（`Tool.kt:500-517`）。
- 工具方法可通过 `AgentProcess.get()` 取得当前进程并把对象绑定到 blackboard（`reference/tools/page.adoc:78-116`）。
- Tool group：`ToolGroup` 接口（`.../agent/core/ToolGroup.kt:170-178`），元数据含 `description`/`role`/`permissions`（`ToolGroup.kt:26-139`），权限枚举 `HOST_ACCESS` / `INTERNET_ACCESS`（`ToolGroup.kt:81-92`）；解析 SPI `ToolGroupResolver`（`.../agent/spi/ToolGroupResolver.kt:23-32`；默认实现 `.../spi/support/RegistryToolGroupResolver.kt:32-49`）。配置方式：YAML（`reference/tools/page.adoc:535-557`）或 Spring `@Bean`（`:558-694`），常以 MCP 为后端（`:533`）。
- MCP client：`McpToolFactory` / `SpringAiMcpToolFactory`，支持过滤与包装成 `UnfoldingTool` facade（`reference/tools/page.adoc:4706-5026`）；README 的消费说明（`vendor/embabel-agent/README.md:854-958`）。
- MCP server：把 agent 暴露为 MCP server（`reference/integrations/page.adoc:5-100`），goal 标注 `@Export(remote = true)` 自动发布为 MCP tool（`:88-100`）。
- A2A：既可作 server 也可作 client（`reference/integrations/page.adoc:831-896`；`vendor/embabel-agent/README.md:966-987`）；源码 `vendor/embabel-agent/embabel-agent-a2a/src/main/kotlin/com/embabel/agent/a2a/`（`client/EmbabelA2AClient.kt`、`server/A2ARequestHandler.kt`、`server/support/AutonomyA2ARequestHandler.kt` 等）。
- 工具装饰器：`DelegatingTool`、`ArtifactSinkingTool`、`ConfirmationGuardedTool`（`reference/tools/page.adoc:1384-1620`）。
- 工具循环回调与拦截器：`reference/interceptors/page.adoc:3-153`。

### 3.2 工具集合能否按请求动态变化

可以，源码中有多种机制：

- **每次 LLM 调用单独指定**：`PromptRunner.withToolObject(s)` / `withTool(s)` / `withToolGroup(s)`（`PromptRunner.kt:130-240`）。文档：“Tools are specified on the `PromptRunner` when making LLM calls. This gives you fine-grained control over which tools are available for each specific prompt.”（`reference/tools/page.adoc:696-699`）。
- **按进程状态决定内部工具**：`ProgressiveTool.innerTools(process: AgentProcess): List<Tool>`，注释明确“May vary based on process state, permissions, phase, etc.”（`vendor/embabel-agent/embabel-agent-api/src/main/kotlin/com/embabel/agent/api/tool/progressive/ProgressiveTool.kt:34-46`）。
- **渐进披露 / 展开**：`UnfoldingTool`（`reference/tools/page.adoc:2934-2964`），可按 facade 调用参数动态创建内部工具（`:4028-4113`），注解式 `@UnfoldingTools`（`.../api/annotation/UnfoldingTools.kt:74-118`；文档 `:3370-3606`），可嵌套（`:3807-4027`）。
- **工具注入/移除策略**：`ToolInjectionStrategy` 返回 `ToolInjectionResult(toolsToAdd, toolsToRemove)`，支持“用 inner tools 替换 facade”（`.../spi/loop/ToolInjectionStrategy.kt:27-88`、`:90-130`）；流式模式下工具集合在每轮推理之间重新评估（`reference/streaming/page.adoc:30-33`）。
- **条件解锁**：`PlaybookTool`（前置工具、产物类型、blackboard、自定义谓词，`reference/tools/page.adoc:2036-2099`）；`StateMachineTool`（按枚举状态决定可用工具，`:2100-2175`）。
- **领域工具链**：工具返回的领域对象上的 `@LlmTool` 方法按谓词成为新工具（`ToolChaining` 接口 `.../api/tool/agentic/ToolChaining.kt`；文档 `reference/tools/page.adoc:2637-2887`）。
- **Supervisor 的 currying 过滤**：输入已在 blackboard 上的 action 参数被“柯里化”掉，工具签名随之简化（`reference/planners/page.adoc:901-929`）。
- **延迟初始化**：MCP tool group 可设为 lazy-init，使 MCP 握手推迟到首个需要它的 agent 请求，从而能使用调用方的 OAuth token（`reference/tools/page.adoc:4666-4703`）。
- **带外上下文**：`ToolCallContext` 是不进入 LLM JSON schema 的不可变键值袋，用于 auth token / tenant id / correlation id（`.../api/tool/ToolCallContext.kt:18-116`；文档 `reference/tools/page.adoc:134-431`）；可在 `ProcessOptions`（进程级）或 `PromptRunner`（交互级）设置，交互级优先（`reference/tools/page.adoc:406-431`；`.../agent/core/ProcessOptions.kt:333`、`:397-404`）；跨 MCP 边界时作为 MCP `_meta` 转发，默认 `passThrough`，可用 `ToolCallContextMcpMetaConverter` 白名单/黑名单（`reference/tools/page.adoc:433-522`）。

---

## 4. RAG（`embabel-agent-rag`）

### 4.1 模块构成

- 4 个子模块：`embabel-agent-rag-core`、`embabel-agent-rag-pipeline`、`embabel-agent-rag-lucene`、`embabel-agent-rag-tika`（`vendor/embabel-agent/embabel-agent-rag/pom.xml:22-27`）。`embabel-agent-rag-neo/` 目录为空壳且未被构建。
- 核心类：`ToolishRag`（把检索操作暴露为 LLM 工具）、`SearchOperations`（底层检索）（`reference/rag/page.adoc:12-13`；源码 `.../rag/tools/ToolishRag.kt`、`.../rag/service/SearchOperations.kt`）。

### 4.2 检索接口与能力

- `SearchOperations` 是 tag 接口，store 按能力实现子接口：`VectorSearch`、`TextSearch`、`ResultExpander`、`RegexSearchOperations`、`CoreSearchOperations`（`reference/rag/page.adoc:195-366`）。
- facade 模式：`ToolishRag` 检查 store 实现了哪些子接口，只为支持的操作生成工具（`reference/rag/page.adoc:32-100`）。
- “Agentic RAG”：完全基于工具，LLM 自主决定何时检索、检索什么、检索多少次，可迭代、跨引用、扩展 chunk、HyDE（`reference/rag/page.adoc:15-31`）。
- 相似度阈值、eager search、生命周期、结果过滤：`reference/rag/page.adoc:455-618`。
- 过滤：`PropertyFilter`、`EntityFilter`，各后端落地方式不同（Spring AI VectorStore 原生 metadata filter；Neo4j 翻译为 Cypher；Lucene 后过滤 + 放大 topK）（`reference/rag/page.adoc:607-1124`）。限制：只支持顶层属性，不支持嵌套路径（`reference/rag/page.adoc:805-816`）。
- 按请求限定范围：文档给出从 `SecurityContextHolder` 取 userId 后 `toolishRag.withMetadataFilter(PropertyFilter.eq("ownerId", userId))` 的 per-request scoping 模式（`reference/rag/page.adoc:1037-1086`）。

### 4.3 内容模型、ingestion、chunking

- 层次化内容模型：`Datum` → `ContentElement`（`ContentRoot`/`NavigableDocument`、`ContainerSection`、`LeafSection`）与 `Retrievable`（`Chunk`、`NamedEntity`/`NamedEntityData`）（`reference/rag/page.adoc:123-194`；源码 `.../rag/model/`）。
- 解析：Apache Tika（`TikaHierarchicalContentReader`），支持 Markdown/HTML/PDF/Word 等（`reference/rag/page.adoc:1128-1193`；源码 `embabel-agent-rag-tika/.../TikaHierarchicalContentReader.kt` 及各 `*ContentParser.kt`）。
- Chunking：`maxChunkSize`（默认 1500）、`overlapSize`（默认 200）、`includeSectionTitleInChunk`（默认 true）（`reference/rag/page.adoc:1195-1211`；`.../rag/ingestion/InMemoryContentChunker.kt`、`ContentChunker.kt`）。
- Chunk 变换：`ChunkTransformer`、`AddTitlesChunkTransformer`、`ChainedChunkTransformer`（`reference/rag/page.adoc:1213-1369`；`.../rag/ingestion/ChunkTransformer.kt`、`.../transform/`）。
- Ingestion 管线与刷新策略：`Ingester`、`ContentFetcher`（HTTP/RSS）、`ContentRefreshPolicy`（Always / Never / TTL / URL-specific）（`.../rag/ingestion/`、`.../ingestion/policy/`）。
- pipeline 模块提供 `RagService` 与增强器：HyDE 查询生成、重排、去重、chunk 合并、过滤、上下文压缩、自适应管线（`vendor/embabel-agent/embabel-agent-rag/embabel-agent-rag-pipeline/src/main/kotlin/com/embabel/agent/rag/`）。

### 4.4 向量库支持

- 仓库内：Lucene（向量 + 文本 + regex + 结果扩展，支持内存或文件索引）（`reference/rag/page.adoc:1453-1502`；`embabel-agent-rag-lucene/.../LuceneSearchOperations.kt`）。
- 外部仓库：Neo4j（`embabel-agent-rag-neo-drivine`、`embabel-agent-rag-neo-ogm`）、PostgreSQL pgvector（`embabel/embabel-rag-pgvector`，混合检索）（`reference/rag/page.adoc:1503-1513`；`modules/page.adoc:142-152`）。
- 适配器：`SpringVectorStoreVectorSearch` 包装任意 Spring AI `VectorStore`（Pinecone、Weaviate、Milvus、Chroma 等）（`reference/rag/page.adoc:1514-1571`；`.../rag/service/spring/SpringVectorStoreVectorSearch.kt`）。
- 自定义 store：实现 `SearchOperations` 的相应子接口（`reference/rag/page.adoc:1573-1663`）。

### 4.5 是否有 GraphRAG

- 源码中**未出现 “GraphRAG” 字样**（对 `*.kt`/`*.adoc`/`*.md` 全文 grep 无命中）。
- 存在图相关的基础设施：`NamedEntity`、`NamedEntityData`、`@Relationship` 注解（默认关系名推导、方向 OUTGOING/INCOMING/BOTH）、`RelationshipNavigator`、`NamedEntityDataRepository`、`NativeFinder`（`.../rag/model/Relationship.kt:18-62`、`NamedEntity.kt`、`NamedEntityData.kt`、`RelationshipNavigator.kt`、`.../rag/service/NamedEntityDataRepository.kt`、`NativeFinder.kt`）。
- 图数据库 store 位于**外部模块**（Neo4j），文档称“Ideal when you need graph relationships between content elements.”（`reference/rag/page.adoc:1503-1506`）；Neo4j 过滤可翻译为原生 Cypher（`reference/rag/page.adoc:913-1036`、`:1093`）。
- 文档把 `dice`（Domain Oriented Context Engineering，含命题抽取与投影到知识图谱）列为外部 Incubating 模块（`modules/page.adoc:154-158`）。

---

## 5. 数据 / SQL

### 5.1 `embabel-agent-jdbc` 的实际内容

- 该模块只有 **1 个主源文件** `JdbcAgentProcessSnapshotStore.kt` 和一个 `schema.sql`（`vendor/embabel-agent/embabel-agent-jdbc/src/main/`）。
- POM 描述：`JDBC-backed AgentProcessSnapshotStore for durable agent process persistence`（`vendor/embabel-agent/embabel-agent-jdbc/pom.xml:12`）；依赖仅 `embabel-agent-api`（`pom.xml:23-26`）+ `spring-jdbc`（`pom.xml:28-31`），测试用 H2（`pom.xml:33-38`）。
- 实现：`JdbcAgentProcessSnapshotStore` 用 `JdbcTemplate` 读写 `agent_process_snapshots` 表，支持 insert-only 与 compare-and-set 更新（`.../jdbc/JdbcAgentProcessSnapshotStore.kt:28-110`）；表结构 `.../jdbc/schema.sql:1-15`（`process_id`/`parent_id`/`agent_name`/`status`/`version`/`content_type`/`payload bytea`/时间戳）。
- 自动配置：`embabel-agent-autoconfigure/embabel-agent-jdbc-autoconfigure/.../JdbcSnapshotStoreAutoConfiguration.java`；starter `embabel-agent-starter-jdbc`（描述 `Starter for JDBC-backed agent process persistence`，`vendor/embabel-agent/embabel-agent-starters/embabel-agent-starter-jdbc/pom.xml:12`）。

### 5.2 SQL 生成 / 查询执行 / 结果集处理

- **未在源码中确认**存在任何面向业务数据的 SQL 生成、查询执行或结果集处理能力。对 `src/main` 下 `*.kt`/`*.java` grep `JdbcTemplate|ResultSet|java.sql|DataSource|SQL`，命中仅限：
  - 快照存储（`embabel-agent-jdbc/.../JdbcAgentProcessSnapshotStore.kt`、`.../JdbcSnapshotStoreAutoConfiguration.java`）；
  - RAG 检索实现里的 SQL 字样（`.../rag/service/SearchOperations.kt`、`.../rag/tools/CoreSearchTools.kt`、`.../rag/tools/ToolishRag.kt`，为 SQL/文本检索相关注释或实现）；
  - 工具示例里的 SQL 工具（`reference/tools/page.adoc:2980-2981`、`:3013-3014`、`:3389`、`:3422`，均为文档示例代码，不是框架能力）。
- 文档中与数据库相关的内容限于：持久化 DDL（`reference/persistence/page.adoc:72-100`）、pgvector RAG（`reference/rag/page.adoc:1508-1512`）、以及“领域对象可用 JPA/JDBC 等任意持久化技术，提倡 Spring Data 模式”（`reference/agent-design/page.adoc:56-58`）。
- 结论性事实（不含建议）：框架内的 JDBC 能力仅用于 agent 进程快照持久化；面向用户数据的 SQL 能力在 vendor 源码中不存在。

---

## 6. 安全与治理

### 6.1 认证 / 授权

- `@SecureAgentTool`：为暴露为远程 MCP 工具的 `@Action` / `@Agent` 声明安全契约，接受任意 Spring Security SpEL 表达式，在工具调用点、GOAP planner 执行 action body **之前**针对当前 `Authentication` 求值（`vendor/embabel-agent/embabel-agent-mcp/embabel-agent-mcp-security/src/main/kotlin/com/embabel/agent/mcpserver/security/SecureAgentTool.kt:18-66`；文档 `reference/annotations/page.adoc:1038-1049`）。
- 切面：`SecureAgentToolAspect`（方法级优先于类级；无 `Authentication` 直接 `AccessDeniedException`）（`.../mcpserver/security/SecureAgentToolAspect.kt:32-138`）。调用顺序：MCP 请求 → Spring Security FilterChain → GOAP planner → `DefaultActionMethodManager` → 切面 → action body（`SecureAgentToolAspect.kt:46-55`）。
- 支持的表达式示例：`hasAuthority('finance:admin')`、`hasAnyAuthority(...)`、`hasRole('ADMIN')`、`@myPolicy.canAccess(authentication, #request)`、`hasAuthority('finance:read') and #request.amount < 10000`（`SecureAgentTool.kt:25-33`；文档 `reference/annotations/page.adoc:1150-1172`）。
- 两层安全模型：Layer 1 HTTP filter chain（JWT Bearer，`/sse/**`、`/mcp/**`、`/message/**`，401），Layer 2 方法级 `@SecureAgentTool`（403）（`reference/integrations/page.adoc:560-700`）。
- 文档明确：`@SecureAgentTool is a method-level security control, not an HTTP-level one. For production use, combine it with a SecurityFilterChain that validates JWT Bearer tokens`（`reference/annotations/page.adoc:1191-1195`）。
- starter：`embabel-agent-starter-mcpserver-security` 自动配置切面与 `MethodSecurityExpressionHandler`（`reference/annotations/page.adoc:1174-1189`）。
- 其他授权点：goal 选择审批 `GoalChoiceApprover`（`reference/invoking/page.adoc:1125-1163`；接口 `.../api/common/autonomy/GoalChoiceApprover.kt`），置信度阈值属性 `embabel.agent.platform.autonomy.{agent,goal}-confidence-cut-off`（`reference/invoking/page.adoc:1165-1206`）。

### 6.2 多租户与按用户透传权限

- 框架提供的机制是 `ToolCallContext` 带外上下文（auth token、tenant id、correlation id），在进程级（`ProcessOptions`）或交互级（`PromptRunner`）注入，贯穿整个工具管线（含装饰器链与 MCP 工具），且不暴露给 LLM（`reference/agent-process/page.adoc:126-158`；`reference/tools/page.adoc:134-141`、`:307-431`）。
- 文档示例展示了按 tenant 限定检索范围的工具写法（`reference/tools/page.adoc:318-341`）。
- RAG 层按用户限定范围：见 4.2（`reference/rag/page.adoc:1037-1086`）。
- **行级 / 列级权限**：未在源码中确认。对全部文档与源码 grep `row-level`/`column-level`/`row level`/`column level` 无命中；`tenant` 的命中全部是 `ToolCallContext`、RAG 过滤、OCI GenAI 的 `tenant-id` 配置（`reference/configuration/page.adoc:707`）等场景。框架内没有数据权限（行/列级）模型。

### 6.3 Guardrails（输入/输出校验）

- 接口：`UserInputGuardRail`（用户输入）与 `AssistantMessageGuardRail`（LLM 响应）（`reference/guardrails/page.adoc:30-37`；源码 `.../api/validation/guardrails/UserInputGuardRail.kt`、`AssistantMessageGuardRail.kt`、`GuardRail.kt`）。
- 框架只提供构建自定义 guardrail 的框架，不内置厂商 guardrail：`Embabel provides a framework for building custom guardrails, enabling developers to integrate validation logic of their choice.`（`reference/guardrails/page.adoc:7-12`）。
- `CRITICAL` 级校验错误会对 user input guardrail 抛 `GuardRailViolationException` 阻止 LLM 调用（`reference/guardrails/page.adoc:36-37`）。
- 全局 guardrails：属性 `embabel.agent.guardrails.user-input` / `.assistant-message` / `.fail-on-error`（`reference/guardrails/page.adoc:464-638`）；属性注册的 guardrail 是 POJO 而非 Spring bean（`reference/guardrails/page.adoc:492-502`）。
- guardrail 可访问 `Blackboard` 以结合工作流中的其他实体（`reference/guardrails/page.adoc:27`）。
- 与其他机制的关系：Bean Validation（`reference/guardrails/page.adoc:757-768`）；`@SecureAgentTool` 是正交的第三种机制，管“谁能调用”而非“内容是否合规”（`reference/guardrails/page.adoc:770-775`）。
- 预算 guardrail 模式（事件计数 + `UserInputGuardRail` 阻断下一次调用）：`reference/cost-tracking/page.adoc:83-109`。
- 源码：`.../spi/support/guardrails/GlobalGuardRailsRegistry.kt`、`llmOperationGuardRails.kt`。

### 6.4 人工审批 / human-in-the-loop

- `waitFor(awaitable)`：抛出 `AwaitableResponseException` 让当前 `AgentProcess` 等待用户响应（`vendor/embabel-agent/embabel-agent-api/src/main/kotlin/com/embabel/agent/core/hitl/wait.kt:21-31`）；`confirm(what, description)`（`:33-36`）；`fromForm(title, dataClass)` 生成表单（`:38-62`）；`AwaitableResponseException` 实现 `ToolControlFlowSignal`，“Not an error, but gets special treatment in the platform.”（`:64-75`）。
- Java 语法糖 `WaitFor.formSubmission / confirmation / awaitable`（`.../core/hitl/WaitFor.java:20-47`）。
- 行为：进程进入 `WAITING`，表单按 record 结构生成，用户提交后对象加入 blackboard 并恢复执行（`reference/states/page.adoc:689-732`）。
- 工具级确认：`ConfirmationGuardedTool`（默认 `ASK_VIA_LLM`：让 LLM 在循环中向用户确认并调用 `confirm_<toolName>`；`PAUSE_PROCESS`：抛 `AwaitableResponseException` 使进程进入 `WAITING`）（`.../api/tool/hitl/ConfirmationGuardedTool.kt:44-46`、`:79-82`、`:213-214`；文档 `reference/tools/page.adoc:1523-1600`）。
- HITL 包 README：`Awaitable objects that allow user gestures during a process.`（`.../core/hitl/README.md:1-3`）；类型有 `ConfirmationRequest`、`FormBindingRequest`、`TypeRequest`、`AwaitableTypedTool`、`AwaitingTools`（`.../core/hitl/`）。
- Shell 中 `TerminalServices` 实现了 `GoalChoiceApprover` 用于人工审批（`vendor/embabel-agent/embabel-agent-shell/README.md:41`）。

---

## 7. 状态与持久化

### 7.1 Blackboard

- `Blackboard` 接口（`.../agent/core/Blackboard.kt:115-277`）：`addObject`、`hide`、`spawn`（子 blackboard）、`setCondition` / `getCondition`、`lastResult` 等。
- 文档描述：中央仓库、按类型索引、有序存储、对象不可变（可加新版本）、条件跟踪（`reference/flow/page.adoc:76-157`）；数据流为“输入入 blackboard → action 读输入写结果 → 状态演进 → 规划输入 → 完成时取结果”（`reference/flow/page.adoc:145-150`）。
- `@Action(clearBlackboard = true)`：完成后清空 blackboard（只保留输出），用于重置上下文与实现循环（`reference/annotations/page.adoc:46-113`）；注意不要用在 `@AchievesGoal` 的 action 上（`:166-168`）。
- Blackboard 工具：`BlackboardTools`（`reference/tools/page.adoc:4406-4496`）。

### 7.2 AgentProcess、仓库与快照

- `AgentProcess` 接口（`.../agent/core/AgentProcess.kt:62-116`）：`blackboard`、`history`（`List<ActionInvocation>`）、状态等；`tick()`/`run()`（`:252`、`:261`）。
- `AgentProcessRepository`（`.../agent/core/AgentProcessRepository.kt:21-44`）：`findById`、`findByParentId`、`save`、`update`、`delete`；`AbstractAgentProcessRepository` 处理 `ephemeral` 进程（不持久化、不能派生子进程）（`:59-`；`reference/agent-process/page.adoc:128`）。
- `ContextRepository`（`.../agent/spi/ContextRepository.kt:23-43`）：`create`、`createWithId`、`save`、`findById`、`delete`；默认内存实现 `InMemoryContextRepository`。
- 快照 SPI（`.../agent/spi/persistence/AgentProcessSnapshots.kt`）：
  - `AgentProcessCheckpointPolicy`（`:31`）：决定何时 checkpoint。
  - `AgentProcessSnapshotStore`（`:50-74`）：`save(snapshot, expectedVersion)`（null = 仅创建；非 null = compare-and-set）、`findLatestByProcessId`、`findByParentId`、`delete`。
  - `SerializedAgentProcessSnapshot`（`:94-`）：`processId`、`parentId`、`agentName`、`status`、`version`、`contentType`、`payload`、`createdAt/updatedAt`、`metadata`。
- 快照工厂/恢复/内存实现：`.../spi/support/persistence/AgentProcessSnapshot.kt`、`AgentProcessSnapshotFactory.kt`、`AgentProcessSnapshotRestorer.kt`、`InMemoryAgentProcessSnapshotStore.kt`、`InMemoryBlackboardSnapshotter.kt`。
- 两种 checkpoint 边界：`WAITING`（`waitFor` 之后）与终态；策略 `WaitForCheckpointPolicy`（只 WAITING）与 `LifecycleCheckpointPolicy`（WAITING + 终态）（`reference/persistence/page.adoc:13-27`）。
- 存储后端：JDBC（`embabel-agent-starter-jdbc`，属性 `embabel.agent.platform.persistence.provider=jdbc`，`reference/persistence/page.adoc:40-100`）；缓存（`embabel-agent-cache-core`，`reference/persistence/page.adoc:102-129`）；未提供 store 时使用 `InMemoryAgentProcessRepository`（`:131-137`）。
- 运行时架构：`PersistentAgentProcessRepository` = 内存仓库 + 快照 store，“production-ready for HITL workloads”（`reference/persistence/page.adoc:203-214`）。
- 恢复流程：`POST /start → WAITING → 快照 v1 → 进程丢失（重启/扩容）→ POST /continue → 载入快照 → 恢复 awaitable 身份 → 继续 → 终态快照 v2`（`reference/persistence/page.adoc:231-251`）。
- Blackboard 值序列化：`BlackboardEntrySerializer` beans（按 Spring `@Order`，先于 JSON fallback）（`reference/persistence/page.adoc:147-202`）。
- 当前限制（原文摘录见第 12 节）：`reference/persistence/page.adoc:216-229`。

### 7.3 长流程 / 会话 / 记忆

- Chatbot 基于**长生命周期 `AgentProcess`**，在用户消息之间暂停；blackboard 跨整个会话保持状态；可被用户消息、系统事件或 blackboard 上新增对象触发（`reference/chatbots/page.adoc:13-25`）。
- 接口：`Chatbot`（`createSession(user, outputChannel, contextId, conversationId)`、`findSession`）（`:50-88`）、`ChatSession`（`onUserMessage`、`conversation`、`processId`、`isFinished`）（`:154-189`）、`Conversation`（消息历史 + 资产）（`:191-229`）。
- `contextId` 可预填充会话 blackboard，并随平台 context 存储持久化，实现跨会话状态（`reference/chatbots/page.adoc:89-153`）。
- 会话存储：默认 `IN_MEMORY`；`STORED` 需要外部依赖 `embabel-chat-store`（Neo4j，`StoredConversationFactory`）（`reference/chatbots/page.adoc:650-756`）；可按 `conversationId` 恢复（`:756-804`）。`embabel-chat-store` **不在 vendor 模块清单中**（`vendor/embabel-agent/pom.xml:24-47`）。
- 资产跟踪（conversation-level / message-level / durable asset content，可作为工具）：`reference/chatbots/page.adoc:230-490`。
- 会话内实现类：`.../chat/support/InMemoryConversation.kt`、`InMemoryConversationFactory.kt`、`EventPublishingConversation.kt`、`TokenBudgetConversationFormatter.kt`、`FileSystemAssetStore.kt`；`.../chat/agent/AgentProcessChatbot.kt`、`DefaultChatAgentBuilder.kt`。
- 记忆（长期记忆 / 用户画像等）：未在源码中确认有专门模块；`modules/page.adoc:154-158` 提到外部 `dice` 模块含 “memory and experimental representations”。

---

## 8. 流式输出、可观测性、成本与 token 统计

### 8.1 流式输出

- `PromptRunner.supportsStreaming()` / `streaming()`（`PromptRunner.kt:453-463`）；`StreamingPromptRunnerBuilder`（`.../api/streaming/StreamingPromptRunnerBuilder.java`）；`StreamingPromptRunner`（`.../api/common/streaming/StreamingPromptRunner.kt`）。
- 概念：`StreamingEvent`（Thinking 或对象）、`LlmMessageStreamer`（厂商中立 SPI）、`StreamingToolLoop`、`DefaultStreamingToolLoop`；回调 `doOnNext`/`doOnComplete` 等（`reference/streaming/page.adoc:9-16`）。
- 流式 + 工具：Embabel 负责组装 assistant 响应、执行工具、把结果加入历史并开始下一轮流式推理；工具集在轮次之间评估（`reference/streaming/page.adoc:18-39`）。
- 示例：`createObjectStreamWithThinking(MonthItem.class)`（`reference/streaming/page.adoc:40-82`）；标量需用 `StringResult` 包装（`:83-109`）；原始文本流（`:110-`）。
- Web 层 SSE：`SSEController` 提供 `GET /events/process/{processId}`（`text/event-stream`），按 processId 维护 `SseEmitter` 列表并转发 `AgentProcessEvent`（`vendor/embabel-agent/embabel-agent-common/embabel-agent-webmvc/src/main/kotlin/com/embabel/agent/web/sse/SseController.kt:57-160`）。
- 输出通道抽象：`.../api/channel/OutputChannel.kt`。
- 思考流式限制见第 12 节（`reference/thinking/page.adoc:344-346`、`:355-361`）。

### 8.2 可观测性

- `embabel-agent-observability` 模块（Java 源码，`vendor/embabel-agent/embabel-agent-observability/src/main/java/com/embabel/agent/observability/`）：`EmbabelSpanEventListener`、`EmbabelMetricsEventListener`、`Embabel*ObservationConvention`、`MicrometerAgentInstrumentation`、`ChatModelObservationFilter`、`TrackedAspect` + `@Tracked`/`TrackType`、`MdcPropagationEventListener`/`MdcThreadLocalAccessor`、`ObservabilityProperties`、`SpanAttributes`。
- README 声明：“Unified observability for Embabel AI Agents — Automatic tracing, metrics, and LLM call integration with zero code changes.”（`vendor/embabel-agent/embabel-agent-observability/README.md:8`）。
- 已实现特性表（agent 生命周期、sub-agent 层级、action span、LLM span、embedding span、tool loop span、输入/输出捕获、tool call span、goal & replan、token 与成本、规划事件、RAG span、ranking、动态 agent 创建、状态迁移、生命周期状态、多 exporter、自动 metrics、业务 metrics、OTel GenAI 语义约定、`@Tracked`、MDC 关联）：`embabel-agent-observability/README.md:198-228`。
- “Coming Soon”：预置 Grafana 面板、scoped RAG span、guardrail span（`embabel-agent-observability/README.md:230-236`）。
- 支持后端：Langfuse / LangSmith（`com.quantpulsar:opentelemetry-exporter-embabel`）、Zipkin、OTLP、Prometheus（`embabel-agent-observability/README.md:240-250`）。
- 配置：`embabel.agent.platform.observability.*`（`README.md:53-74`）；starter `embabel-agent-starter-observability`（含 actuator、micrometer-tracing-bridge-otel、opentelemetry-sdk/semconv，`vendor/embabel-agent/embabel-agent-starters/embabel-agent-starter-observability/pom.xml:26-74`）。
- 破坏性变更提示（配置前缀改名、旧前缀被静默忽略、`trace-http-details` 默认 false）：`embabel-agent-observability/README.md:256-260`。
- 文档章节：`reference/integrations/page.adoc:898-1355`；README 快速上手 `vendor/embabel-agent/README.md:1314-1450`。

### 8.3 成本与 token 统计（pricing model）

- 每次 LLM / embedding 调用都会发事件：`LlmInvocationEvent`、`EmbeddingInvocationEvent`（`reference/cost-tracking/page.adoc:4-14`）。
- 事件字段：`invocation.llmMetadata`/`embeddingMetadata`（模型与 provider）、`invocation.usage`（token 计数）、`invocation.cost()`、`costKnown`（无 pricing model 时为 false，成本按 $0 计）、`costEstimated`（仅 LLM）、`interactionId`、`reply`、`iteration`、`agentProcess`（`reference/cost-tracking/page.adoc:16-25`）。
- thinking 与 cache token 的计费口径（thinking 计入 output；Gemini 特殊处理；cache 读写价格）（`reference/cost-tracking/page.adoc:27-32`）。
- 订阅方式：实现 `AgenticEventListener`（`reference/cost-tracking/page.adoc:34-82`）。
- `PricingModel` 接口（`vendor/embabel-agent/embabel-agent-common/embabel-agent-ai/src/main/kotlin/com/embabel/common/ai/model/PricingModel.kt:30-113`）：`usdPerInputToken`/`usdPerOutputToken`、`costOf(input, output)`、cache 读写与长 TTL 写价格、`costOf(NativeUsage)`、`costOf(Usage)`；`ALL_YOU_CAN_EAT`（`:101`）、`usdPerToken`、`usdPer1MTokens`（`:103-110`）；`PerTokenPricingModel`（`:114-`）。
- 各 provider 的模型目录 yml 带价格与 cache 价格（如 `vendor/embabel-agent/embabel-agent-openai/src/main/resources/models/openai-models.yml:1-20`）。
- 预算与早停：`Budget`（默认 $2，`.../agent/core/ProcessOptions.kt:144-154`）、`EarlyTerminationPolicy`（`maxActions`、`hardBudgetLimit`、`MaxTokens`/`MaxCost`/`ProcessBudget` 等，`.../agent/core/EarlyTerminationPolicy.kt:51-233`）；未定价模型的行为、快照不保存早停策略与历史成本等见 `reference/agent-process/page.adoc:106-125`。
- 成本相关工具 `process_cost` / `process_budget`（`reference/agent-process/page.adoc:112`）。

---

## 9. 模型层

### 9.1 多 provider

- “Embabel supports any LLM supported by Spring AI. In practice, this is just about any LLM.”（`reference/llms/page.adoc:4-5`）。
- provider 集成模块与 starter：`embabel-agent-openai`、`embabel-agent-anthropic`、`embabel-agent-onnx`，以及 `embabel-agent-autoconfigure/models/` 下的 anthropic、bedrock、byok、cloudflare、dashscope、deepseek、dockermodels、gemini、google-genai、lmstudio、minimax、mistral-ai、oci-genai、ollama、openai、openai-custom、typesafe、zai 自动配置；对应 starter 见 `vendor/embabel-agent/embabel-agent-starters/`（29 个）。
- 模型目录 yml：`anthropic-models.yml`、`bedrock-models.yml`、`cloudflare-models.yml`、`dashscope-models.yml`、`gemini-models.yml`、`google-genai-models.yml`、`mistral-ai-models.yml`、`oci-genai-models.yml`、`typesafe-models.yml`、`zai-models.yml`、`openai-models.yml`（各 `src/main/resources/models/`）。
- MiniMax 以 OpenAI 兼容协议接入：`MiniMaxModelsConfig`（baseUrl 默认 `https://api.minimax.io/v1`，属性前缀 `embabel.agent.platform.models.minimax`）（`vendor/embabel-agent/embabel-agent-autoconfigure/models/embabel-agent-minimax-autoconfigure/src/main/kotlin/com/embabel/agent/config/models/minimax/MiniMaxModelsConfig.kt:50-55`、`:84`；文档 `reference/minimax/page.adoc`）。
- 自定义 LLM：实现 `LlmService` / `LlmMessageSender`（`reference/llms/page.adoc:73-544`）；自定义 embedding：`EmbeddingService`（`:927-1139`）。

### 9.2 模型注册表与选择

- 启动时 `ConfigurableModelProvider` 收集所有 `LlmService` bean（`reference/llms/page.adoc:545-548`；源码 `.../common/ai/model/ConfigurableModelProvider.kt`、`ModelProvider.kt`）。
- 选择准则 `ModelSelectionCriteria`（sealed interface，`.../common/ai/model/ModelSelectionCriteria.kt:57-88`）：`ByRole`（`:93`）、`ByName`（`:97`）、`RandomByName`（`:101`）、`FallbackByName`（`:105`）、`Auto`（`:113`）、`Default`（`:117`）、`PreResolved`（`:129`）；找不到抛 `NoSuitableModelException`（`:24-38`）。
- `Ai` 侧入口：`withLlm(name)`、`withLlmByRole(role)`、`withAutoLlm()`、`withDefaultLlm()`、`withFirstAvailableLlmOf(...)`、`withLlmService(...)`（`.../api/common/Ai.kt:53-100`）。

### 9.3 角色（best / cheapest）

- 扁平映射：`embabel.models.default-llm`、`embabel.models.llms.best`、`embabel.models.llms.cheapest`（`reference/llms/page.adoc:583-596`），引用方式 `#best` / `ai.withLlmByRole("best")`（`:597-629`）。
- 跨 provider 的角色：`embabel.models.roles.<role>.<provider>.model`（+ 可配 temperature 等）（`reference/llms/page.adoc:630-663`）。
- 角色无法满足时**不回退**到 `default-llm`，而是抛 `NoSuitableModelException`（原文：`It does not quietly resolve to something else: falling back to the default-llm would let a role like cheapest become the most capable, and most expensive, model in the deployment without anyone noticing.`）（`reference/llms/page.adoc:665-669`）；启动期行为矩阵见 `:676-702`。
- `default-llm` 可以是角色名，按调用解析（BYOK 场景）（`reference/llms/page.adoc:704-738`）。
- 代码侧 `RoleResolver` bean（按 `Ordered`，返回 `RoleResolution.Credential/Options/Service`）（`reference/llms/page.adoc:739-767`；`.../common/ai/model/RoleResolver.kt`）。
- 读取“部署声明的角色含义”：`ModelProvider.configuredOptionsForRole`（`reference/llms/page.adoc:820-836`）。

### 9.4 BYOK（bring your own key）

- `embabel-agent-byok`：provider 中立的 API key 校验 SPI（POM 描述 `Bring Your Own Key — provider-neutral API key validation SPI`，`vendor/embabel-agent/embabel-agent-common/embabel-agent-byok/pom.xml:12`；源码 `ByokFactory.kt`、`ProviderDetection.kt`、`InvalidApiKeyException.kt`、`embeddingValidation.kt`）。
- starter：`embabel-agent-starter-byok`（“model factories and the setup-required placeholder, with no provider autoconfiguration — starts with no keys configured”，`modules/page.adoc:185-189`；`vendor/embabel-agent/embabel-agent-starters/embabel-agent-starter-byok/pom.xml:12-`）。
- 请求级上下文：`ProviderCredential(provider, apiKey)`（`toString` 隐藏 key）、`ModelSelectionContext(userId, credential)`、`ModelSelectionContextHolder`（ThreadLocal，平台会跨自己启动的线程传播，不覆盖应用自建线程）（`vendor/embabel-agent/embabel-agent-api/src/main/kotlin/com/embabel/common/ai/model/ModelSelectionContext.kt:19-77`；文档 `reference/llms/page.adoc:768-782`）。
- starter 已支持 Anthropic、OpenAI、DeepSeek、Mistral、Gemini、Atlas Cloud（`reference/llms/page.adoc:764-766`）；自定义网关用 `CredentialEndpointResolver`（`OpenAiCompatible` / `Anthropic`，BYOK 默认 `PricingModel.ALL_YOU_CAN_EAT`）（`reference/llms/page.adoc:783-819`）。
- embedding 角色在 BYOK 下的解析：`reference/llms/page.adoc:1140-1200`；启动后才出现的本地模型：`reference/llms/page.adoc:1201-1272`。
- 用户自带 key 的角色解析“never falls back to the flat `embabel.models.llms` map - a user's key must not silently select a model the deployment pays for.”（`reference/llms/page.adoc:696-698`）。

### 9.5 回退

- 名称级回退：`FallbackByNameModelSelectionCriteria` / `ModelSelectionCriteria.firstOf(...)` / `Ai.withFirstAvailableLlmOf(...)`（`.../ModelSelectionCriteria.kt:71-73`、`:105-107`；`.../Ai.kt:91-93`）。
- 角色级**没有**静默回退（见 9.3）。
- 工具名找不到时的纠正策略 `ToolNotFoundPolicy`（默认 `AutoCorrectionPolicy`）、空响应重试 `EmptyResponsePolicy`（`reference/llms/page.adoc:30-40`；`.../spi/loop/ToolNotFoundPolicy.kt`、`EmptyResponsePolicy.kt`）。
- LLM 调用重试：`ActionRetryPolicy`（`annotations.kt:62-71`）、`RetryProperties`（`.../spi/common/RetryProperties.kt`）。
- provider 故障自动切换：未在源码中确认存在自动跨 provider failover 机制。

### 9.6 其他

- Anthropic prompt caching 策略与指标：`reference/llms/page.adoc:1273-1565`。
- 原生结构化输出（native structured output）及其限制：`reference/llms/page.adoc:1566-1821`（限制见 `:1696-1705`）。
- thinking / reasoning effort 的 provider 差异：`reference/thinking/page.adoc`（`LlmOptions.kt:141-167`）。

---

## 10. 各附加模块是什么

| 模块 | 是什么 | 出处 |
|---|---|---|
| `embabel-agent-skills` | Agent Skills 规范（agentskills.io）的实现：含 `SKILL.md`（YAML frontmatter + markdown 指令）的目录，可带 `scripts/`、`references/`、`assets/`；懒加载（系统提示只放最小元数据，激活后才加载完整指令）；实现 `LlmReference`，可从 GitHub URL 或本地目录加载；可按 embedding 选择技能。**限制：脚本不会被执行（仅告警）；`allowed-tools` 字段被解析但不强制执行。** 状态 Experimental。 | `reference/agent_skills/page.adoc:1-360`（限制 `:351-358`）；`vendor/embabel-agent/embabel-agent-skills/README.md:1-70`；`modules/page.adoc:103-107` |
| `embabel-agent-systemone` | “System One” 决策模型的 JSON 协议客户端：一次请求对同一份 state 问若干类型化问题（命题 `noul`、选择 `choice`、评分 `score`），端点 `POST /v1/systemone`、`GET /v1/models`。编解码 `SystemOneCodec` 在 `embabel-agent-ai`，HTTP 工厂 `SystemOneModelFactory` 在本模块。全部类型带 `@ApiStatus.Experimental`。 | `reference/systemone/page.adoc:1-379`（实验状态 `:376-379`）；`vendor/embabel-agent/embabel-agent-systemone/src/main/`；`.../embabel-agent-ai/.../decision/systemone/SystemOneCodec.kt` |
| `embabel-agent-typesafe` | TypeSafe 公司的决策模型 **Jev** 的集成（说 System One 协议），用于闭集分类、命题评估、评分，不涉及 chat model；`DecisionService` 扩展 `ClassificationService`，不是 `LlmService`。starter `embabel-agent-starter-typesafe`（`TYPESAFE_API_KEY` 或 `embabel.agent.platform.models.typesafe.api-key`）。**实验性；决策调用不计入 LLM/embedding 调用，因此不出现在成本报告、预算也不统计。** | `reference/typesafe/page.adoc:1-173`（实验状态 `:158-173`）；`vendor/embabel-agent/embabel-agent-typesafe/src/main/` |
| `embabel-agent-cache` | 可插拔的第三方缓存/键值后端集成点：`AgentCacheProvider` 按名字提供 `AgentCacheRegion`（`get/put/replace/remove/clear` + 可选二级索引），区域有 `agent-process-snapshots`、`agent-contexts`、`agent-processes-runtime`；能力声明（如 `ATOMIC_COMPARE_AND_SET`）；`CacheBackedAgentProcessSnapshotStore` 基于任意 region 实现快照存储；`SpringCacheAgentCacheProvider` 适配任意 Spring `CacheManager`（**无原子 CAS，仅单节点正确；索引为模拟；过期需在后端配置**）。 | `reference/cache/page.adoc:1-129`（Spring 适配器限制 `:57-77`；快照存储 `:78-89`）；`vendor/embabel-agent/embabel-agent-cache/README.md:1-50`；`vendor/embabel-agent/embabel-agent-cache/embabel-agent-cache-core/src/main/` |
| `embabel-agent-cloudflare` | Cloudflare Workers AI 上的 System One 决策模型绑定：自托管 CLEF 模型（`clef` 27B、`clef-flash` 9B、`clef-omni` MoE）与第三方 `typesafe/jev`；需要 `CLOUDFLARE_API_TOKEN` + `CLOUDFLARE_ACCOUNT_ID`；仅发送文本输入；CLEF schema 会截断长文本（`clef` 上下文 65,536 tokens）。**实验性；决策调用不计入成本报告与预算。** | `reference/cloudflare/page.adoc:1-179`（实验状态 `:170-179`）；`vendor/embabel-agent/embabel-agent-cloudflare/src/main/` |
| `embabel-agent-observability` | OpenTelemetry/Micrometer 统一可观测性：自动 tracing、metrics、LLM 调用集成（零代码改动），支持 Langfuse/LangSmith/Zipkin/OTLP/Prometheus；含 `@Tracked` 自定义 span 与 MDC 日志关联。 | `vendor/embabel-agent/embabel-agent-observability/README.md:1-260`；`vendor/embabel-agent/embabel-agent-observability/src/main/java/com/embabel/agent/observability/` |

补充（问题未点名但同属模块清单）：

- `embabel-agent-code`：“Embabel Coding Domain Library”（`vendor/embabel-agent/embabel-agent-code/pom.xml:12`），含 `SoftwareProject`、`SymbolSearch`、`BashTools`、`CiTools`、`GitOperations`、JVM API 抽取、Maven 构建集成（`vendor/embabel-agent/embabel-agent-code/src/main/kotlin/`）；状态 Stable（`modules/page.adoc:55-59`）。README 称其“offers support for project modification that is useful for project bootstrapping”（`vendor/embabel-agent/README.md:588-590`）。
- `embabel-agent-onnx`：本地 ONNX Runtime 推理/embedding（默认 `all-MiniLM-L6-v2`），Incubating（`modules/page.adoc:85-89`）。
- `embabel-agent-openai` / `embabel-agent-anthropic`：provider 专用工具（结构化输出、response format 等），Stable（`modules/page.adoc:79-83`）。
- `embabel-agent-domain`：共享领域类型，Incubating（`modules/page.adoc:36-40`）。
- `embabel-agent-common`：`embabel-agent-ai`（`LlmOptions`、`PricingModel`、模型选择、decision/classification 服务、JSON schema 转换等）、`embabel-agent-byok`、`embabel-agent-webmvc`（REST + SSE 控制器）。
- `embabel-agent-dependencies`：BOM（`vendor/embabel-agent/pom.xml:59-66`）。

---

## 11. 部署形态

### 11.1 Spring Boot

- `@Agent` / `@EmbabelComponent` 是 Spring stereotype，触发组件扫描并注册为 bean（`reference/annotations/page.adoc:9-12`、`:24-27`）。
- starter 体系：`embabel-agent-starter`（“Parent to all starters”，依赖 `embabel-agent-platform-autoconfigure`，`vendor/embabel-agent/embabel-agent-starters/embabel-agent-starter/pom.xml:11-27`）；`embabel-agent-starter-shell`（+ shell autoconfigure）、`-mcpserver`、`-mcpserver-security`、`-a2a`（+ `spring-boot-starter-web`）、`-webmvc`、`-jdbc`（+ `spring-boot-starter-jdbc`）、`-observability`（+ actuator/OTel）、`-byok`、`-platform` 等（各 `pom.xml`）。
- 自动配置模块在 `vendor/embabel-agent/embabel-agent-autoconfigure/`（含 `META-INF/spring/...AutoConfiguration.imports`）。
- Web MVC 端点（`embabel-agent-webmvc`）：`/api/v1/process/{processId}` 状态查询与 kill（`.../web/rest/AgentProcessController.kt:54-119`）、`/api/v1/platform-info`（agents/goals/actions/conditions/models/tool-groups）（`.../web/rest/PlatformInfoController.kt:34-156`）、SSE `/events/process/{processId}`（`.../web/sse/SseController.kt:57-117`）；全局异常处理 `GlobalExceptionHandler.kt`。
- 异步模式与线程模型、Java 25 影响：`reference/asynch-mode/page.adoc:1-157`；并行工具执行使用 `Asyncer` bean 作为线程与上下文传播的唯一扩展点（`.../api/tool/config/ToolLoopConfiguration.kt:38-48`）。

### 11.2 Shell

- `embabel-agent-shell`：基于 Spring Shell 的交互式终端（`vendor/embabel-agent/embabel-agent-shell/README.md:1-5`），命令包括 `agents/actions/goals/conditions/tools/toolStats/models/platform/execute(x)/chat/chooseGoal/blackboard(bb)/runs/clear/profiles/showOptions/setOptions/exit`（`README.md:13-33`）；`TerminalServices` 处理 chat session、表单、确认对话框、输出通道、日志重定向与 `GoalChoiceApprover`（`README.md:34-41`）。文档：`shell/commands.adoc`、`shell/how-to.adoc`、`shell/shell-guide.adoc`。状态 Stable（`modules/page.adoc:97-101`）。

### 11.3 MCP server

- 可将 agent 平台作为 MCP server 暴露（`vendor/embabel-agent/README.md:818-852`；`reference/integrations/page.adoc:5-100`）。
- server 类型 `SYNC`（默认）/ `ASYNC`（`spring.ai.mcp.server.type`）（`reference/integrations/page.adoc:28-61`）。
- 传输：默认 **Streamable HTTP**（`http://localhost:8080/mcp`，`protocol: STREAMABLE`，也支持 `STATELESS`）；SSE 已弃用（`reference/integrations/page.adoc:62-87`）。
- 自动发布：goal 标 `@Export(remote = true)` 自动成为 MCP tool；按 starting input types 自动生成 prompt（`reference/integrations/page.adoc:88-100`）；也可暴露 `ToolObject` / `LlmReference`（`:159-214`）、命名策略（`:215-338`）、过滤（`:339-417`）、Spring 组件上的 Spring AI 风格工具（`:418-478`）、内置工具（`:496-515`）、Actuator health（`:516-559`）。
- 安全两层见 6.1。

### 11.4 A2A server / client

- server 与 client 双向（`reference/integrations/page.adoc:831-839`）；server 在内存中保存 task 与事件，终态 task 超过保留期（默认 1h）后驱逐，运行中的 task 不驱逐。
- 配置：`embabel.agent.platform.a2a.server.preferred-transport`（默认 JSONRPC）、`task-retention`、`client.timeout-seconds`（300）、`client.connect-timeout-seconds`（10）（`reference/integrations/page.adoc:840-858`）。
- 客户端使用名为 `a2aRestClient` 的 `RestClient` bean，调用被观测并传播 W3C `traceparent`（`reference/integrations/page.adoc:860-869`）。
- `contextId` 会话标识在多 agent 链中自动传播，存在 JVM 本地 per-thread store，不放入 HTTP header 或 baggage（`reference/integrations/page.adoc:871-896`）。
- README：启用 `a2a` Spring profile 启动 A2A server，端点 `host.docker.internal:8080/a2a`（`vendor/embabel-agent/README.md:966-987`）。

### 11.5 测试支持

- `embabel-agent-test-support`：`embabel-agent-test`（`EmbabelMockitoIntegrationTest`，`@SpringBootTest`，自动处理 Spring Boot 启动与 LLM mock，`vendor/embabel-agent/embabel-agent-test-support/embabel-agent-test/src/main/java/com/embabel/agent/test/integration/EmbabelMockitoIntegrationTest.java:50-59`）、`embabel-agent-test-common`（`FakeEmbeddingModel`）、`embabel-agent-test-internal`（`AgentTestApplication`、DSL 测试工具、`StubChatServer` 等）。
- 单元测试替身位于 api 模块：`FakePromptRunner`（`.../agent/test/unit/FakePromptRunner.kt:79`）、`FakeOperationContext`（`.../test/unit/FakeOperationContext.kt:47`）；集成测试替身 `ScriptedLlmOperations`、`DummyObjectCreatingLlmOperations`（`.../agent/test/integration/`）。
- 文档：单元测试（prompt 与超参、流式 API、`withId()`/`creating()`）（`reference/testing/page.adoc:10-686`）；集成测试（`EmbabelMockitoIntegrationTest`、stub 方法 `whenCreateObject`/`whenGenerateText`、校验方法、LLM 配置校验）（`:687-821`）；带真实 LLM 的集成测试（`:856-1065`）；注解 agent 测试（`:1066-`）。
- README 的类型划分：Unit tests 可行；`Integration tests: tbd`（`vendor/embabel-agent/README.md:1052-1056`，见第 12 节）。

---

## 12. 文档 / specs 中明确写出的限制、未实现项、实验性功能（原样摘录）

### 12.1 项目成熟度与未实现

- `This project is in its early stages, but we have big plans.` — `vendor/embabel-agent/README.md:769`
- `- Integration tests: tbd` — `vendor/embabel-agent/README.md:1056`
- `> We are working toward allowing natural language actions and goals to be deployed.` — `vendor/embabel-agent/README.md:108`
- `Possible future modes:` / `- **Evolving** mode: Where the platform can work with multiple goals in the same process and modify a running process to add further goals and agents.` — `vendor/embabel-agent/README.md:150-155`
- `Embabel agent systems will also support federation, both with other Embabel systems (allowing planning to incorporate remote actions and goals) and third party agent frameworks.` — `vendor/embabel-agent/README.md:156-157`（“will also support”，即尚未具备）
- `Roadmap` 文档仅有标题 `UX Beyond the JVM` — `embabel-agent-docs/src/main/asciidoc/roadmap/roadmap.adoc:1-5`

### 12.2 模块状态与实验性 API

- `- *Incubating*: these modules are under active development and may have breaking changes in minor releases. However, they are considered generally usable and can be expected to graduate to stable. Use with caution.` — `modules/page.adoc:11-13`
- `- *Experimental*: these modules are early stage and may have breaking changes in any release. They are not recommended for production use. These modules may be removed without replacement and there is no guarantee of them graduating to a more stable status.` — `modules/page.adoc:14-16`
- `IMPORTANT: Any type or method annotated with the @ApiStatus.Experimental annotation is not guaranteed to be stable.` — `modules/page.adoc:335`
- `IMPORTANT: application code should not depend on any types under the com.embabel.agent.spi package. This is intended for provision of runtime infrastructure only, and may change without notice.` — `reference/api-evolution/page.adoc:18-19`
- 列为 Experimental 的模块：`embabel-agent-discord`、`embabel-agent-eval`、`embabel-agent-remote`、`embabel-agent-skills`、`embabel-agent-spec` — `modules/page.adoc:61-113`

### 12.3 持久化限制

- `The snapshot factory supports InMemoryBlackboard and assumes the predominant case of exactly one pending awaitable per WAITING process. Broader blackboard support should be added through a BlackboardSnapshotter SPI.` — `reference/persistence/page.adoc:218-220`
- `Snapshot and runtime-repository writes are not transactional. Concurrent conflicts are caught by optimistic locking on the snapshot version — the conflicting snapshot write is rejected and the exception propagates to the caller.` — `reference/persistence/page.adoc:221-224`
- `Agent class names are used as internal restore discriminators. Renaming or moving an agent class while snapshots from it are still in the store requires a migration step to update the stored class name.` — `reference/persistence/page.adoc:227-229`
- `The framework does not ship production relational database or cache configuration in the API module.` — `reference/persistence/page.adoc:35-37`
- `Snapshots do not save early-termination policies, so a hardBudgetLimit added through the process control does not survive a restore; set the cost on the Budget instead.` — `reference/agent-process/page.adoc:121`
- `Snapshots also do not save the cost of earlier calls, so a process rebuilt from a snapshot counts only spend made after the restore` — `reference/agent-process/page.adoc:122`
- `A snapshot saved by Embabel 1.5 or earlier has no such record and restores with the default behaviour` — `reference/agent-process/page.adoc:123`
- Spring cache 适配器：`No atomic compare-and-set. replace is a read-modify-write guarded by an in-JVM lock, so it is correct on a single node only.` / `Secondary indexes are emulated as companion entries under a reserved key prefix, and index updates are not atomic with the data write they accompany.` / `Expiry is not settable through the SPI.` — `reference/cache/page.adoc:63-73`

### 12.4 规划 / 执行限制

- `Even in open mode, the platform will only perform individual steps that have been specified.` — `vendor/embabel-agent/README.md:145-146`
- `Unlike GOAP and Utility, the Supervisor planner is *non-deterministic*. The LLM may choose different action sequences for the same inputs. This makes it less suitable for business-critical workflows requiring reproducibility.` — `reference/planners/page.adoc:596-601`
- Supervisor 不推荐：`You need reproducible, auditable execution paths` / `Actions have strict dependency ordering that must be enforced` / `Latency and cost matter (each decision requires an LLM call)` — `reference/planners/page.adoc:636-640`
- 并发进程：`When this happens only the first request is honoured … The remaining requests are silently dropped` — `reference/agent-process/page.adoc:67-72`；`requires actions to be safe to run concurrently against a shared blackboard` — `reference/agent-process/page.adoc:91`
- 并行工具循环标注为 experimental：`Tool loop type: default (sequential) or parallel (experimental)` — `reference/configuration/page.adoc:367`；`/** Parallel tool execution (experimental) */` — `.../api/tool/config/ToolLoopConfiguration.kt:80-81`
- `NOTE: Avoid using clearBlackboard on goal-achieving actions (those with @AchievesGoal). Clearing the blackboard removes hasRun tracking conditions, which may interfere with goal satisfaction.` — `reference/annotations/page.adoc:166-168`

### 12.5 工具限制

- Spring AI 工具参数/返回类型不支持：`Optional`、异步类型（`CompletableFuture`、`Future`）、响应式类型（`Flow`、`Mono`、`Flux`）、函数式类型 — `reference/tools/page.adoc:64-76`
- `JDK dynamic (interface-based) proxies are not supported for @LlmTool discovery; Tool.safelyFromInstance() returns an empty list for these proxies.` — `reference/tools/page.adoc:131-132`
- `IMPORTANT: For complex workflows with defined outputs, branching logic, loops, or state management, use Embabel's GOAP planner, Utility AI, or @State workflows instead. These provide deterministic, typesafe planning that is far more powerful and predictable than LLM-driven orchestration.` — `reference/tools/page.adoc:1988-1989`
- `By default **all** context entries are forwarded (passThrough behavior). For production deployments calling untrusted third-party MCP servers, register a ToolCallContextMcpMetaConverter bean to control what crosses the process boundary.` — `reference/tools/page.adoc:439-441`
- `NOTE: The cleanest security approach is to put only safe values into ToolCallContext in the first place — secrets belong in @Value / Vault / environment variables, not in the context bag.` — `reference/tools/page.adoc:520-521`
- README 对领域对象工具的警告：`When exposing @Tool methods on domain objects, be sure that the tool is safe to invoke. Even the best LLMs can get trigger-happy.` — `vendor/embabel-agent/README.md:814-816`

### 12.6 RAG 限制

- `**Limitation: Nested Properties Not Supported**` / `Filters currently operate on top-level properties only. Nested property paths like "address.city" or "metadata.source" are **not** supported.` — `reference/rag/page.adoc:805-816`
- `IMPORTANT: Eager search requires VectorSearch support in the underlying SearchOperations. If the store does not support vector search, withEagerSearchAbout() throws UnsupportedOperationException eagerly at configuration time.` — `reference/rag/page.adoc:590`
- Neo4j / pgvector store 在外部仓库，不在 vendor — `reference/rag/page.adoc:1503-1513`

### 12.7 模型 / LLM 限制

- 原生结构化输出限制（Required fields / Optional values / Nested and nullable arrays / Nullable enums and shared types / Streaming / `ifPossible` APIs / Provider coverage / `@EnumAsOneOf`）— `reference/llms/page.adoc:1696-1705`，其中 `**Streaming**: Native structured output is not supported for streaming by Spring AI currently`（`:1702`）、`Anthropic native structured output is currently disabled by default until its semantics are verified.`（`:1704`）
- 思考（thinking）限制：
  - `*Multi-turn (respond() API):* When a prior assistant turn contained thinking blocks … re-sending that turn via respond() drops the thinking content and signatures. … Avoid combining any active thinking budget with respond() multi-turn flows until ProviderOpaqueMessage support is added.` — `reference/thinking/page.adoc:338-342`
  - `*Streaming:* Native thinking SSE events (content_block_start(type=thinking)) are not yet extracted from the streaming path. Thinking blocks are only available from blocking (createObject) calls.` — `reference/thinking/page.adoc:344-346`
  - `*Tag hint on adaptive models:* … Anthropic refuses that request with the reasoning_extraction reason whenever the model thinks natively … Embabel does not remove the hint for these models.` — `reference/thinking/page.adoc:348-353`
  - `*Streaming with thinking on adaptive models:* … the request is refused with the reasoning_extraction reason` — `reference/thinking/page.adoc:355-361`
  - OpenAI：`Reasoning tokens (reasoningContent) from o-series models (o1, o3, o4-mini, etc.) are not yet extracted. Thinking blocks will be empty even when the model reasons internally. Support is planned as a follow-up.` — `reference/thinking/page.adoc:365-367`
  - Ollama：`However, the thinking field in the response is not yet extracted. Thinking blocks will be empty despite the model reasoning internally. Support is planned as a follow-up.` — `reference/thinking/page.adoc:372-374`
  - Google GenAI：`Thinking extraction is partially supported via Spring AI (includeThoughts, thinkingBudget). Behavior may vary by model and Spring AI integration version.` — `reference/thinking/page.adoc:378-379`
- 未定价模型与预算：`The cost budget counts a call to a model without a pricing model as $0, so it cannot tell how much that call cost.` — `reference/agent-process/page.adoc:109`；`Budget checks run between steps, so the first call to an unpriced model, and any further calls in the same step, can already incur charges before the process stops.` — `reference/agent-process/page.adoc:116`
- 成本事件无法阻止刚发生的调用：`Cost events fire *after* the call completes, so they cannot stop the call that just ran. What they can do is stop the *next* one.` — `reference/cost-tracking/page.adoc:85-86`
- 角色不回退（原文见 9.3）— `reference/llms/page.adoc:665-669`
- BYOK 上下文传播限制：`It does not reach threads your own code spawns: capture it there with ModelSelectionContextHolder.get() and re-establish it inside the new thread.` — `reference/llms/page.adoc:780-782`（源码注释同：`.../ModelSelectionContext.kt:71-75`）

### 12.8 Agent Skills 限制

- `Script execution:: Skills with scripts/ directories are loaded, but script execution is not yet supported. A warning is logged when such skills are loaded.` — `reference/agent_skills/page.adoc:353-355`
- `allowed-tools field:: The allowed-tools frontmatter field is parsed but not currently enforced.` — `reference/agent_skills/page.adoc:357-358`

### 12.9 决策服务（System One / TypeSafe / Cloudflare / decision specs）实验性

- `Every type on this page carries @ApiStatus.Experimental. Promotion needs a consumer application that uses this client with Jev on TypeSafe and with CLEF on a local Ollama.` — `reference/systemone/page.adoc:376-379`
- `Decision calls are not recorded as LLM or embedding invocations, so they appear in no cost report and no cost budget counts or stops them.` / `The API is experimental so real integrations can shape it. The code is maintained as production code.` — `reference/typesafe/page.adoc:158-163`（Cloudflare 同句：`reference/cloudflare/page.adoc:170-172`）
- `The Workers AI mapping is tested against Cloudflare's published schemas with a mock server.` — `reference/cloudflare/page.adoc:174`
- `Cloudflare's CLEF schema truncates long text state to fit the model's context window … A request within the schema limits can still lose text to truncation` — `reference/cloudflare/page.adoc:38-39`
- decision-execution：`Every type on this page carries @ApiStatus.Experimental. The owner is James Dunnam (GitHub @jimador). Promotion to stable needs all of these: …` — `reference/decision-execution/page.adoc:898-911`
- decision-specs：`Every decision type on this page carries @ApiStatus.Experimental.` — `reference/decision-specs/page.adoc:12`
- classification：`These contracts are experimental and live in embabel-agent-ai.` — `reference/classification/page.adoc:12`
- llm-decisions 标题即 `LLM decision services (experimental)` — `reference/llm-decisions/page.adoc:2`

### 12.10 Guardrails 限制

- 属性注册的全局 guardrail 不是 Spring bean：`@Autowired, @Value, and constructor injection of Spring beans **do not work**` / `@PostConstruct / @PreDestroy lifecycle callbacks are **not invoked**` / `ApplicationContextAware, BeanNameAware, and similar *Aware callbacks are **not invoked**` — `reference/guardrails/page.adoc:492-502`
- 默认非严格模式：`By default (fail-on-error=false), if a configured guardrail cannot be instantiated … the error is logged and the application continues with the remaining guardrails.` — `reference/guardrails/page.adoc:628-630`
- `In addition, a planned validation framework for Agent Actions will reuse the same data structures as guardrails` — `reference/guardrails/page.adoc:761`（“planned”，尚未实现）
- 无内置厂商 guardrail — `reference/guardrails/page.adoc:7-12`

### 12.11 可观测性限制

- Coming Soon：`Pre-built Grafana Dashboards` / `Scoped RAG span (request→response duration + enhancement children)` / `Guardrail span (embabel.guardrail, one per input/output phase)` — `vendor/embabel-agent/embabel-agent-observability/README.md:230-236`
- 迁移提示：`Config prefix renamed: embabel.observability.* → embabel.agent.platform.observability.*. The old prefix is **silently ignored** (no startup error)`；`trace-http-details now defaults to false (was true)`；`Removed properties: tracer-name and tracer-version no longer exist.` — `vendor/embabel-agent/embabel-agent-observability/README.md:256-260`
- 该模块 README 注明库发布在 Embabel snapshot 仓库 — `vendor/embabel-agent/embabel-agent-observability/README.md:30-41`

### 12.12 MCP / A2A 限制

- SSE 传输弃用：`SSE transport (protocol: SSE, endpoint http://localhost:8080/sse) is still accepted but WebMvcSseServerTransportProvider is @Deprecated(forRemoval=true) in Spring AI 2.0 and will be removed in a future release.`；`On server shutdown, connections are closed abruptly rather than gracefully (Tomcat waits up to 30 seconds before force-closing them) — this is a known upstream issue (Spring AI #4002, MCP Java SDK #635).` — `reference/integrations/page.adoc:78-86`
- A2A server 任务仅在内存：`The A2A server keeps each task and its events in memory so that tasks/get and tasks/resubscribe can serve it.` — `reference/integrations/page.adoc:836`
- `contextId` 存于 JVM 本地 per-thread store，不进 HTTP header/baggage — `reference/integrations/page.adoc:881-883`

### 12.13 specs/

- `vendor/embabel-agent/specs/` 下仅有一份规范：`promptrunner-delegation.md`（拆分 `PromptRunner` 职责、引入 `PromptExecutionDelegate` 的 6 阶段迁移计划，含进度日志）。其“Considerations”写道：`Do not break backwards compatibility, except for the members mentioned in step 4.` — `vendor/embabel-agent/specs/promptrunner-delegation.md:56-58`。该 spec 是内部重构计划，不含能力限制说明。源码中已存在对应类型：`.../api/common/support/PromptExecutionDelegate.kt`、`OperationContextDelegate.kt`、`DelegatingStreamingPromptRunner.kt`。

### 12.14 文档中的 TODO 标记（说明文档本身不完整）

- `reference/annotations/page.adoc:170`、`:315`、`:769`、`:887`、`:1202`；`reference/types/page.adoc:491`；`reference/prompt-contributors/page.adoc:12`；`reference/flow/page.adoc:64`、`:73`。

---

## 关键源码位置（后续深挖最值得读的文件）

路径均相对仓库根目录。

**编程模型与规划**
1. `vendor/embabel-agent/embabel-agent-api/src/main/kotlin/com/embabel/agent/api/annotation/annotations.kt`（`@Agent`/`@Action`/`@Condition`/`@Cost`/`@State`/`@EmbabelComponent`）
2. `vendor/embabel-agent/embabel-agent-api/src/main/java/com/embabel/agent/api/annotation/AchievesGoal.java`、`.../Export.java`
3. `vendor/embabel-agent/embabel-agent-api/src/main/kotlin/com/embabel/agent/api/common/Ai.kt`、`.../PromptRunner.kt`
4. `vendor/embabel-agent/embabel-agent-common/embabel-agent-ai/src/main/kotlin/com/embabel/common/ai/model/LlmOptions.kt`、`PricingModel.kt`、`ModelSelectionCriteria.kt`
5. `vendor/embabel-agent/embabel-agent-api/src/main/kotlin/com/embabel/agent/api/common/PlannerType.kt`、`.../plan/goap/astar/AStarGoapPlanner.kt`、`.../plan/utility/UtilityPlanner.kt`、`.../plan/utility/HybridUtilityPlanner.kt`、`.../api/annotation/support/SupervisorAgentFactory.kt`
6. `vendor/embabel-agent/embabel-agent-api/src/main/kotlin/com/embabel/agent/core/AgentProcess.kt`、`Blackboard.kt`、`Action.kt`、`Goal.kt`、`ProcessOptions.kt`、`EarlyTerminationPolicy.kt`
7. `vendor/embabel-agent/embabel-agent-api/src/main/kotlin/com/embabel/agent/core/support/SimpleAgentProcess.kt`、`ConcurrentAgentProcess.kt`、`AbstractAgentProcess.kt`、`DefaultAgentPlatform.kt`、`BlackboardWorldStateDeterminer.kt`

**工具**
8. `vendor/embabel-agent/embabel-agent-api/src/main/kotlin/com/embabel/agent/api/tool/Tool.kt`、`ToolCallContext.kt`、`DelegatingTool.kt`、`ArtifactSinkingTool.kt`、`ReplanningTools.kt`
9. `vendor/embabel-agent/embabel-agent-api/src/main/kotlin/com/embabel/agent/spi/loop/ToolLoop.kt`、`.../loop/support/DefaultToolLoop.kt`、`ParallelToolLoop.kt`、`.../loop/ToolInjectionStrategy.kt`、`.../loop/UnfoldingToolInjectionStrategy.kt`、`.../api/tool/config/ToolLoopConfiguration.kt`
10. `vendor/embabel-agent/embabel-agent-api/src/main/kotlin/com/embabel/agent/api/tool/progressive/ProgressiveTool.kt`、`UnfoldingTool.kt`；`.../api/tool/agentic/`（`AgenticTool.kt`、`playbook/`、`state/`、`simple/`）；`.../api/annotation/UnfoldingTools.kt`、`LlmTool.kt`
11. `vendor/embabel-agent/embabel-agent-api/src/main/kotlin/com/embabel/agent/core/ToolGroup.kt`、`.../spi/ToolGroupResolver.kt`、`.../spi/support/RegistryToolGroupResolver.kt`、`.../tools/mcp/ToolCallContextMcpMetaConverter.kt`
12. `vendor/embabel-agent/embabel-agent-api/src/main/kotlin/com/embabel/agent/api/tool/hitl/ConfirmationGuardedTool.kt`、`.../core/hitl/wait.kt`、`.../core/hitl/WaitFor.java`

**安全 / 治理**
13. `vendor/embabel-agent/embabel-agent-mcp/embabel-agent-mcp-security/src/main/kotlin/com/embabel/agent/mcpserver/security/SecureAgentTool.kt`、`SecureAgentToolAspect.kt`
14. `vendor/embabel-agent/embabel-agent-api/src/main/kotlin/com/embabel/agent/api/validation/guardrails/`（`UserInputGuardRail.kt`、`AssistantMessageGuardRail.kt`、`GuardRail.kt`）、`.../spi/support/guardrails/GlobalGuardRailsRegistry.kt`
15. `vendor/embabel-agent/embabel-agent-api/src/main/kotlin/com/embabel/common/ai/model/ModelSelectionContext.kt`、`RoleResolver.kt`、`ConfigurableRoleResolver.kt`、`ConfigurableModelProvider.kt`

**RAG / 数据**
16. `vendor/embabel-agent/embabel-agent-rag/embabel-agent-rag-core/src/main/kotlin/com/embabel/agent/rag/tools/ToolishRag.kt`、`.../service/SearchOperations.kt`、`.../model/`（`Chunk.kt`、`ContentElement.kt`、`NamedEntity.kt`、`Relationship.kt`）、`.../ingestion/`、`.../filter/`
17. `vendor/embabel-agent/embabel-agent-rag/embabel-agent-rag-lucene/src/main/kotlin/com/embabel/agent/rag/lucene/LuceneSearchOperations.kt`；`.../embabel-agent-rag-pipeline/src/main/kotlin/com/embabel/agent/rag/`
18. `vendor/embabel-agent/embabel-agent-jdbc/src/main/kotlin/com/embabel/agent/jdbc/JdbcAgentProcessSnapshotStore.kt`、`.../src/main/resources/com/embabel/agent/jdbc/schema.sql`

**持久化 / 会话**
19. `vendor/embabel-agent/embabel-agent-api/src/main/kotlin/com/embabel/agent/spi/persistence/AgentProcessSnapshots.kt`、`.../spi/support/persistence/`（`AgentProcessSnapshot.kt`、`AgentProcessSnapshotFactory.kt`、`AgentProcessSnapshotRestorer.kt`、`InMemoryAgentProcessSnapshotStore.kt`）
20. `vendor/embabel-agent/embabel-agent-api/src/main/kotlin/com/embabel/agent/core/AgentProcessRepository.kt`、`.../spi/ContextRepository.kt`、`.../chat/agent/AgentProcessChatbot.kt`、`.../chat/support/InMemoryConversation.kt`

**模型 / 可观测性 / 部署**
21. `vendor/embabel-agent/embabel-agent-common/embabel-agent-byok/src/main/kotlin/com/embabel/common/byok/ByokFactory.kt`；`vendor/embabel-agent/embabel-agent-autoconfigure/models/embabel-agent-byok-autoconfigure/src/main/`；`vendor/embabel-agent/embabel-agent-openai/src/main/resources/models/openai-models.yml`
22. `vendor/embabel-agent/embabel-agent-observability/src/main/java/com/embabel/agent/observability/tracing/EmbabelSpanEventListener.java`、`.../metrics/EmbabelMetricsEventListener.java`、`.../annotation/Tracked.java`
23. `vendor/embabel-agent/embabel-agent-common/embabel-agent-webmvc/src/main/kotlin/com/embabel/agent/web/rest/AgentProcessController.kt`、`.../web/sse/SseController.kt`；`vendor/embabel-agent/embabel-agent-a2a/src/main/kotlin/com/embabel/agent/a2a/`；`vendor/embabel-agent/embabel-agent-mcp/embabel-agent-mcpserver/src/main/`

**文档（最密集的信息源）**
24. `vendor/embabel-agent/embabel-agent-docs/src/main/asciidoc/reference/tools/page.adoc`（5026 行，工具全景）
25. `vendor/embabel-agent/embabel-agent-docs/src/main/asciidoc/reference/annotations/page.adoc`、`.../planners/page.adoc`、`.../rag/page.adoc`、`.../llms/page.adoc`、`.../persistence/page.adoc`、`.../guardrails/page.adoc`、`.../chatbots/page.adoc`、`.../states/page.adoc`、`.../agent-process/page.adoc`、`.../cost-tracking/page.adoc`、`.../integrations/page.adoc`
26. `vendor/embabel-agent/README.md`、`vendor/embabel-agent/README-appendix.md`、`vendor/embabel-agent/CLAUDE.md`、`vendor/embabel-agent/specs/promptrunner-delegation.md`
