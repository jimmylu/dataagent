> **入库说明（2026-12-26 由协调流程添加，非原始报告内容；状态与勘误行于 2026-12-27 按 PR 评审意见更新）**
> - 入库日期：2026-12-26
> - 来源：worker `task_2d6db0ef45db` 的只读排查（未改代码、未提交、未推送、未开 PR）
> - 基线提交：`5412fa8`
> - 状态：结论已由项目经理裁决；第一批与第二批修复已由 PR #20 合入 main（`03f9bf3`）；§6 待查第 2、3 条（多余 DELETE 的来源、按键串扰机制）已由后续报告 `/tmp/bot7/builder-delete-report.md` 结案（构造复现确证，直接证据 `/tmp/bot7/impl2/probe_keys.log`）。
> - 报告描述的是 `5412fa8` 的代码状态（`vite.config.ts` 无 `maxWorkers`、`testTimeout` 15s、`setup.ts` 无 `asyncUtilTimeout`）；PR #20 之后这些已变（`maxWorkers: 2`、`testTimeout` 30s、`asyncUtilTimeout` 3000、`afterEach` 排空在途 user-event）。
> - 已知勘误（原始报告正文保留不改，以保持逐字节可追溯）：§0 与 §2.2 的「24 个不同用例」、§2.3 的「B 组 21 个」与原始日志和 §2.3 表格不符——8 轮共 89 次失败事件，去重后 23 个唯一用例（A 组 3 + B 组 20）。
> - 「多余 DELETE 不是产品缺陷」是归因结论，不是产品保证：它只解释这次观察到的多余 DELETE 从哪来，未回答「真实用户快速双击或慢网络下两次提交重叠时产品会不会重复保存」。把它变成机器可检的是 PR #20 收紧后的断言（成功 PUT 数 === 1 且 DELETE 数 === 成功 PUT 数）——若产品真有多余保存，该断言会失败。
> - 原始产物：`/tmp/bot7/`（易失，未随仓库保存）

# web 单测非确定性失败排查报告（item 42，只读定位）

调查人：worker `task_2d6db0ef45db`（Orca session `4e1ad6b0-3622-45d1-b653-92a86571d03a`）
调查时间：2026-12-26 18:05–18:35（Asia/Shanghai）
性质：**只读**。未修改仓库任何被跟踪文件，未提交、未推送、未开 PR，未触碰 item 23 第一批 PR 所在分支或工作区。
唯一的写操作：在 `web/` 下执行 `pnpm install --frozen-lockfile`（产物 `web/node_modules/`，被 `web/.gitignore:1` 与根 `.gitignore` 忽略），以及把日志与本报告写到 `/tmp/bot7/`。

---

## 0. 结论摘要

- **不存在确定性失败。** 8 轮默认并行运行共出现 24 个不同的失败用例；所有失败用例在串行（`--no-file-parallelism`）与限并发（`--maxWorkers=4`）下**全部通过（437/437）**。
- **根因单一：vitest 默认的文件级并行给 45 个测试文件各起一个隔离 worker（本机 16 vCPU），套件自身把机器压到 load ≈150；CPU 饥饿击穿了时间预算与异步时序假设。**
- 平台工程的 12 → 4 完全复现：同一提交上 8 轮失败数是 8 / 7 / 5 / 16 / 16 / 7 / 13 / 17。
- 门禁不可信的直接原因：CI `web` 作业跑的是 `pnpm test`（= `vitest run`，默认并行度），GitHub `ubuntu-24.04` 只有 4 vCPU，并行度相对核数更悬殊，失败数只会更不稳定。

---

## 1. 基线

### 1.1 分支与提交（事实）

| 项 | 值 |
|---|---|
| 工作区 | `/Users/jimmylu/orca/workspaces/data_agent/cutlassfish` |
| 当前分支 | `jimmylu/fix-web-unit-test` |
| HEAD | `5412fa8a21b80c8a9f6cdfb4dc4ed93bbbd2f6eb`（Merge pull request #7 from jimmylu/jimmylu/repo-merge-p2） |
| `origin/main` | `5412fa8a21b80c8a9f6cdfb4dc4ed93bbbd2f6eb`（与 HEAD 相同） |
| 分支相对 `origin/main` | **完全一致，无本地提交**：`git rev-list --left-right --count origin/main...jimmylu/fix-web-unit-test` → `0	0`；`git log --oneline origin/main..jimmylu/fix-web-unit-test` → 空 |
| 工作区是否干净 | 干净：`git status --porcelain` → 空（调查开始与结束都为空） |
| 该分支上是否已有 `web/` 改动 | **没有**：`git diff --stat origin/main HEAD -- web/` → 空。最后触及 `web/` 的提交是 `e5a5117`、`fc9de75`、`9061ec0`，都在 `origin/main` 历史上，不属于本分支 |
| 是否已推送 | 本地**没有** `origin/jimmylu/fix-web-unit-test` 远端跟踪引用（`git for-each-ref refs/remotes` 中不存在）。`git ls-remote --heads origin` 在本环境挂起（无网络/无凭据），已中断 → **远端是否已推送：待查** |
| 是否对应某个 PR | 本地无法判定（无网络、未查 GitHub API）→ **待查** |
| 归属 | 按协调人说明，该分支不是为本任务新建的，疑为平台工程 item 23 第一批 CI 修复所留。我全程只读，未在其上提交/变基/推送，也未改动其工作区文件 |

### 1.2 item 23 第一批对应的提交（事实 + 推断）

