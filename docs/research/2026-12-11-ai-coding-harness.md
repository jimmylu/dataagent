# AI 主导 Rust 后端开发的工程 harness：研究与选型

- 研究日期：2026-12-11；官方网页最终核查：2026-12-12。文件名沿用任务指定日期。
- 状态：研究建议；本文没有安装 SDD 工具、技能包或插件，没有修改工程、CI 或 agent 配置。工程初始化由主线程独立完成。
- 证据方法：直接读取工具维护者仓库、语言官方手册、平台官方文档。网页及 `main` 分支是当日可访问的滚动内容，并非冻结版本；本文不宣称已安装或实测这些工具，不据文档页面推断本机版本。正式引入时另锁版本/commit，并验证命令。
- 隐私边界：公开查询只包含通用工具名和官方 URL，没有上传项目文档、源码、路径或业务数据。

## 1. 结论与当前范围

**推荐轻量 repo-native SDD：沿用 `docs/plans/` 和 `validation/`，用一个当前切片的规格、可执行检查和可追溯证据构成闭环。现在不安装 GitHub Spec Kit、OpenSpec 或大型 skills 套件。** 此选择是针对本仓库阶段的工程判断，不是官方对三者效果的比较结论。

本地依据是 [Rust 方案](../plans/2026-12-11-semantic-layer-rust-design.md) 与 [验证说明](../../validation/README.md)。前者明确仍为设计，后者区分探针与实际服务、解析/规划/执行，以及成功、语义不一致、环境阻塞、未执行。这些约定应继承，不能用新脚手架覆盖已有证据边界。

本轮实际交付范围以最新用户要求为准：**纯后端 API/CLI 的工程 harness**；UI、YAML 导入、完整管理生命周期、Presto 验证延期。原方案的最终能力目标仍保留，但本轮不将它们列作已实现能力，也不为了启动 harness 创建全部规划 crate。初始化成功只代表后续开发有可靠运行轨道，不代表 metric 语义层、Spark 能力下限或三个后端已经验收。

应立即落地：固定工具链与依赖、最小 workspace、共享应用层与 API/CLI 边界、统一检查入口、真实合同测试、最小权限 CI、依赖策略、简短上下文索引、验收/证据追踪。应延后：通用工作流平台、多 agent 编排、全套生成式技能、完整观测平台、所有后端默认集成测试、发布证明体系。

## 2. 官方证据与推论的界线

