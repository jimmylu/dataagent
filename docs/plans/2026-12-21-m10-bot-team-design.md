# M10 bot 团队设计：决策清账与外部语义导入闭环

2026-12-21。基线 `e43e3bc`（063）。本文记录团队构成、编排方式、决策门和第一轮任务。实施前如需调整，先改本文。

## 1. 目标

下一阶段主题是「从外部目录到可查询指标」：把同步（061）、评估（062）、导入（新切片）、绑定、发布、查询串成一条用户可见的完整路径。前置动作是把 058—063 的待确认决策清账。

仓库现状（2026-12-21）：

- 058—063 六个切片状态均为 `draft`，共 69 项决策"按推荐项实现、待 owner 确认"。其中范围类 45 项（059 D1—D6、060 G1—G11、061 U1—U8、062 S1—S8、063 S1—S6、058 E1—E6），实现类 24 项（059 的 E1—E24）。057 的 P1—P6 是 owner 已评审决定的先例，格式可参照。
- 互操作评估只有 Unity Catalog `0.1` 能得到 `equivalent`；`1.1` 与 Ossie 因没有可执行的参考而停在 `unverified`、不给草稿。本地 `def/spark` 为 4.3.0，只接受 `0.1`。
- 生产放行是独立轨道（043 未放行、3 项传递依赖停维、多架构与生产规模未验），不在本团队范围内。

## 2. 团队构成

| 角色 | agent | 职责 | 产出物 | 不做什么 |
|---|---|---|---|---|
| 协调者（主会话） | Claude | 拆任务、派发、决策门、合并、汇总 | Run 与任务 DAG、评审汇总、状态报告 | 不写实现代码 |
| 产品/规格评审官 | Claude | 写 M10 产品简报；为范围类决策出评审包 | `docs/plans/2026-12-21-m10-*/`、`docs/decisions/006-*.md` | 不改规格状态、不写代码 |
| 互操作研究员 | Claude | 调研 `1.1` 可执行参考；能实测就实测 | `docs/research/2026-12-21-*.md` 与原始命令输出 | 不改 `crates/` |
| 规格架构师 | Claude | 按 `spec-slice` 写导入切片 | `specs/064-*/` | 不实现代码 |
| 实现工程师 | Claude | 按 `rust-delivery` 与 `tdd`：先写失败测试，再实现最小切片 | `crates/` diff、初步 evidence | 不改规格范围、不放宽断言 |
| 语义对照员 | Codex | 按 `semantic-parity` 做分路径差分 | `validation/` 用例与证据 | 不改实现代码 |
| 代码评审员 | Codex | 按 `code-review` 对照规格与规范独立评审，只报告 | 评审报告 | 不修代码 |
| 验收官 | Claude | 跑 `python3 scripts/check.py` 与本机集成专项 | `evidence.md` | 不修代码 |

Codex 读 `AGENTS.md`（与 `CLAUDE.md` 内容一致，同样指向 `.agents/skills/`），受同一套项目规范约束。

## 3. 编排与决策门

一个 Run，一棵任务 DAG：`run-create` 建目标，`task-create --deps` 串依赖，`worker-start --worktree new-child --name <角色>-<切片>` 派发。同一时刻两个 worker 不写同一个文件。合并由协调者顺序执行，合并后重跑公共检查。

三道门：

1. **范围门（owner 拍板）。** 产品简报与范围类评审包完成后，协调者按「必须你定」和「已代批」两栏呈现。owner 确认前者之后，才创建导入切片任务。
2. **语义门（协调者 + 语义对照员）。** 改动涉及表达式、聚合、类型、SQL 规划或后端下推时，分路径差分必须全绿，或差异逐条记录为已知限制，否则不进代码评审。
3. **合并门（协调者）。** 代码评审无 important 级问题、验收官 `check.py` 通过、evidence 写的是实际命令与结果，三者齐备才合并到 main，并把规格状态从 `draft` 改为 `implemented`。发布、外部写操作、远端部署仍单独授权。

实现类决策（059 的 E1—E24 等）由协调者按项目规范代批，逐项记录编号、选择、理由、依据的规范条目，标注"协调者代批，owner 可推翻"。owner 推翻后派发修改任务。

通信：worker 遇业务歧义用 `ask` 问协调者；属范围类的由协调者转给 owner，worker 不直接打扰 owner。worker 以 `worker_done` 回报，失败的报告不算完成。worker 不自行合并、不自行改规格状态。

## 4. 第一轮任务

```
A0 基线门禁 ──┐
              ├─→ B 范围门（owner）─→ A4 决策落地 ─→ C1 规格 ─→ C2 实现 ─┬─→ C3 语义对照 ─┐
A1 评审包 ────┤                                                      └─→ C4 代码评审 ─┴─→ C5 验收 ─→ 合并
A2 1.1 调研 ──┘
```