- 事实：分支 `jimmylu/ci-gate-semantic-dimension` 领先 `origin/main` 一个提交 `1286cb2 ci: 修复 web-only 跳过 e2e 与 .python-version 漏过滤，新增 semantic 维度与耗时采集`，工作区 `/Users/jimmylu/orca/workspaces/data_agent/mola`。
- 事实：`git show --stat 1286cb2` 只改 `.github/workflows/ci.yml` 与 `docs/engineering/harness.md`。
- 事实：`git diff 5412fa8 1286cb2 -- web/` → **空**，`web/` 在两个提交上逐字节相同。
- 事实：`1286cb2` 的 diff **没有改 `web` 作业的步骤**，仍是 `pnpm install --frozen-lockfile` → `pnpm lint` → `pnpm build` → `pnpm test`。
- 推断：`1286cb2` 就是「item 23 第一批 CI 修复」（标题与协调人描述吻合）。因此平台工程在那个提交上跑 web 单测，被测代码与我在 `5412fa8` 上跑的**完全相同**，用 `5412fa8` 作基线等价。
- 另注（事实）：分支 `jimmylu/item23-ignore-registry-determinism` 存在于 `5412fa8`（工作区 `.../brill`），无本地提交。

### 1.3 web 单测怎么跑（事实）

- 命令：`web/package.json:11` → `"test": "vitest run"`；本地与 CI 一致。
- 配置 `web/vite.config.ts:38-47` 的 `test` 块：`environment: 'jsdom'`、`globals: true`、`setupFiles: ['./src/test/setup.ts']`、`include: ['src/**/*.{test,spec}.{ts,tsx}']`、`css: false`、`restoreMocks: true`、`testTimeout: 15_000`。
- **没有** `pool` / `maxWorkers` / `minWorkers` / `isolate` / `fileParallelism` / `sequence` / `hookTimeout` / `retry` 任何一项配置 → 全部取 vitest 默认值。
- 规模：45 个测试文件、437 个用例。
- setup：`web/src/test/setup.ts` 只做 `beforeEach`（`matchMedia` 桩、`localStorage.clear()`、重置 `useUiStore`、`scrollTo`/`scrollIntoView`/`ResizeObserver` 桩）与 `afterEach`（`cleanup()`、`vi.unstubAllGlobals()`）。
- **全仓库没有任何 `configure({ asyncUtilTimeout })`**（`rg -n 'asyncUtilTimeout|configure\(' web/src` → 无命中），所以 testing-library 的 `findBy*` / `waitFor` 仍用默认 **1000ms**。
- CI web 作业（`.github/workflows/ci.yml` 的 `web` job）：`runs-on: ubuntu-24.04`、`timeout-minutes: 15`、`defaults.run.working-directory: web`；`pnpm/action-setup` v9；`actions/setup-node` node 22 + pnpm cache（`cache-dependency-path: web/pnpm-lock.yaml`）；步骤 `pnpm install --frozen-lockfile`、`pnpm lint`、`pnpm build`、`pnpm test`；触发由 `changes` 作业按 `^web/` 过滤。
- 依赖安装（本次实际执行）：`cd web && pnpm install --frozen-lockfile`（pnpm 9.11.0，node v22.22.3）。关键版本：vitest 5.1.2、vite 8.4.6、jsdom 31.3.0、react/react-dom 19.3.1、`@testing-library/react` 16.3.3、`@testing-library/dom` 10.4.2、`@testing-library/user-event` 14.6.15。`web/node_modules/` 被忽略，`git status` 保持干净。

### 1.4 机器环境（事实）

- `sysctl -n hw.ncpu` → **16**。
- 调查期间 1 分钟 load average 在 **5.6 ~ 152** 之间大幅波动（同一仓库有 20 个 worktree、多个 agent 同时在跑）。
- 关键观测：**run7 开始时 load 只有 5.60（机器几乎空闲），跑完变成 152.08** —— 是套件自身把机器压满的，不是外部负载。

---

## 2. 复现与每轮失败清单

### 2.1 复现命令（HEAD = `5412fa8`，工作区 cutlassfish）

```sh
cd web && pnpm install --frozen-lockfile      # 一次性
cd web && pnpm test                            # = vitest run，默认并行
# 原始输出：/tmp/bot7/run{1..8}.log；去 ANSI 后：/tmp/bot7/run{1..8}.txt
```

### 2.2 每轮结果（事实）

| 轮次 | 开始时刻 | 起始 1min load | 失败用例数 | 失败文件数 | Duration |
|---|---|---|---|---|---|
| run1 | 18:08:01 | 未单独记录（18:17 读到 105.07 / 124.22 / 86.55） | **8** | 5 | 81.80s |
| run2 | 18:09:38 | 同上区间 | **7** | 4 | 79.10s |
| run3 | 18:11:00 | 同上区间 | **5** | 4 | 74.96s |
| run4 | 18:12:17 | 同上区间 | **16** | 12 | 100.58s |
| run5 | 18:14:01 | 同上区间 | **16** | 13 | 100.08s |
| run6 | 18:15:44 | 同上区间 | **7** | 3 | 79.69s |
| run7 | 18:23:26 | **5.60（空闲）** | **13** | 9 | 83.61s |
| run8 | 18:24:51 | 152.08（run7 自己造成） | **17** | 14 | 89.64s |

8 轮合计：437 个用例中 **24 个不同用例至少失败过一次**；同一提交同一命令，失败数在 5 ~ 17 之间跳动。平台工程的 12 → 4 属同一现象。

vitest 每轮末尾自己打印的诊断行（事实，`/tmp/bot7/run1.txt` 等）：

```
Isolate  45 workers spawned · ~5.25s startup each (spawn + environment, per file)
```

各轮该行的 startup 分别是 5.23s / 5.25s / 5.49s / 6.73s；`--maxWorkers=4` 那轮降到 2.59s。

### 2.3 失败频次表（8 轮并行，事实）

**A 组：8 轮里每轮都失败（3 个）**