| 一手资料确认的事实 | 对本项目的建议，非来源原话 |
|---|---|
| OpenAI 的工程实践将简短 AGENTS 作为目录，详细知识放仓库内，并用机械检查约束架构。[官方案例](https://openai.com/index/harness-engineering/) | 把说明写成路标，把必须满足的条件落实成测试/CI；不照搬其无人审查合并方式，也不引用其速度估计作为本项目收益承诺。 |
| Spec Kit 提供流程、模板、集成、扩展、预设和工作流；SDD 核心流程包含原则、规格、计划、任务、实现，以及 implement/converge 的收敛循环。[官方 README](https://github.com/github/spec-kit) | 当前已有完整设计，重新生成一套体系容易产生双份真源；先借用规格到验收的结构。 |
| OpenSpec 区分现状规格和变更目录，以增量规格描述修改，归档时更新规格。[官方概念说明](https://github.com/Fission-AI/OpenSpec/blob/main/docs/concepts.md) | 多个并行变化开始产生规格同步成本时，优先评估 OpenSpec。 |
| Agent Skills 规定元数据、按需加载的主体与资源三层；`allowed-tools` 支持仍有实现差异。[官方规范](https://agentskills.io/specification) | 技能按任务需要加载；权限控制不能靠技能文字或 frontmatter 代替。 |
| Cargo 会执行构建脚本；过程宏在编译期拥有编译器的资源访问能力。[构建脚本](https://doc.rust-lang.org/cargo/reference/build-scripts.html)、[过程宏](https://doc.rust-lang.org/reference/procedural-macros.html) | `cargo check/test` 是执行第三方代码的边界，应在无生产凭据的环境运行。 |

没有找到能直接证明“某个 SDD 框架让此类 Rust 语义后端缺陷率最低”的官方对照实验。以下比较依据可观察的工作方式和维护成本，不使用星标数、宣传语或任意评分替代效果证据。

## 3. SDD 选择：借鉴结构，避免重复真源

| 维度 | GitHub Spec Kit | OpenSpec | 轻量 repo-native |
|---|---|---|---|
| 工作单位 | 规格经计划/任务推进；可扩展组织流程 | 当前规格 + 每项变更的 proposal/design/tasks/deltas | 现有方案 + 当前切片验收表 + 实现 PR |
| 本项目主要收益 | 跨项目原则和模板一致，流程可复用 | 已有行为的变更、同步、归档更显式 | 不迁移既有资料，最低启动与维护成本 |
| 主要代价 | CLI、模板、集成、扩展及升级需要审查 | CLI、目录约定、规格同步和工具集成需要维护 | 团队自行维持 ID、链接和状态纪律 |
| 当前适配 | 可用，但本轮收益不抵额外流程 | 可用，但现阶段现状规格较少 | 推荐 |
| 将来触发条件 | 多项目重复相同流程、需要统一组织准则 | 并行变更多、当前合同与提议经常混淆 | 小团队、切片可审查且证据链稳定时持续使用 |

来源：[Spec Kit README](https://github.com/github/spec-kit)、[OpenSpec README](https://github.com/Fission-AI/OpenSpec)、[OpenSpec concepts](https://github.com/Fission-AI/OpenSpec/blob/main/docs/concepts.md)。表中成本和选型为本报告判断。Spec Kit 也支持已有工程及自定义流程，不能简单称其“只能绿地”或“固定瀑布”；OpenSpec 也并非只适合维护旧系统。

建议采用以下最小流程，不新增专属 CLI：

1. **确定切片**：引用原设计章节，写清输入、输出、错误、资源边界和明确延期项；对当前已授权范围直接实施，只有改变合同/权限/外部副作用才升级决策。
2. **列验收场景**：每项给稳定 ID、可观察结果和证据来源；对语义规则先给人工可核对的小数据期望。
3. **实现最小纵向路径**：共享核心逻辑，API/CLI 只做协议转换；不能靠复制两份业务代码保证一致。
4. **执行检查**：开发时跑受影响测试，交付前运行统一入口；失败必须修复或报告阻塞。
5. **审查差异与证据**：检查合同、代码、依赖、CI、测试期望是否同时被改；测试更新不能自动视为正确。
6. **同步状态**：记录实际支持、未运行、阻塞、延期；归档本切片结果，不把长期计划改成“全部完成”。

一个切片文档或原计划中的章节足够，字段为：`范围 / 非目标 / 合同与验收ID / 实现与测试位置 / 风险与依赖变化 / 命令和结果 / 未验证项`。不强制每次小改动生成 proposal、design、tasks、ADR 四份文档。只有持久的架构选择才需要独立决策记录。

若以后迁移 OpenSpec，先在一个非关键切片试用，核对生成文件和归档差异；若选择 Spec Kit，锁定版本并只启用必要流程。两者都不能用模板验证成功替代 Rust 测试通过，也不应由初始化顺带安装社区 catalog、外部连接器或 hook。Spec Kit 自身也提示 catalog 收录不等于审计或背书。[安装与能力说明](https://github.com/github/spec-kit)

## 4. AGENTS 与 skills：渐进披露和真实边界

建议上下文分四层，初始只需前两层：

| 层 | 内容 | 本轮处理 |
|---|---|---|
| 根索引 | 当前范围、目录路标、唯一检查命令、不可伪造的证据规则、外发/凭据边界 | 由主线程维护简短 AGENTS；本文不修改 |
| 任务资料 | Rust 方案、验证说明、当前切片 | 保留原位置，以链接关联 |
| 局部约定 | 如 compiler 的语义不变量、backend 的取消协议 | 代码边界稳定且规则确实不同后再加 |
| 可重复流程 | 例如“增加指标语义案例”“升级 DataFusion 并验证 Arrow 对齐” | 出现重复劳动后再抽成小技能 |

根索引建议保持约一页，行数是本项目的维护目标，不是规范硬限制。不要拷贝全套语言教程、全量方案或第三方仓库约定；`def/` 下的上游源码是参考材料，其 AGENTS 不是本项目根规则。

Codex 官方仓库将 AGENTS 用法指向专门指南，但本轮该指南站点持续返回 TLS/连接错误，因此不将其具体加载顺序、覆盖规则或默认容量作为本次已验证事实。重要局部规则仍建议在根索引给显式路标；深层文件的自动加载时机须用当前客户端验证。[官方仓库入口](https://github.com/openai/codex/blob/main/docs/agents_md.md)、[待复核的 Codex AGENTS 指南](https://developers.openai.com/codex/guides/agents-md)

Claude Code 当日文档描述了 CLAUDE.md、AGENTS.md 和按路径加载规则，但实际支持受客户端版本及配置影响。不要维护两套独立规则正文；先验证当前客户端到底加载了什么，再决定是否需要薄适配入口。[Claude Code 项目记忆](https://code.claude.com/docs/en/memory)

Skills 应包含明确触发条件、输入输出、少量步骤和引用；脚本通过仓库中的稳定检查入口执行。Agent Skills 官方建议元数据启动时加载、主体激活时加载、资源按需读取，并建议主体少于 500 行。这是上下文组织方式，不是执行权限沙箱。[Agent Skills specification](https://agentskills.io/specification)

**规则文字负责指导，CI/权限/隔离负责执行约束。** 不把“禁止外发”“不要读凭据”只写在提示中；同样也不能声称写了 hook 就覆盖所有工具通道。Claude Code 文档明确区分上下文说明与强制配置，其 Bash 沙箱并不包住文件工具、MCP、hooks 等所有进程。若需统一边界，应隔离整个 agent 进程和工具运行环境。[记忆边界](https://code.claude.com/docs/en/memory)、[沙箱覆盖范围](https://code.claude.com/docs/en/sandboxing)

## 5. 测试和 CI：从成功消息到可核查证据

### 5.1 最小检查入口

建议一个仓库内入口供本地和 CI 共用，可为已有 Makefile 或简单脚本；没有必要为了四条命令新增 xtask crate。基线命令如下，具体 feature 矩阵随实际 workspace 校准：

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo test --workspace --doc --locked
```

普通 `cargo test` 默认已含 doctest，最后一条可省；单独列出是提醒以后更换 runner 或使用 target 过滤时不能丢掉文档测试。不要把 `--all-targets` 与“所有 feature 都覆盖”混为一谈；也不要无条件 `--all-features`，互斥后端或平台 feature 应形成明确矩阵。[Cargo test 官方语义](https://doc.rust-lang.org/cargo/commands/cargo-test.html)

CI 记录 `rustc -Vv`、Cargo 版本、目标平台和检查命令。固定 `rust-toolchain.toml` 到验证过的精确版本并包含 rustfmt/clippy，提交 `Cargo.lock`；`rust-version` 表达 MSRV，若宣称支持更老 MSRV 就另跑对应 CI，不能由开发工具链固定自动推出。[rustup 工具链覆盖与固定](https://rust-lang.github.io/rustup/overrides.html)

### 5.2 测试分层及初始化应证明什么

| 层 | 最值得验证的行为 | 本轮要求 |
|---|---|---|
| 核心纯函数/类型 | 输入边界、稳定错误分类、确定性 | 若已提供该行为，须有相应测试 |
| API 合同 | 真正挂载路由、状态码、响应结构、非法输入处理 | 至少正向请求和负向请求；健康检查只能证明进程入口 |
| CLI 合同 | 真实二进制的退出码、stdout/stderr、参数错误 | 至少成功/失败各一；只测 clap 构造不够 |
| API/CLI 共用应用层 | 对同一输入产生一致业务结果或错误 | 提供实际业务命令时落地 |
| 语义回归 | NULL、decimal、时区、粒度、名称绑定及 MEASURE 展开 | 随语义切片增加；当前脚手架不能冒领 |
| 后端真实集成 | 锁定引擎版本、fixture、结果类型及取消 | Doris/Druid 后续专门 job；Presto 明确延期 |

优先测能推翻错误实现的行为，避免“创建结构体再断言自己刚设置的值”。测试先从合同推导，再由实现满足；AI 同时生成实现和期望容易共享错误假设，因此关键语义期望必须来自人工可检查例子、独立参考实现或已记录的基线行为。

对 SQL 编译器，snapshot 适合审查 plan/SQL 的结构变化，但不是结果 oracle。DataFusion 升级时检查依赖对齐及结果回归，不能仅更新快照。未来加入属性测试时，可测 alpha-renaming 后语义不变、无排序结果的规范化比较、非法引用拒绝；不要假定所有数值聚合都满足交换/结合律。浮点误差、NULL 和 decimal 溢出都可能使“直觉属性”错误。Proptest 的官方实现可作为之后的工具选择，目前不要求为了脚手架引入。[Proptest](https://github.com/proptest-rs/proptest)

### 5.3 证据格式与完成判定

每次交付至少记录：代码 commit（未提交时记文件/补丁摘要）、日期、工具链、锁文件摘要、命令、退出码、测试统计、原始日志位置、外部服务版本、未运行项及原因。没有 commit 时不能虚构 SHA；网页研究也不能伪造访问版本。CI 日志与 artifact 可保存机器输出，小型语义 fixture/期望留在版本库，避免提交巨大构建日志。

验收追踪表建议：

| 验收 ID | 合同 | 测试/探针 | 结果 | 证据位置 |
|---|---|---|---|---|
| H-API-01 | 已实现的 API 返回已声明响应 | 实际路由测试 | 未执行/通过/失败 | 运行日志或 CI URL |
| H-CLI-01 | 非法参数有非零退出码 | 二进制集成测试 | 同上 | 同上 |
| SEM-xxx | 特定指标语义符合合同 | fixture + 参考期望 | 同上 | 小型原始结果 |
| BE-PRESTO | Presto 真实协议与语义 | 后续真实环境 | 延期 | 延期说明 |

这是示例模板，不是本次测试结果。最终报告严格区分 `passed / failed / blocked / not_run / deferred`。网络失败、服务未启动、被忽略测试不是通过；手写目标 SQL 通过不代表自动 emitter 已实现；Python DataFusion 探针通过不代表 Rust bridge 已验证。[现有验证约定](../../validation/README.md)

## 6. 供应链与隔离

### 6.1 依赖信任分层

- **固定不等于可信**：锁定 Rust、Cargo 依赖及 CI 工具版本，减少漂移；依赖新增/更新仍审查来源、许可证、必要 feature、build.rs、proc-macro 和传递依赖。`Cargo.lock` 本身不证明代码安全。
- **选择一个主依赖审查入口**：建议 `cargo-deny`，覆盖 advisories、licenses、bans、sources；RustSec 的 `cargo-audit` 可单独承担漏洞扫描，初期不必同时维护重复门禁。工具自身固定版本，安装也使用其锁文件支持的方式。[cargo-deny checks](https://embarkstudios.github.io/cargo-deny/checks/index.html)、[RustSec 官方工具说明](https://rustsec.org/)
- **政策要能执行**：选择允许许可证和来源；未知来源不静默放行；漏洞例外记录 advisory、理由、负责人和到期日。通用重复依赖先审查，Arrow/sqlparser 这类跨边界共享类型重点对齐；不能看到任何重复版本就一概阻断。
- **数据时效可见**：审查输出记录工具版本与 advisory 数据库时间/修订。漏洞库下载失败单列阻塞；没有新漏洞结果不等于依赖完全安全。定期扫描能发现锁文件未变但新披露的漏洞。

### 6.2 获取和执行分开

建议在可信、受限网络阶段获取已锁定依赖，然后在无生产凭据的临时执行环境运行检查：

```sh
cargo fetch --locked
cargo test --workspace --frozen
```

官方定义 `--frozen` 为 `--locked` 加 `--offline`，`fetch` 后可为后续 Cargo 操作准备依赖。[Cargo fetch](https://doc.rust-lang.org/cargo/commands/cargo-fetch.html)

**这里的 offline 约束 Cargo 自身网络行为，不是操作系统网络隔离。** build.rs、proc-macro、测试程序可以执行代码；要约束它们，必须用 OS/容器/VM 的网络、文件和进程权限。测试还可能需要 loopback 或本地数据库，按 job 声明并提供最小范围，不应全局解禁网络。[Cargo build scripts](https://doc.rust-lang.org/cargo/reference/build-scripts.html)、[Rust procedural macros](https://doc.rust-lang.org/reference/procedural-macros.html)

本轮建议无生产凭据、无真实业务数据；只挂载工作区和必要缓存，不挂整个 HOME、SSH agent、云凭据或 Docker socket。容器非 root、不 privileged、设置 CPU/内存/时限，网络仅开放所需源。容器并非自动完备的安全边界，Docker daemon 本身有高权限攻击面。[Docker Engine security](https://docs.docker.com/engine/security/)

Git worktree 只能隔离代码变更，不隔离进程、凭据、网络或共享缓存；适合并行开发但不是沙箱。后续并行切片要有各自临时目录、端口、数据库 namespace，并限制构建并发，避免 DataFusion 构建耗尽内存。初始阶段无需上多 agent 调度平台。

### 6.3 GitHub Actions 的最小安全基线

建议由主线程在初始化 CI 中落地：

- PR 检查默认 `contents: read`，不注入部署/数据库生产 secrets；checkout 不持久保存不需要的 Git 凭据。
- 本轮可将 Actions 固定到完整 commit SHA，并在注释中写可读版本；工具和镜像也有明确版本，不使用无约束 latest。当日 GitHub 文档还提供 workflow dependency lockfiles，完整 SHA 是其列出的另一种固定方式，不应宣称是唯一办法。采用 lockfile 前须核对仓库/runner 支持和更新流程。
- 不在 `pull_request_target` 等高权限上下文 checkout 并执行不可信 PR 代码；发布 job 与测试 job 分离。
- 不将 PR 标题、分支名等不可信字段直接拼接进 shell；通过环境变量传入并正确引用。
- 缓存只是加速，不当作可信构建结果；受信和不受信任务隔离可写缓存，key 至少体现平台、工具链和锁文件。
- 定义超时与合理并发；上传脱敏失败日志，避免包含数据库凭据、真实 SQL 数据及整份环境变量。

上述能力和风险来自 [GitHub Actions secure use reference](https://docs.github.com/en/actions/reference/security/secure-use)；具体组合是本报告推荐。仓库有 CI 文件不等于远端工作流已运行，分支保护/required checks 是仓库设置，也不能仅靠 YAML 文件声称已启用。当前若尚无 Git 仓库/远端，应报告本地验证结果和待启用的远端门禁。

## 7. 初始化落地清单与明确延期

| 优先级 | 现在实际应落地 | 验收证据 |
|---|---|---|
| 必须 | 最小 Rust workspace、API/CLI 入口、共享核心；不创建全量空壳 crate | cargo metadata/build/test 结果及实际文件 |
| 必须 | 精确工具链、Cargo.lock、统一 fmt/clippy/test 入口 | 从干净环境或明确条件下重跑成功 |
| 必须 | API/CLI 正向与负向合同测试 | 真实命令、退出码与测试记录 |
| 必须 | 当前范围与延期清单，验收 ID 到测试链接 | 文档与现有行为一致 |
| 必须 | 最小权限 CI、固定 Actions、超时；无生产凭据 | workflow 审查，远端运行状态单独说明 |
| 应做 | cargo-deny 策略和扫描入口 | 实际扫描结果，或明确安装/网络阻塞 |
| 应做 | 短 AGENTS 路标，检查客户端实际加载 | 新会话可定位正确计划和检查入口 |
| 后续按需 | 局部 skills、属性测试、fuzz、nextest、基准 | 实际重复问题或测试性能瓶颈触发 |
| 延期 | UI、YAML 导入、完整管理生命周期、Presto 验证 | 明确 deferred，不能作为通过计数 |
| 发布前 | 制品来源证明、SBOM、签名、发布权限和升级策略 | 发布产物与验证程序；当前不空建体系 |

把“harness 已初始化”定义为：下一位开发者或 agent 能找到当前合同，执行一个可靠检查入口，看到真实成功/失败证据，并在受限环境内提出一个可审查的变更。不要用文档数量、技能数量、生成代码量或全绿但无有效断言的 CI 作为完成指标。

## 8. 研究限制与重新评估

本次完成官方资料研究和本地范围核对，没有安装/benchmark Spec Kit 或 OpenSpec，没有验证当前 agent 客户端的自动加载行为，没有执行 Rust 项目或 CI，也没有验证隔离配置实际生效。工程构建、测试与落地结果以主线程的独立执行证据为准。

资料中的 `main`、官方文档及重定向页面可能继续变化；若准备安装工具，应重新核对 release、CLI 语法和权限行为。尤其不要从旧博客推断当前 OpenSpec 命令、Spec Kit 安装参数或 Claude Code 对 AGENTS 的支持。

建议在两个真实语义切片完成后复盘：规格是否容易定位，验收是否漏项，测试是否能发现真实错误，CI 是否稳定，依赖例外是否积累。若主要成本是规格并行与同步，试用 OpenSpec；若主要成本是跨项目统一流程，评估 Spec Kit；若主要问题是 oracle 不可靠或测试不足，优先补证据，而不是更换 SDD 框架。