| 任务 | 角色 | 内容 |
|---|---|---|
| A0 | 验收官 | 在干净 worktree 跑一次 `python3 scripts/check.py`，确认 main 当前为绿，并记录构建耗时与磁盘占用 |
| A1 | 产品/规格评审官 | 读 058—063 的 spec.md、evidence.md 与 `docs/decisions/001—005`，为范围类 45 项出评审包。每项四栏：推荐、影响、反对意见、不改会怎样；另标出会改变 M10 导入范围的项，以及若改推荐会触及的 crate 与测试 |
| A2 | 互操作研究员 | 哪些 Spark 版本接受 `1.1`；Databricks 托管版公开文档对 `1.1` 的语义说明；Apache Ossie 有无可执行引擎；取得参考的成本（构建、运行、差分用例规模） |
| B | owner | 协调者把 A1 与 A2 合成一页：必须 owner 定的项，加上研究结论对导入范围的影响 |
| A4 | 规格架构师 | 按 owner 结论更新各切片决策表与状态，代批项留痕，写 `docs/decisions/006-*.md`。状态从 `draft` 改为 `implemented` 时逐个核对 evidence，缺一项则保持 `draft` 并列出缺口 |
| C1 | 规格架构师 | 导入切片的 spec.md、plan.md、spec.toml、tasks.md，含测试接缝 |
| C2 | 实现工程师 | 失败测试 → 最小实现 |
| C3 | 语义对照员 | 分路径差分 |
| C4 | 代码评审员 | 独立评审 |
| C5 | 验收官 | `check.py`、集成专项、evidence |

导入范围由 B 决定：若 `1.1` 拿得到可执行参考，导入覆盖 `1.1`；否则只覆盖 `0.1`，并且必须明确 `unverified` 能否经人工复核后导入。这是产品规则，不是实现细节。

## 5. 技能嵌入

| 技能 | 使用者 | 调整 |
|---|---|---|
| `grilling` | 协调者，在 B 阶段 | 只用于改变 M10 范围或难以回退的项，其余批量确认 |
| `research` | A2 互操作研究员 | worker 本身就是研究 agent，不嵌套 |
| `code-review` | C4 代码评审员（Codex） | 显式传 `specs/064` 路径；不支持并行子代理时顺序跑两轴 |
| `tdd` | C2 实现工程师 | 接缝由 C1 规格写进 plan.md；只用 SKILL.md 与 tests.md |

这些技能装在 `~/.claude/skills/`，是 Claude Code 的用户级技能。Codex worker 没有 Skill 工具，由任务 spec 写明绝对路径让它读取。首轮不把第三方技能内容复制进仓库 `.agents/skills/`。

按需使用、不进首轮：`to-questionnaire`（借文档格式写评审包）、`documentation-and-adrs`（借"何时写 ADR、必须写备选方案"）、`source-driven-development`、`diagnosing-bugs`、`writing-for-agents`。

不引入：`setup-matt-pocock-skills` 及其依赖的 `to-spec` / `to-tickets` / `triage` / `implement-spec` / `wayfinder` / `implement`（仓库已有 `specs/` 与 `check_specs.py` 构成的工单体系）、`git-guardrails-claude-code`（只覆盖 Claude Code，且改变 `harness.md` 记录的姿态）、`prototype`（产 HTML，不适配）、`rust-best-practices`（通用手册，仓库 `rust.md` 更严）。

## 6. 工作区、并发与风险

每个 worker 一个 `new-child` worktree，名为 `<角色>-<切片>`，写入归属在任务 spec 中写死。

并发上限：A 阶段 3 个 worker 并行；C 阶段 C3 与 C4 并行。任何时刻最多 1 个 worker 跑完整 `check.py`；实现工程师可同时 2 个跑专项测试。首次构建 DataFusion 的磁盘与 CPU 开销由 A0 给出实测数字，再定实现阶段上限。

worker 退出或状态不明时按 Orca 恢复流程处理，不盲目重试，不把"没消息"当成"已完成"。

| 风险 | 对策 |
|---|---|
| 清账推翻已实现代码 | 评审包标出改推荐会触及的 crate 与测试，owner 看到返工成本再拍板 |
| `1.1` 参考拿不到 | B 之前不创建 C 阶段任务；备选是只导入 `0.1` |
| 规格状态被批量改 | A4 逐个核对 evidence，缺项保持 `draft` |
| token 开销 | A 阶段 3 个 worker，之后每切片约 5 个；任务 spec 自包含但不复制历史文档 |

## 7. 启动

1. 协调者建 Run 与 A0、A1、A2 三个任务并派发。
2. A0 完成后，协调者把基线结果与 A1、A2 的汇总交给 owner。
3. B 阶段 owner 拍板后，才进入 A4 与 C 阶段。

## 8. 未决事项

- `1.1` 是否存在可执行的参考引擎：A2 的产出决定导入范围。
- `unverified` 能否经人工复核后导入：B 阶段由 owner 决定。
- 本文是否提交 git：由 owner 决定。