| 频次 | 用例 |
|---|---|
| 8/8 | `src/features/agents/__tests__/builder.test.tsx` > Agent 构建器：配置表单 > 知识库：增删业务词、关联关系、指标定义与取值字典后草稿随之更新 |
| 7/8 | `src/features/agents/__tests__/builder.test.tsx` > Agent 构建器：配置表单 > 可信资产：添加资产及其参数后草稿包含新增内容（run3 错误类型不同，见 §3.4） |
| 7/8 | `src/features/agents/__tests__/evaluations.test.tsx` > Agent 构建器：试用 > 试用：用该 agent 新建问数会话，并跳到问数页的该会话（run7 通过） |

**B 组：时有时不失败（21 个）**

| 频次 | 用例 |
|---|---|
| 6/8 | `src/features/chat/__tests__/modes.test.tsx` > 问数：模式切换 > Agent 会话默认 Chat 模式… |
| 6/8 | `src/features/chat/__tests__/composer.test.tsx` > 问数：提问输入 > Enter 发送问题，输入框清空 |
| 6/8 | `src/features/agents/__tests__/builder.test.tsx` > 保存前校验 > 必填项为空：保存被拦在本地，字段下显示原因，不发请求 |
| 5/8 | `src/features/governance/__tests__/policy.test.tsx` > 治理：策略 > 编辑行过滤与列掩码：添加、修改与移除后保存，组的规则更新 |
| 5/8 | `src/features/chat/__tests__/suggestions.test.tsx` > 问数：推荐问题 > 没有任何消息的新会话… |
| 5/8 | `src/features/chat/__tests__/markdown.test.tsx` > 问数：回答渲染 > Markdown 按格式显示… |
| 5/8 | `src/features/agents/__tests__/builder.test.tsx` > Agent 构建器：列表 > 列出每个 agent 的标识、名称… |
| 4/8 | `src/features/dashboards/__tests__/context.test.tsx` > 仪表盘：页面上下文 > 未打开仪表盘… |
| 3/8 | `src/features/sql/__tests__/sql.test.tsx` > SQL 工作区：编辑器 > 编写 SQL：按 SQL 语法高亮显示 |
| 3/8 | `src/features/governance/__tests__/policy.test.tsx` > 治理：策略 > 规则里的必填项为空… |
| 3/8 | `src/features/dashboards/__tests__/view.test.tsx` > 仪表盘：列表 > 列出标题、组件数与更新时间 |
| 3/8 | `src/features/code/__tests__/context.test.tsx` > Genie Code：页面上下文 > 问数页：选中会话后… |
| 3/8 | `src/features/chat/__tests__/messages.test.tsx` > 问数：消息区 > 文本在生成过程中增量显示… |
| 3/8 | `src/features/agents/__tests__/page-context.test.tsx` > 页面上下文与 Genie Code 的改动 > 发给 Genie Code 的上下文包含正在编辑的 agent 与草稿摘要 |
| 2/8 | `src/features/agents/__tests__/builder.test.tsx` > 保存前校验 > 表不存在：保存被拒绝… |
| 1/8 | `src/features/governance/__tests__/policy.test.tsx` > 治理：策略 > 校验失败：422 的错误显示到字段级… |
| 1/8 | `src/features/governance/__tests__/effect.test.tsx` > 治理：权限效果预览 > 选择用户与表… |
| 1/8 | `src/features/chat/__tests__/identity.test.tsx` > 问数：切换身份 > 选中会话时切换身份… |
| 1/8 | `src/features/agents/__tests__/builder.test.tsx` > 保存前校验 > 校验通过：修改名称并添加示例与基准题后保存… |
| 1/8 | `src/features/agents/__tests__/builder.test.tsx` > 保存前校验 > 服务端指出的错误：改过对应字段后随之消失… |

**C 组：「确定性失败」判定（事实）**

**没有确定性失败。** A 组的 3 个用例虽然几乎每轮都挂，但在 §2.4 的三组对照里全部通过；单独跑 `builder.test.tsx` 也连续两次 27/27 通过。它们是「在默认并行配置下必然失败」，不是「代码有必现缺陷」。

### 2.4 对照实验（事实，同一提交、同一依赖）

| 实验 | 命令 | 起始 load | 失败用例 | 失败文件 | Duration | 含义 |
|---|---|---|---|---|---|---|
| **B 串行** | `cd web && pnpm vitest run --no-file-parallelism` | 14.69 | **0 / 437** | 0 / 45 | 203.61s | 去掉文件级并行 → 全绿 |
| **C 限并发** | `cd web && pnpm vitest run --maxWorkers=4` | **85.64（机器很忙）** | **0 / 437** | 0 / 45 | 143.13s | 只把 worker 从 45 降到 4，机器再忙也全绿 |
| **D 放宽超时** | `cd web && pnpm vitest run --testTimeout=60000` | 24.78 | **1 / 437** | 1 / 45 | 77.21s | 只把 `testTimeout` 从 15s 提到 60s，并行度不变 → 失败从 13~17 掉到 1 |
| 单文件 | `cd web && pnpm vitest run src/features/agents/__tests__/builder.test.tsx` ×2 | 90.45 / 61.86 | **0 / 27** ×2 | 0 | 24.45s / 16.39s | 该文件在整轮里跑 65s（run1 报 `65049ms`），单独跑只要 16~24s |

日志：`/tmp/bot7/exp_serial.txt`、`/tmp/bot7/exp_maxworkers4.txt`、`/tmp/bot7/exp_timeout60.txt`、`/tmp/bot7/exp_builder_only_{1,2}.txt`。

实验 D 唯一剩下的失败是 `evaluations.test.tsx > 试用…`，错误 `TestingLibraryElementError: Unable to find role="button" and name "试用"` —— 正是唯一没被 `--testTimeout` 覆盖到的那一类（testing-library 的 1000ms `asyncUtilTimeout`）。

**这三组对照一起把根因钉死在并行度上**（不是外部负载、不是代码缺陷、不是随机性）。尤其注意实验 C：load 85 时限并发仍全绿，而 run7 在 load 5.6 的空闲机器上默认并行仍挂 13 个。

---

## 3. 根因分类、证据与定位

### 3.1 根因 1（主导）：文件级并行把 45 个隔离 worker 压在 16 核上，套件自造 CPU 饥饿

**事实**
- `web/vite.config.ts:38-47` 的 `test` 块没有 `pool` / `maxWorkers` / `fileParallelism` / `isolate` 任一配置。
- vitest 输出 `Isolate  45 workers spawned · ~5.25s startup each` —— 45 个文件各起一个隔离 worker，本机只有 16 vCPU。
- run7 起始 load 5.60，跑完 152.08（`sysctl -n vm.loadavg` 实测）。
- 时间差：同一个 `builder.test.tsx` 在整轮里跑 `65049ms`（run1），单独跑 `16390ms`。
- 实验 C（`--maxWorkers=4`，load 85）0 失败；实验 B（串行，load 14.69）0 失败；默认并行 8 轮 5~17 失败。

**推断**
- 45 个 jsdom 环境 + 每文件 ~5s 的 spawn/environment 启动开销，使 CPU 相对需求超配约 3 倍（本机）；在 GitHub `ubuntu-24.04`（4 vCPU）上超配约 11 倍，因此 CI 上的失败只会比本地更不稳定。
- 饥饿本身不产生错误，它只是把 §3.2 / §3.3 的时间预算与时序假设打破。

**复现**：`cd web && pnpm test`（默认）对比 `cd web && pnpm vitest run --maxWorkers=4`。

### 3.2 根因 2：`testTimeout: 15_000` 与 testing-library 默认 1000ms `asyncUtilTimeout` 在饥饿下被击穿

这是**失败数量随负载跳动的直接机制**。

**(a) 15s `testTimeout` 被击穿**（`web/vite.config.ts:45`）

事实 —— 以下用例的失败信息是 `TestTimeoutError: Test timed out in 15000ms.`：

| 用例 | 位置 | 出现轮次 |
|---|---|---|
| 知识库：增删业务词、关联关系、指标定义与取值字典后草稿随之更新 | `src/features/agents/__tests__/builder.test.tsx:330` | 1,2,3,4,5,6,7,8 |
| 可信资产：添加资产及其参数后草稿包含新增内容 | `src/features/agents/__tests__/builder.test.tsx:378` | 1,2,4,5,6,8 |
| 校验通过：修改名称并添加示例与基准题后保存… | `src/features/agents/__tests__/builder.test.tsx`（保存前校验 describe） | 7 |
| 治理：策略 > 编辑行过滤与列掩码… | `src/features/governance/__tests__/policy.test.tsx` | 4,5,6,7,8 |
| 治理：策略 > 规则里的必填项为空… | `src/features/governance/__tests__/policy.test.tsx` | 2,4 |
| 治理：策略 > 校验失败：422 的错误显示到字段级… | `src/features/governance/__tests__/policy.test.tsx` | 7 |

输出片段（`/tmp/bot7/run1.txt:30-40`）：

```
 FAIL  src/features/agents/__tests__/builder.test.tsx > Agent 构建器：配置表单 > 知识库：增删业务词、关联关系、指标定义与取值字典后草稿随之更新
TestTimeoutError: Test timed out in 15000ms.
If this is a long-running test, pass a timeout value as the last argument or configure it globally with "testTimeout".
 ❯ src/features/agents/__tests__/builder.test.tsx:330:3
```

事实 —— `builder.test.tsx:330-374` 这一个用例里有 12 次 `user.type(...)`，逐字敲入字符总数超过 100 个；`userEvent` v14 每个按键都要 await 一次调度。

推断 —— 这类「逐字输入 + 防抖保存」的用例在饥饿下必然超过 15s。`web/vite.config.ts:44-45` 的注释本身就说「机器忙的时候远超默认的 5 秒」，但 15s 仍不够。实验 D（60s）把这一类全部消除。

**(b) testing-library 默认 1000ms `asyncUtilTimeout` 被击穿**

事实 —— 全仓库没有 `configure({ asyncUtilTimeout })`，所以 `findBy*` / `waitFor` 的默认等待上限是 1000ms，与 `testTimeout` 无关，`--testTimeout` 改不了它。

事实 —— 以下失败全部是 `TestingLibraryElementError: Unable to find …`，且都发生在**每个用例的第一次首屏等待**上（失败用例耗时 1.3~1.8s，正好是 1000ms 上限 + 渲染）：

| 失败信息 | 断言位置 | 出现轮次 |
|---|---|---|
| `Unable to find role="button" and name "销售会话"` | `src/features/chat/__tests__/composer.test.tsx:28`（`openSession`） | 1,3,4,5,7,8 |
| `Unable to find role="button" and name "销售会话"` | `src/features/chat/__tests__/modes.test.tsx:32`（`openSession`） | 1,3,4,5,7,8 |
| `Unable to find role="button" and name "各地区客户数"` | `src/features/chat/__tests__/markdown.test.tsx:61`（`openAnswer`） | 1,4,5,7,8 |
| `Unable to find role="button" and name "各地区客户数"` | `src/features/chat/__tests__/messages.test.tsx:35`（`openSession`） | 4,5,8 |
| `Unable to find role="button" and name "未命名会话"` | `src/features/chat/__tests__/suggestions.test.tsx:31`（`openSession`） | 2,4,5,7,8 |
| `Unable to find role="button" and name "销售会话"` | `src/features/code/__tests__/context.test.tsx:185` | 4,5,8 |
| `Unable to find role="button" and name "试用"` | `src/features/agents/__tests__/evaluations.test.tsx:47` | 1,2,3,4,5,6,8 |
| `Unable to find role="table" and name "已注册的 Agent"` | `src/features/agents/__tests__/builder.test.tsx:45` | 2,4,5,6,8 |
| `Unable to find role="list" and name "仪表盘"` | `src/features/dashboards/__tests__/context.test.tsx:55` | 4,5,7,8 |
| `Unable to find role="list" and name "仪表盘"` | `src/features/dashboards/__tests__/view.test.tsx:37` | 4,5,8 |
| `Unable to find role="textbox" and name "SQL 编辑器"` | `src/features/sql/__tests__/sql.test.tsx:17` | 4,5,8 |
| `Unable to find role="region" and name "用户"` | `src/features/governance/__tests__/effect.test.tsx:34` | 8 |
| `Unable to find an element with the text: 草稿` | `src/features/agents/__tests__/page-context.test.tsx:51` | 5,7,8 |
| `Unable to find an element with the text: 上一身份的回答` | `src/features/chat/__tests__/identity.test.tsx:52` | 7 |

输出片段（`/tmp/bot7/run1.txt:392-397`）：

```
 FAIL  src/features/chat/__tests__/composer.test.tsx > 问数：提问输入 > Enter 发送问题，输入框清空
TestingLibraryElementError: Unable to find role="button" and name "销售会话"

Ignored nodes: comments, script, style
```

输出片段（`/tmp/bot7/run1.txt:92-97`）：

```
 FAIL  src/features/agents/__tests__/evaluations.test.tsx > Agent 构建器：试用 > 试用：用该 agent 新建问数会话，并跳到问数页的该会话
TestingLibraryElementError: Unable to find role="button" and name "试用"
```

推断 —— 这些用例都是「挂载整个应用壳（路由 + React Query + 身份，`src/test/utils.tsx:29-35` 的 `renderApp`）→ 等首个列表/按钮出现」。首屏要跑一次完整挂载 + 若干 stub fetch + 路由匹配，饥饿下超过 1000ms 就直接判失败，**失败点与被测逻辑无关**。实验 D 里唯一剩下的失败正是这一类，说明它与 `testTimeout` 无关、只与并行度有关。

### 3.3 根因 3：若干断言在「动作效果是异步的」之后同步取值，饥饿下变成竞态

这一类失败**看起来像逻辑错误**（不是超时），但只在饥饿时出现，实验 B/C/D 里一次都没出现。

**(a) 异步校验后同步断言 `aria-invalid`**

事实（`/tmp/bot7/run1.txt:56-70`，run1/2/4/5/6/8）：

```
 FAIL  src/features/agents/__tests__/builder.test.tsx > Agent 构建器：保存前校验 > 必填项为空：保存被拦在本地，字段下显示原因，不发请求
Error: expect(element).toHaveAttribute("aria-invalid", "true") // element.getAttribute("aria-invalid") === "true"

Expected the element to have attribute:
  aria-invalid="true"
Received:
  aria-invalid="false"
 ❯ src/features/agents/__tests__/builder.test.tsx:424:18
    422|     await user.click(screen.getByRole('button', { name: '保存' }));
    423|
    424|     expect(name).toHaveAttribute('aria-invalid', 'true');
```

事实（run7 同一类、反方向）：

```
 FAIL  src/features/agents/__tests__/builder.test.tsx > Agent 构建器：保存前校验 > 服务端指出的错误：改过对应字段后随之消失，页面不再显示保存失败
Error: expect(element).toHaveAttribute("aria-invalid", "false") // element.getAttribute("aria-invalid") === "false"
```

事实（run7，`src/features/governance/__tests__/policy.test.tsx` 同型）：`Error: expect(element).toHaveAttribute("aria-invalid", "true")`。

代码事实：保存按钮 `src/features/agents/agent-detail.tsx:149` 是 `onClick={editor.save}`；`src/features/agents/use-agent-editor.ts:384-389` 里 `save()` 走 `void handleSubmit((valid) => { save.mutate(...) })()` —— **react-hook-form 的 `handleSubmit` 是异步的**（zodResolver 异步校验），校验结果与 `setError` 触发的重渲染都发生在 `await user.click(...)` 返回之后。

推断：`builder.test.tsx:424-428` 在 `await user.click(...)` 之后**同步**断言 `aria-invalid` / `toHaveAccessibleDescription` / `stub.count(...)`，没有 `waitFor`。机器空闲时 RHF 的校验在 `user.click` 的 act 窗口内 flush 完，所以通过；饥饿时落在窗口外，就读到旧值。这是**测试写法对异步副作用缺少等待**，不是产品缺陷。

**(b) 请求计数断言受防抖自动保存与在途 mutation 影响**

事实（run1、run6，`/tmp/bot7/run1.txt:73-90`）：

```
 FAIL  src/features/agents/__tests__/builder.test.tsx > Agent 构建器：保存前校验 > 表不存在：保存被拒绝，错误显示在表字段下；去掉该表后保存成功
AssertionError: expected 2 to be 1 // Object.is equality

- Expected
+ Received

- 1
+ 2

 ❯ src/features/agents/__tests__/builder.test.tsx:458:46
    458|     expect(stub.count(isDelete(DRAFT_PATH))).toBe(1);
```

相关代码事实：
- `src/features/agents/use-agent-editor.ts:22` → `export const AUTOSAVE_DELAY_MS = 400;`
- `src/features/agents/use-agent-editor.ts:282-304` → 400ms 防抖的 `putDraft`（`busy` 期间不触发）。
- `src/features/agents/use-agent-editor.ts:206-220` → `save.mutationFn` 里 `updateDefinition` 成功后 `await api.agentDefinitions.deleteDraft(id)`，**每次成功保存一次 DELETE**。
- `src/features/agents/use-agent-editor.ts:266-273` → `discard` mutation 也发 DELETE，但只有 `src/features/agents/agent-detail.tsx:232` 的对话框按钮触发，本用例没点。
- `src/test/api-stub.ts:110-137` → `installFetch` 每次调用新建 `requests` 数组并 `vi.stubGlobal('fetch', …)`；`web/src/test/setup.ts` 的 `afterEach` 只做 `cleanup()` + `vi.unstubAllGlobals()`。

推断（**待查，只读约束下无法进一步区分**）：观察到 2 次 `DELETE /api/v1/agent-definitions/sales/draft`，而用例里只有一次成功保存。候选机制：
1. 同一用例两次点击「保存」的 `handleSubmit` 异步校验在饥饿下乱序完成 —— 但这与同轮里 `findByText('表不存在：sales.missing')` 成功相矛盾，**可能性较低**；
2. 前一个用例（同一 describe 内的「必填项为空」）在 `cleanup()` 时仍有在途的 `save`/`discard` promise，其 `deleteDraft` 落到**本用例新装的 fetch 桩**上被记录 —— 这属于「测试间共享状态 + 执行顺序依赖」，与 §3.4 观察到的跨用例输入污染同源；
3. 400ms 防抖 `putDraft` 与 `save` 的 `busy` 判定交错，导致保存后又有一次草稿清理。

要区分需要给请求加时序日志（改测试文件），本次未做。

### 3.4 根因 4（重要发现，待查）：用例超时后，前一个用例的在途 `userEvent` 按键串扰到下一个用例

事实（run3，`/tmp/bot7/run3.txt:37` 与 `:180-197`）：

```
 FAIL  src/features/agents/__tests__/builder.test.tsx > Agent 构建器：配置表单 > 可信资产：添加资产及其参数后草稿包含新增内容
AssertionError: expected { Object (name, description, ...) } to deeply equal { name: 'recent_orders', …(3) }
...
- Expected
+ Received

@@ -1,8 +1,8 @@
  {
    "description": "最近几天的订单",
-   "name": "recent_orders",
+   "name": ".catergeocreynt_orders",
```

事实（同一轮、同一文件）：**前一个用例「知识库：增删业务词…」在 run3 里正是 `TestTimeoutError: Test timed out in 15000ms.`**，它里面有 `user.type(screen.getByRole('textbox', { name: '取值字典 2 的列' }), 'sales.products.category')`（`builder.test.tsx:350-354`）。

事实：本用例（`builder.test.tsx:378-397`）自己只敲入 `recent_orders` / `最近几天的订单` / `days` / `integer` / 一段 SQL，**任何位置都不含 `catergeo` 这几个字符**；而 `sales.products.category` 里含 `c`、`a`、`t`、`e`、`g`、`o`、`r`、`y`。

事实：失败发生在 `builder.test.tsx:395` 的 `waitFor(...)`，该用例在 run3 耗时 `12542ms`（`/tmp/bot7/run3.txt:20`），未超时但断言不过。

推断（**待查**）：`vitest` 在用例超时后不 await 该用例尚未完成的 promise 链就进入下一个用例；前一个用例的 `userEvent` 按键链仍在派发事件，落到下一个用例的输入框里，同时 `recent_orders` 自身的字符也被打乱（`Received` 里 `recent_orders` 的字符顺序与预期不同）。这属于**测试间共享状态 + 执行顺序依赖**，并且**只在前一个用例超时（即 §3.2 的饥饿）时才发生**。

要确证需要在 `cleanup()` 前后打断点或给 `userEvent` 加计数（改测试文件），本次未做。

### 3.5 根因归并表（每个失败用例 → 根因）

| 失败用例（简写） | 观测到的错误 | 归入根因 |
|---|---|---|
| builder > 配置表单 > 知识库：增删业务词… | `TestTimeoutError: Test timed out in 15000ms.`（8/8 轮） | 3.2(a) |
| builder > 配置表单 > 可信资产：添加资产… | `TestTimeoutError`（6 轮）/ 深度相等失败 + 输入串扰（run3） | 3.2(a) + 3.4 |
| evaluations > 试用：用该 agent 新建问数会话… | `Unable to find role="button" and name "试用"`（7/8 轮） | 3.2(b) |
| builder > 列表 > 列出每个 agent 的标识… | `Unable to find role="table" and name "已注册的 Agent"` | 3.2(b) |
| builder > 保存前校验 > 必填项为空… | `toHaveAttribute("aria-invalid","true")` 读到 `"false"` | 3.3(a) |
| builder > 保存前校验 > 服务端指出的错误… | `toHaveAttribute("aria-invalid","false")` 读到 `"true"` | 3.3(a) |
| builder > 保存前校验 > 表不存在… | `expected 2 to be 1`（DELETE 计数） | 3.3(b)，待查 |
| builder > 保存前校验 > 校验通过：修改名称… | `TestTimeoutError` | 3.2(a) |
| chat > composer > Enter 发送问题，输入框清空 | `Unable to find role="button" and name "销售会话"` | 3.2(b) |
| chat > modes > Agent 会话默认 Chat 模式… | 同上 | 3.2(b) |
| chat > markdown > Markdown 按格式显示… | `Unable to find role="button" and name "各地区客户数"` | 3.2(b) |
| chat > messages > 文本在生成过程中增量显示… | 同上 | 3.2(b) |
| chat > suggestions > 没有任何消息的新会话… | `Unable to find role="button" and name "未命名会话"` | 3.2(b) |
| chat > identity > 选中会话时切换身份… | `Unable to find an element with the text: 上一身份的回答` | 3.2(b) |
| code > context > 问数页：选中会话后… | `Unable to find role="button" and name "销售会话"` | 3.2(b) |
| dashboards > context > 未打开仪表盘… | `Unable to find role="list" and name "仪表盘"` | 3.2(b) |
| dashboards > view > 列出标题、组件数与更新时间 | 同上 | 3.2(b) |
| sql > 编写 SQL：按 SQL 语法高亮显示 | `Unable to find role="textbox" and name "SQL 编辑器"` | 3.2(b) |
| governance > policy > 编辑行过滤与列掩码… | `TestTimeoutError`（5 轮） | 3.2(a) |
| governance > policy > 规则里的必填项为空… | `TestTimeoutError`（2 轮）/ `aria-invalid`（1 轮） | 3.2(a) + 3.3(a) |
| governance > policy > 校验失败：422 的错误… | `TestTimeoutError` | 3.2(a) |
| governance > effect > 选择用户与表… | `Unable to find role="region" and name "用户"` | 3.2(b) |
| agents > page-context > 发给 Genie Code 的上下文… | `Unable to find an element with the text: 草稿` | 3.2(b) |

---

## 4. 已排除的方向（各一句话依据）

- **随机种子 / `Math.random` / `Date.now`**：全 `src/` 只有两处随机数，且都只用于生成消息 id（`src/features/chat/use-chat-turns.ts:11`、`src/features/code/use-code-turns.ts:13`），不参与任何断言；`randomUUID` 优先，jsdom 下根本不落到 `Math.random`。实验 B/C 全绿也说明与随机无关。
- **定时器与 fake timer**：`vi.useFakeTimers` 只出现在 `src/lib/sse/__tests__/client.test.ts:212,235`，该文件在 8 轮里从未失败；被测代码里的 `setTimeout` 只有 SSE 重连（`src/lib/sse/client.ts:252-262`）与草稿防抖（`src/features/agents/use-agent-editor.ts:286`），后者的影响已单列为 3.3(b)。
- **依赖网络或外部服务**：`src/test/api-stub.ts:110-137` 的 `installFetch` 把 `fetch` 整体 `vi.stubGlobal` 掉，未命中返回 404；`web/vite.config.ts` 的 `server.proxy` 只在 `vite dev` 生效，`vitest run` 不启服务器，测试不占端口、不连 `127.0.0.1:8000`。
- **环境变量 / 时区 / 区域**：`src/lib/format.ts:1` 用 `Intl.NumberFormat('zh-CN')`（显式 locale）；`src/lib/format.ts:13-21` 的 `formatDateTime` 用本地时区，但 `src/lib/__tests__/format.test.ts:14-15` 是「本地构造 → `toISOString()` → 本地格式化」的往返写法，`src/features/dashboards/__tests__/view.test.tsx:42` 也是拿同一个函数算期望值，因此与 TZ 无关；这两个文件在 8 轮里从未失败。`web/vite.config.ts` 只读 `GENIE_API_TARGET`，仅用于 dev proxy。
- **localStorage / 主题等全局状态**：`web/src/test/setup.ts:35-37` 的 `beforeEach` 每例都 `window.localStorage.clear()` 并重置 `useUiStore`；`src/lib/__tests__/theme.test.ts` 与 `src/lib/__tests__/hotkeys.test.ts` 在 8 轮里从未失败。
- **模块级单例 / 全局 mock 泄漏**：`web/vite.config.ts:42` 设 `restoreMocks: true`，`web/src/test/setup.ts:52-55` 的 `afterEach` 做 `cleanup()` + `vi.unstubAllGlobals()`；身份 store 在每个 describe 的 `beforeEach` 里 `useIdentityStore.setState({ userId: 'alice' })` 显式重置。8 轮里 `src/lib/api/__tests__/*`、`src/lib/sse/__tests__/client.test.ts`、`src/app/__tests__/*` 从未失败，说明不存在普遍的 mock 泄漏。
- **测试文件间的执行顺序依赖（独立于超时）**：vitest 未配 `sequence.shuffle`，文件顺序固定；实验 B（串行、顺序不变）全绿，说明顺序本身不是原因。**但** §3.4 观察到「前一个用例超时 → 在途按键串扰下一个用例」，这是「顺序 × 超时」的组合，已单列。
- **并发资源竞争（worker 线程 / 并行池）**：这是**唯一被证实**的方向，但它不是「竞争同一资源」，而是「并行度过高导致 CPU 饥饿」——实验 C 把 worker 限到 4 即全绿。

---

## 5. 修复方向建议（**不实施**）

### 5.1 优先级 P0：限制 vitest 并行度（治本，改动最小）

- **做法**：在 `web/vite.config.ts` 的 `test` 块加 `maxWorkers`（或 `poolOptions`）把并发 worker 数显式钉住。实测 `--maxWorkers=4` 在 load 85 的机器上 437/437 全绿、耗时 143s（比默认并行的 75~100s 慢约 1.5 倍，比串行 204s 快）。也可以考虑 `isolate: false`（vitest 自己提示「at least ~10.49s faster with isolate: false」），但要先确认各测试文件不依赖模块级隔离，风险更高。
- **影响面**：只改 `web/vite.config.ts` 一处；不动任何测试文件、不动产品代码、不动 CI 作业定义。
- **风险**：① 单轮耗时上升（4 worker 约 143s vs 现在 75~100s），需确认仍在 CI `web` 作业的 `timeout-minutes: 15` 之内（`pnpm install` + `pnpm lint` + `pnpm build` + `pnpm test` 合计）；② 在 GitHub 4 vCPU runner 上 4 worker 的绝对耗时会更长，可能需要 2~3 worker；③ 掩盖问题的能力有限——它治的是饥饿，不是 §3.3/§3.4 的写法缺陷。
- **是否需要 owner 批准**：**需要**。改 `web/vite.config.ts` 属于 `web/` 目录改动，会触发 CI `web` 作业；且 `maxWorkers` 的取值需要在 CI（4 vCPU）与本地（16 vCPU）之间取平衡，属于门禁口径调整，应由 web/平台 owner 拍板。

### 5.2 优先级 P1：把时间预算从「墙钟秒数」改成「与机器速度无关」

- **做法**：① 调高 `web/vite.config.ts:45` 的 `testTimeout`（实验 D 证明 60s 能消掉全部 `TestTimeoutError`）；② 在 `web/src/test/setup.ts` 里加 `configure({ asyncUtilTimeout })`（testing-library 默认 1000ms 在饥饿下必然被击穿，这是实验 D 唯一没消掉的那一类）；③ 更彻底的做法是把 `builder.test.tsx` 里逐字输入的用例改成 `userEvent.setup({ delay: null })` 或直接 `fireEvent.change`，去掉每个按键的调度等待。
- **影响面**：`web/vite.config.ts`、`web/src/test/setup.ts`，以及（若做第 ③ 点）`src/features/agents/__tests__/builder.test.tsx` 等逐字输入用例。
- **风险**：① 单纯调大超时会把「真挂住」变成「慢失败」，单轮最长耗时变长，CI 15 分钟预算更紧；② `delay: null` 会改变 `userEvent` 的行为语义（不再逐字派发），可能掩盖真实的受控输入缺陷；③ `asyncUtilTimeout` 调大后，断言失败时的报错会来得更晚，调试体验变差。
- **是否需要 owner 批准**：**需要**（改门禁时间预算 + 改测试写法）。

### 5.3 优先级 P1：给异步副作用补等待（§3.3）

- **做法**：`src/features/agents/__tests__/builder.test.tsx:424-428`（以及 `governance/policy.test.tsx` 同型断言）把 `await user.click(保存)` 之后的同步 `expect(...)` 包进 `await waitFor(...)` / `findBy*`；`builder.test.tsx:458` 的 `stub.count(isDelete(DRAFT_PATH))` 断言需要先定位多出来的那次 DELETE（见 §6 待查），再决定是补等待还是修产品逻辑。
- **影响面**：若干测试文件中的断言写法；不改产品代码（除非 §6 查明多出的 DELETE 是产品缺陷）。
- **风险**：补 `waitFor` 会让这些断言从「立刻判定」变成「轮询判定」，如果产品确实有竞态，`waitFor` 会把它掩盖成偶发通过；因此建议同时把断言收紧（例如同时断言「最终只有一次 DELETE」并记录时序）。
- **是否需要 owner 批准**：**需要**（改测试语义，且 §3.3(b) 可能触及产品行为，需要 web owner 判断是测试问题还是产品问题）。

### 5.4 优先级 P2：阻断「用例超时后在途事件串扰下一个用例」（§3.4）

- **做法**：候选方案：① 在 `web/src/test/setup.ts` 的 `afterEach` 里显式等待在途 promise 落定（并对未完成的 `userEvent` 实例做取消/断言无残留）；② 让 `builder.test.tsx` 里逐字输入的用例不再超时（配合 5.1/5.2），从源头消除「超时后继续派发」；③ 缩短单个用例的输入量（例如一次 `user.type` 拆成 `fireEvent.change` + 一次 `user.click`）。
- **影响面**：`web/src/test/setup.ts` 与 `src/features/agents/__tests__/builder.test.tsx`。
- **风险**：`afterEach` 里加等待会拉长每个用例的间隔；vitest 不提供「取消在途 userEvent」的官方 API，方案 ① 可能只能做成「断言无残留」而非真正取消。
- **是否需要 owner 批准**：**需要**（改全局 setup，影响全部 45 个测试文件）。

### 5.5 优先级 P2（可选，治理层面）：让门禁结果可信

- **做法**：在 `web` 作业里先跑一遍「限并发全量」（作为门禁），或临时加 `vitest run --retry=2` 观察失败是否收敛到 0；**不建议**长期靠 retry 掩盖，因为它会把 §3.3/§3.4 的真实竞态一起吞掉。
- **影响面**：`.github/workflows/ci.yml` 的 `web` 作业 —— 这与 item 23 第一批 PR 改的是同一个文件，**存在冲突风险，必须等那个 PR 合入后再动，或由 owner 决定合并顺序**。
- **风险**：与 item 23 第一批的 ci.yml 改动冲突；retry 会降低门禁对真实缺陷的敏感度。
- **是否需要 owner 批准**：**必须**（改 CI 门禁口径，且与在途 PR 同文件）。

---

## 6. 待查清单（本次未继续跑实验）

1. **`jimmylu/fix-web-unit-test` 是否已推送到远端、是否对应某个 PR**：`git ls-remote` 在本环境挂起（无网络/无凭据），只确认了本地无远端跟踪引用。
2. **§3.3(b) 多出来的那次 `DELETE /api/v1/agent-definitions/sales/draft` 来自哪里**：三个候选机制无法在只读约束下区分，需要给 `src/test/api-stub.ts` 或用例加请求时序日志后复现。
3. **§3.4 的按键串扰是否确为「前一个用例超时后在途 `userEvent` 继续派发」**：需要给 `userEvent` 加计数或日志验证；本次只有 `Received: ".catergeocreynt_orders"` 这一条间接证据。
4. **`--maxWorkers` 的合适取值**：只在本地 16 vCPU 上验证了 4；GitHub `ubuntu-24.04`（4 vCPU）上需要 2 还是 3 未验证，且需确认 `pnpm install` + `lint` + `build` + `test` 合计仍在 `timeout-minutes: 15` 之内。
5. **`isolate: false` 是否安全**：vitest 提示可省 ~10s，但未验证 45 个文件在共享 worker 下是否互相污染。
6. **CI 上 `web` 作业的实际失败率**：本次全部在本地复现，未查 GitHub Actions 历史运行记录（无网络）。

---

## 7. 产物清单（`/tmp/bot7/`）

| 文件 | 内容 |
|---|---|
| `run1.log` … `run8.log` | 8 轮 `pnpm test` 的**原始**输出（含 ANSI） |
| `run1.txt` … `run8.txt` | 同上去 ANSI，便于 grep |
| `exp_serial.log` / `.txt` | `--no-file-parallelism`（0 失败） |
| `exp_maxworkers4.log` / `.txt` | `--maxWorkers=4`（0 失败） |
| `exp_timeout60.log` / `.txt` | `--testTimeout=60000`（1 失败） |
| `exp_builder_only_1.log` / `_2.log`（及 `.txt`） | 单跑 `builder.test.tsx`（27/27 通过 ×2） |
| `web-flake-report.md` | 本报告 |

（`/tmp/bot7/note1.md`、`note2.md` 不是本次调查产物。）
