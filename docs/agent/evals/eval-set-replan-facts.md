# 60 题评测集按后端合同重排：依据报告（只读调研）

- 调研基线：`origin/main` `5412fa8`（`Merge pull request #7 from jimmylu/jimmylu/repo-merge-p2`），工作树 `/Users/jimmylu/orca/workspaces/data_agent/eval-set-replan`，分支 `jimmylu/eval-set-replan`，调研时工作树干净。
- 方法：只读。读代码/文档/数据文件；对演示库做只读 SELECT（见 §2.3）；未改代码、未提交、未推送、未开 PR、未改远端与标签。本文件是工作区里**未跟踪**的 markdown。
- 标记约定：**事实**＝在仓库里直接读到或只读查询得到；**推断**＝由事实推导，未经运行验证；**未验证**＝需要真正跑代码/跑评测才能确认（汇总在 §7）。
- 输入：群内其他角色结论一律当作待复核输入，本文逐条在仓库里核对；`/tmp/data-arch-contract-facts.md`（数据架构师跨层合同事实报告，249 行）作为线索阅读，结论以本文自行核对为准。

---

## 0. 结论摘要

1. **事实：60 题评测集在仓库里不存在。** 全仓（含 11 个工作树的未跟踪文件、`/tmp`、附件目录）只有两处文档提到「60 题评测」，都没有对应题集（§1）。
2. **事实：现存最接近的评测种子是 `agents/sales/agent.yaml` 的 8 条 `benchmarks`、3 条 `example_sql`、1 条 `trusted_assets`**；格式只有「题面 + 期望 SQL」，没有分层标签、没有涉及表、没有期望结果（§1.3、§2）。
3. **事实：11 条 SQL 一条都过不了后端消费查询合同**，且拒绝点不止 JOIN：裸聚合、SELECT 里的 `date_trunc`、`GROUP BY 1`、`ORDER BY 1`、`FILTER`、`NOT EXISTS`、`current_date`/`INTERVAL`、无别名度量输出各自独立被拒（§3.2）。
4. **事实：执行面比编译面更窄。** 除「catalog 恰好一张表」「`scans == 1`」外，还有三项此前未被点名：结果列类型只允许 int64/decimal/date（字符串维度无法输出）、物理列类型只接受 bigint/datetime(6)/date/decimal（demo 的 DOUBLE 与 VARCHAR 都不在内）、登记来源路径只接受 bigint 列且临时 SQL 必须与登记计划完全一致（§3.3）。
5. **事实：动态许可只覆盖「单表 + 普通聚合 + 过滤 + 排序 + LIMIT」**；维度-only 查询、排名窗口、同比环比/滚动/月初至今、定义层 `UPPER/LOWER`、源级投影与源级 JOIN 都被 `supports_dynamic` 拒（§3.3）。
6. **事实：定义层 `source` 的一次等值 JOIN 能编译，但今天不可执行**：`emit_doris_for_table` 要求 `sources` 恰好一个且逻辑名匹配，执行面要求 catalog 恰好一张表（§3.3）。因此 B 级题今天「编译得过、执行不了」。
7. **推断：按现状 60 题里能走后端合同的题数不足以支撑「准确率 ≥90%」门槛**——种子 11 条按原文 A=0，重钉后 A=1（§4、§6.4）。
8. **事实：口径依据依赖点共 30 余处**，覆盖题集、期望、提示词、工具、runner、判定、服务层、动作层、前端、测试、文档与 openspec（§5）。
9. **事实：平台侧唯一的历史准确率数据点是 8 题通过 7 题（2026-12-24，平台 DuckDB 路径）**，按 `docs/PROJECT.md:31` 不计入试点验收（§1.4）。
10. **未验证：编译器对 11 条 SQL 的实际错误码、定义层 JOIN 模型能否编译、后端对 demo 三表的实际拒绝、Decimal 重钉后的期望数值**——本次未运行任何 Rust 代码（§7）。

---

## 1. 60 题评测集盘点

### 1.1 结论（事实）

**仓库内不存在 60 题评测集，也不存在任何独立于 `agent.yaml` 的评测集文件。**

核对范围与证据：

| 核对对象 | 命令/范围 | 结果 |
|---|---|---|
| 本工作树全文件 | `grep -rIn --exclude-dir=.git -E "评测集|评测题|题库|60 ?题|60题"` | 只命中 `docs/PROJECT.md:31`、`docs/decisions/007-process-and-mode-boundaries.md:66` |
| 本工作树文件名 | `find . -type f \| grep -iE "eval"` | 只有 `src/genie/evals/{__init__,runner,service}.py`、`tests/test_evals.py`、`web/src/features/agents/{evaluations.tsx,__tests__/evaluations.test.tsx}`、`docs/agent/research/*genie-evaluation.md` |
| 11 个工作树的未跟踪文件 | 对 `data_agent/` 下每个工作树 `git status --porcelain -uall` | 只有 5 个未跟踪文档（`bobtail/docs/agent/architecture/architecture-draft.md`、`cardinalfish/.../rust-backend-boundary-audit.md`、`agent-boundary-audit/.../agent-boundary-audit.md`、`sec-authz-audit/docs/agent/security/*.md`），无评测集 |
| `/tmp` 下 md/json/yaml/csv | `grep -rIl -E "60 ?题|评测集|eval.?set"` | 只命中 5 份群内报告/角色文档，无题集数据 |
| 附件与暂存目录 | `ls` Orca 附件目录、`chat-scratch/1d60c920…` | 附件目录只有会话 UUID 子目录；暂存目录为空 |

`docs/PROJECT.md:31` 原文：「**问数结果只作演示**：不作为产品口径，**不计入 60 题评测与试点验收**。」`docs/decisions/007-process-and-mode-boundaries.md:66` 同述。团队计划里 60 题是评测与质量工程师的待交付物（`/Users/jimmylu/.orca/bots/bot-5/memory/data-agent-team-plan.md:32`「G6 准确率工程（并行）：60 题评测集 + DuckDB 语义回归 + LLM judge」；`:41`「试点门槛：60 题准确率 ≥90%…」）——**推断**：60 题集尚未产出，因此任务 1 的「逐题清单」与任务 4 的「逐题分级」无法对 60 题执行；本文对现存 11 条种子做逐条清单与分级，并给出 60 题清单应含字段（§1.3）与分级判据（§4.1），题集补齐后可直接套用。

### 1.2 现存评测种子清单（题号一行一条，事实）

编号约定：`B1—B8`＝`benchmarks`（期望 SQL）；`E1—E3`＝`example_sql`（示例）；`T1`＝`trusted_assets`。位置均为 `agents/sales/agent.yaml`。

| 题号 | 位置 | 题面 | 期望 SQL 要点 | 涉及表 | 现有分层 |
|---|---|---|---|---|---|
| B1 | `agents/sales/agent.yaml:70-77` | 上月华东的净销售额是多少 | `SUM(o.amount - o.discount)`；`orders JOIN customers`；`region='east'`；`date_trunc('month', current_date - INTERVAL 1 MONTH)` 区间 | sales.orders, sales.customers | 无 |
| B2 | `agents/sales/agent.yaml:78-83` | 各地区的订单数 | `c.region, COUNT(*)`；`orders JOIN customers`；`GROUP BY c.region` | sales.orders, sales.customers | 无 |
| B3 | `agents/sales/agent.yaml:84-91` | 净销售额最高的 5 个客户 | `c.name, SUM(o.amount - o.discount)`；JOIN；`ORDER BY net_sales DESC LIMIT 5` | sales.orders, sales.customers | 无 |
| B4 | `agents/sales/agent.yaml:92-98` | 最近 30 天各品类的净销售额 | `p.category, SUM(o.amount - o.discount)`；`orders JOIN products`；`order_date >= current_date - INTERVAL 30 DAY` | sales.orders, sales.products | 无 |
| B5 | `agents/sales/agent.yaml:99-103` | 大客户（tier 为 A）的订单占比 | `COUNT(*) FILTER (WHERE c.tier = 'A') * 1.0 / COUNT(*)`；JOIN；无别名 | sales.orders, sales.customers | 无 |
| B6 | `agents/sales/agent.yaml:104-110` | 今年每月的净销售额趋势 | `date_trunc('month', o.order_date) AS month, SUM(o.amount - o.discount)`；单表；`order_date >= date_trunc('year', current_date)`；`GROUP BY 1 ORDER BY 1` | sales.orders | 无 |
| B7 | `agents/sales/agent.yaml:111-118` | 折扣总额最高的前 5 个客户 | `c.name, SUM(o.discount)`；JOIN；`ORDER BY total_discount DESC LIMIT 5` | sales.orders, sales.customers | 无 |
| B8 | `agents/sales/agent.yaml:119-123` | 没有任何订单的客户数 | `COUNT(*)`；单表 customers；`WHERE NOT EXISTS (SELECT 1 FROM sales.orders o WHERE o.customer_id = c.id)` | sales.customers（子查询读 sales.orders） | 无 |
| E1 | `agents/sales/agent.yaml:33-40` | 上月华东的净销售额是多少 | 与 B1 逐字相同 | 同 B1 | 无 |
| E2 | `agents/sales/agent.yaml:41-46` | 各地区的订单数 | 与 B2 逐字相同 | 同 B2 | 无 |
| E3 | `agents/sales/agent.yaml:47-54` | 净销售额最高的 5 个客户 | 与 B3 逐字相同 | 同 B3 | 无 |
| T1 | `agents/sales/agent.yaml:56-67` | （可信资产 `top_customers`）按净销售额排名前 n 的客户 | 与 B3 相同但 `LIMIT :n`（参数占位符） | sales.orders, sales.customers | 无 |

补充（事实）：

- B1—B3 与 E1—E3 逐字相同（`agent.yaml:33-54` 对 `:70-91`），即示例 SQL 同时是基准期望。
- `tests/test_evals.py:8-22` 另造了 2 条合成基准（`各地区客户数`、`客户总数`，都是单表 `sales.customers`），仅用于单元测试，不属于任何评测集。
- 平台唯一的评测入口是 `genie evaluate <agent_id> [--min-accuracy]`（`src/genie/cli.py:225-238`）与服务端 `EvaluationService`（`src/genie/evals/service.py:28-65`），两者都只跑 `agent.benchmarks`（`src/genie/evals/runner.py:113-121`）。

### 1.3 现有格式与 60 题清单应含字段（事实 + 建议）

**事实：现有格式**（`src/genie/agents/definition.py:48-50`）：

```python
class Benchmark(BaseModel):
    question: str
    expected_sql: str | None = None
```

- 没有分层标签、没有涉及表、没有期望结果、没有口径引用、没有难度/时延字段；`expected_sql` 可为空，空则该题直接判失败（`src/genie/evals/runner.py:87-90`：「no expected_sql; LLM judge not configured」）。
- 期望不是静态结果，而是**评测时现跑**：`expected = services.backend.execute(guard.rewrite(benchmark.expected_sql))`（`src/genie/evals/runner.py:91`），`services.backend` 是平台 DuckDB（`src/genie/runtime/services.py:10-17`）。
- 加载校验只要求「单条只读查询、只涉及 agent 自己的表」（`src/genie/agents/definition.py:97-113`）。

**建议（推断）**：60 题清单每题至少需要这些字段，才能支撑按后端合同分级与重钉：

| 字段 | 用途 |
|---|---|
| `id` / `question` | 题号与题面（题面即口径的一部分，见 §5） |
| `layer`（分层标签） | 现有格式没有；重排后按 A/B/C/D 标注（§4.1） |
| `tables` | 涉及物理表；决定单表/多源 |
| `metrics` / `model` | 引用的后端已发布模型与度量名（口径依据，替代平台 `sql_expressions`） |
| `expected_query` | 后端受管查询文本（消费语法），替代 `expected_sql` |
| `expected_result` | 静态期望结果（列名 + 行 + 类型），按后端 Decimal/文本重钉；替代「评测时现跑平台 SQL」 |
| `time_anchor` | 相对时间题的锚定方式（字面量日期重钉 / 固定计划 / 不锚定） |
| `notes` | 语义等价形状、已知差异 |

### 1.4 平台侧历史准确率（事实）

`docs/agent/README.md:220`：「**评测只做结果集精确比较**：没有 `expected_sql` 的题和形状不同的等价答案都会被判失败，也没有 LLM judge。首次实测（2026-12-24，MiniMax M4）8 题通过 7 题；未通过的一题模型返回了三列（分子、分母、百分比），而基准期望单列比例值，语义正确但形状不同。」

**推断**：这是平台 DuckDB 路径上的数据点；按 `docs/PROJECT.md:31` 与 ADR-007 过渡期条款 (a)，它不计入 60 题评测与试点验收，只能作为「平台路径基线」参考。仓库里没有 LLM judge 的任何实现（全仓 `judge` 只命中 `src/genie/evals/runner.py:89` 的提示文本）。

### 1.5 第二轮补查（2026-12-26，事实；仍未找到 60 题集或其片段）

| 补查范围 | 命令/方式 | 结果 |
|---|---|---|
| `/Users/jimmylu/.orca/bots/*/memory/`、`*/skills/`、`*/MEMORY.md` | `grep -rIn -E "60 ?题\|评测集\|evals"` | 只有 2 处提到「60 题」，都是门槛/待办而非题集：`bot-5/memory/data-agent-team-plan.md:32`（「G6 准确率工程（并行）：60 题评测集 + DuckDB 语义回归 + LLM judge」）、`:41` 与 `bot-6/memory/data-agent-team.md:19`（「试点门槛：60 题准确率 ≥90%…」）。`memory/`、`skills/` 下无 yaml/json/jsonl/csv/parquet 题集文件（只有 `bot.json`、`shared-setup.json`、`bot-4/skills/expert-config/examples/experts.yaml`）；`grep -l "expected_sql\|题面"` 无命中 |
| `/Users/jimmylu/orca/workspaces/data_agent/` 下全部 15 个目录（均为 git 工作树；含本轮新出现的 `mola`、`ruffe`、`spec-catalog-metric-view`） | `grep -rIl -E "60 ?题\|60题\|评测集\|eval.?set"`（排除 `.git`/`node_modules`/`target`/`.venv`/`__pycache__`） | 命中 26 个文件，全部是「不计入 60 题评测与试点验收」这类过渡期条款或本报告自身：`docs/PROJECT.md`、`docs/decisions/007-…md`（各工作树副本）、`cerith/README.md:14`、`ruffe/docs/agent/specs/2026-12-26-metric-definition-freeze-gate-draft.md:247`（列为待定问题）、`spec-catalog-metric-view/openspec/changes/catalog-metric-view-assets/design.md:110`、本报告。无题集 |
| 同上，候选数据文件 | `find` yaml/yml/jsonl/csv/parquet（排除 `crates`/`web`/`specs`/`openspec` 等）＋ `grep -l "expected_sql\|expected_result\|expected_rows\|golden\|题面"` | 候选数据文件只有每个工作树的 `config/users.yaml` 与 `agents/sales/agent.yaml`；15 份 `agent.yaml`（含主检出）全部是 `expected_sql` 8 条、`question:` 11 处（8 基准 + 3 示例），无差异。无 `workspace/evaluations/` 运行时目录（只有 `src/genie/workspace` 代码），无 jsonl/csv/parquet 题集 |
| 主检出 `/Users/jimmylu/Documents/oppotunities/embebel_project/data_agent` | 同上 grep＋`git log -1` | HEAD `30d3dd7`（PR #6，早于本报告基线 `5412fa8`）；未跟踪文件只有 `.DS_Store`、`untitled.botworld`；无「60 题/评测集」命中；`agents/sales/agent.yaml` 同样 8 条基准；`src/genie/evals/` 为 `__init__.py`、`runner.py`、`service.py`（另有 `__pycache__`） |
| 本工作树 `evals/` 目录 | `ls` | 仓库根**没有** `evals/` 目录；只有 `src/genie/evals/{__init__.py,runner.py,service.py}`（3 个文件，无数据文件） |

**结论（事实）**：三处补查均未找到 60 题集或它的片段；「60 题」在本机只以「门槛数字 / 待交付物」的形式出现（团队计划、PROJECT.md、ADR-007、README、ruffe 草案、spec-catalog 草案），没有任何题面或期望数据。

---

## 2. 8 条 benchmarks 与 3 条 example_sql 盘点

### 2.1 SQL 要点与语法（事实）

语法列勾选标准：JOIN / NOT EXISTS / FILTER / date_trunc / current_date / IN (SELECT) / 子查询 / CTE / UNION / 窗口函数；另记「其他被拒语法」。

| 题号 | 表数 | JOIN | NOT EXISTS | FILTER | date_trunc | current_date | IN (SELECT) | 子查询 | CTE | UNION | 窗口 | 其他被拒语法 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| B1 / E1 | 2 | ✔ | | | ✔ | ✔ | | | | | | 裸 `SUM`；`INTERVAL` 算术；`WHERE` 里函数；度量输出有别名（合规） |
| B2 / E2 | 2 | ✔ | | | | | | | | | | 裸 `COUNT(*)`；字符串维度输出 |
| B3 / E3 | 2 | ✔ | | | | | | | | | | 裸 `SUM`；字符串维度输出（`ORDER BY` 别名、`LIMIT 5` 本身合规） |
| B4 | 2 | ✔ | | | | ✔ | | | | | | 裸 `SUM`；`INTERVAL 30 DAY`；字符串维度输出 |
| B5 | 2 | ✔ | | ✔ | | | | | | | | 裸 `COUNT(*)`；两个聚合直接相除；`* 1.0` 浮点字面量；**度量输出无别名** |
| B6 | 1 | | | | ✔ | ✔ | | | | | | 裸 `SUM`；SELECT 里函数；`GROUP BY 1`（序号）；`ORDER BY 1`（序号） |
| B7 | 2 | ✔ | | | | | | | | | | 裸 `SUM`；字符串维度输出 |
| B8 | 1（+子查询读第 2 表） | | ✔ | | | | | ✔（相关子查询） | | | | 裸 `COUNT(*)`；**度量输出无别名** |
| T1 | 2 | ✔ | | | | | | | | | | 同 B3，且 `LIMIT :n` 为参数占位符 |

**事实**：11 条里 10 条含 JOIN 或相关子查询；只有 B6 是纯单表。没有任何一条使用 `IN (SELECT)`、CTE、UNION、窗口函数（`agent.yaml` 全文核对）。

### 2.2 口径来源标记（事实）

| 题号 | 期望 SQL 里嵌入的平台口径 | 平台口径定义位置 |
|---|---|---|
| B1/E1、B3/E3、B4、B6、T1 | 净销售额＝`amount - discount` | `agent.yaml:18`（`sql_expressions.净销售额`）、`:13`（`synonyms.销售额`）、`:27`（`instructions`） |
| B1/E1 | 华东＝`region = 'east'` | `agent.yaml:11`（`synonyms.华东`）、`:22`（`column_values`） |
| B2/E2 | 订单数＝`COUNT(*)` | `agent.yaml:19`（`sql_expressions.订单数`） |
| B5 | 大客户＝`tier = 'A'` | `agent.yaml:12`（`synonyms.大客户`）、`:23` |
| B1/E1、B4、B6 | 时间口径（自然月、相对今天） | `agent.yaml:28`（`instructions`） |
| B1—B5、B7、T1 | 表间关系 | `agent.yaml:14-16`（`joins`） |
| B7 | 无（`SUM(discount)` 未在平台定义） | — |
| B8 | 无 | — |

`agent.yaml:20` 的 `客单价`（`SUM(...)/COUNT(DISTINCT customer_id)`）在 11 条里都没被用到。

### 2.3 演示库实测（事实，只读 SELECT）

数据源：`/Users/jimmylu/Documents/oppotunities/embebel_project/data_agent/data/demo.duckdb`（主仓副本，文件时间 2026-12-24 23:55；本工作树 `data/` 不存在，`.gitignore:18` 忽略 `data/*.duckdb`）。用 `sec-authz-verify/.venv` 的 `duckdb 2.0.1` 以 `read_only=True` 打开，查询日期 2026-12-26。

- 表结构（`information_schema.columns`）：`sales.customers(id INTEGER, name VARCHAR, region VARCHAR, phone VARCHAR, tier VARCHAR)`；`sales.products(id INTEGER, name VARCHAR, category VARCHAR, unit_price DOUBLE)`；`sales.orders(id INTEGER, customer_id INTEGER, product_id INTEGER, amount DOUBLE, discount DOUBLE, order_date DATE)`。与 `src/genie/backends/seed.py:29-51` 一致。
- 行数：customers 200、products 20、orders 800。`order_date` 范围 2026-06-28 — 2026-12-24；`current_date`＝2026-12-26。
- 分布：客户 tier A/B/C＝67/61/72；按地区订单数 east 219、north 166、south 193、west 222；无订单客户 3 个（id 44、136、137）。
- 8 条基准的实测结果：

| 题号 | 实测结果 |
|---|---|
| B1 | `net_sales = 16379.149999999998` |
| B2 | north 166、east 219、south 193、west 222 |
| B3 | 客户183 3949.379999999999、客户096 3820.7799999999997、客户077 3441.0600000000004、客户132 3428.68、客户176 3383.96 |
| B4 | 饮料 13754.330000000005、零食 12657.180000000002、日用 7482.61、生鲜 12177.229999999998 |
| B5 | `0.30875` |
| B6 | 2026-06 3894.540000000001、07 45514.78000000002、08 59280.96000000001、09 46386.54000000001、10 55256.79、11 49171.76000000001、12 39449.25000000002 |
| B7 | 客户176 270.2、客户065 214.8、客户093 197.41000000000003、客户115 195.92000000000002、客户199 194.59 |
| B8 | `3` |

**推断**：浮点尾差（`16379.149999999998`）来自 demo 的 `DOUBLE` 列；后端只支持 `decimal(p,s)`（§3.3），重钉到后端后数值与类型都会变，期望结果必须按后端重新钉，不能沿用上表数值。

**事实**：种子数据以「今天」为锚（`src/genie/backends/seed.py:14-24`：「Deterministic apart from the date anchor, which defaults to today」；`:72` 订单日期为 `today - 0..179 天`），所以 B1/B4/B6 的期望随运行日漂移。

---

## 3. 后端消费查询合同的拒绝点复核

### 3.1 五处待复核位置（逐条核对，事实）

| 待复核位置 | 核对结果 | 原文要点 |
|---|---|---|
| `crates/metric-compiler/src/query.rs:273-281` | **成立** | `let [from] = select.from.as_slice() else { return Err(unsupported("FROM必须恰好是一个关系")); }`（`:273-275`）；`if !from.joins.is_empty() { return Err(unsupported("JOIN")); }`（`:276-278`）；`FROM` 关系必须是单段标识符的裸表（`:279-281`）。错误码 `UnsupportedSyntax`、阶段 `QueryBind`、路径 `/query`（`:85-90`）。 |
| `crates/metric-doris/src/policy.rs:304-306` | **成立** | `let [table] = request.catalog.tables.as_slice() else { return Err(DENIED); }`，`DENIED = Error::Rejected(Reason::ReadBlocked)`（`:15`）；随后还要求表名等于绑定逻辑名（`:307-309`）、列合同完全一致（`:310-312`）。登记来源路径同样要求恰好一张表（`:265-270`）。 |
| `crates/metric-compiler/src/backend/emitter.rs:102-109` | **成立** | `emit_doris_for_table`：`if !matches!(self.sources.as_slice(), [source] if source.logical_name == logical) \|\| physical.split('.').any(str::is_empty) { return Err(DorisError { reason: Reason::ReadBlocked, … }) }`。`sources` 对表名来源是 1 个绑定，对 SQL 来源是每个被引用表 1 个绑定（`crates/metric-compiler/src/lib.rs:157-170`；`planner.rs:126-152`），所以**定义层 JOIN 的模型在执行面被拒**。 |
| `crates/metric-doris/src/policy.rs:58` | **成立** | `supports_dynamic`（`:24-59`）末尾 `scans == 1 && aggregate`：`scans` 只在 `(Phase::Source, Scan(0))` 时加一，`aggregate` 只在 `(Phase::Aggregate, Group \| Global)` 时置真。 |
| `crates/metric-doris/src/registered.rs:169` | **成立** | `supports`（`:142-170`）末尾 `scans == 1`；且登记来源路径的操作白名单更窄（见 §3.3）。 |

补充核对（此前未被点名、但同样会拒掉这 11 条的事实）：

- **裸聚合被拒**：SELECT 项只允许「公开维度引用 / `MEASURE()` 调用 / rank 窗口」（`query.rs:282-291`）；测试断言 `SELECT region, SUM(amount) …`、`SELECT region, COUNT(*) …`、`SELECT upper(region) …` 均为 `UnsupportedSyntax`（`crates/metric-compiler/tests/semantic_compile.rs:867-869`）。
- **度量输出必须显式别名**（`query.rs:548-550`）。
- **`GROUP BY` 只能引用公开维度且必须与 SELECT 维度完全一致**（`query.rs:292-299`、`:584-597`）；序号、`ALL`、`ROLLUP`、别名被拒（`semantic_compile.rs:1264-1279`）。
- **`ORDER BY` 只能引用输出名**（`query.rs:300-311`、`:621-643`）；序号被拒（`semantic_compile.rs:1293-1296`）。
- **`WHERE` 只允许 `NOT/AND/OR`/括号、列与同类型字面量的六种比较、`IS [NOT] NULL`**（`crates/metric-compiler/src/sql.rs:800-845`、`:711-721`、`:751-760`）；字面量只有数字、单引号字符串、布尔、`DATE '…'`、`TIMESTAMP '…'`（`sql.rs:683-695`、`:723-728`；`sql/temporal.rs:14-30`）。函数、算术、`IN`、`BETWEEN`、`LIKE`、列-列比较、子查询都不在子集内。
- **多语句、集合操作、`VALUES`、嵌套查询**（`query.rs:355-361`）；**CTE、`FETCH`、锁、管道、`SELECT DISTINCT`、`WINDOW` 等子句**（`sql.rs:339-371`）。
- **`LIMIT` 必须是非负整数字面量且 ≤ 10000，无 `OFFSET`、无参数**（`query.rs:24`、`:312-332`）。

### 3.2 每条 SQL 被拒的具体原因（事实＝代码位置；「首个拒绝点」为按 `bind` 检查顺序推断）

`bind` 的检查顺序：`parse` → `consumption`（`check_measures` → `check_shape`：`unsupported_clause` → FROM 数量 → JOIN → FROM 关系 → SELECT 项 → GROUP BY → ORDER BY → LIMIT）→ 模型名匹配 → 输出绑定 → WHERE → GROUP BY 一致性 → HAVING → ORDER BY → 分析模式（`query.rs:439-655`）。因此下表「首个拒绝点」是按顺序推断的第一次失败；即使绕过它，后面列的其余拒绝点仍会独立触发。

| 题号 | 首个拒绝点（推断） | 全部拒绝点（事实） |
|---|---|---|
| B1 / E1 | `query.rs:276-278` JOIN | ① JOIN（`:276-278`）；② 裸 `SUM`（`:282-291`）；③ `WHERE` 里 `date_trunc(...)`、`current_date`、`INTERVAL` 算术不是「列 vs 字面量」（`sql.rs:800-845`、`:751-760`）；④ `c.region` 属于第二张表，不在单关系作用域（`query.rs:456-475`）；⑤ 执行面 catalog 两张表（`policy.rs:304-306`）、`sources` 两个（`emitter.rs:102-109`） |
| B2 / E2 | JOIN | ① JOIN；② 裸 `COUNT(*)`；③ 输出含字符串维度（`c.region`），执行面结果类型只允许 int64/decimal/date（`crates/metric-doris/src/numeric.rs:126-141`）；④ 执行面两表 |
| B3 / E3 | JOIN | ① JOIN；② 裸 `SUM`；③ 字符串输出（`c.name`）→ `numeric.rs:126-141`；④ 执行面两表。（`ORDER BY net_sales DESC`、`LIMIT 5` 本身在消费语法内） |
| B4 | JOIN | ① JOIN；② 裸 `SUM`；③ `current_date - INTERVAL 30 DAY`（`sql.rs:800-845`）；④ 字符串输出（`p.category`）；⑤ 执行面两表 |
| B5 | JOIN | ① JOIN；② `FILTER (WHERE …)`：消费层 SELECT 项不是 `MEASURE()`/rank（`:282-291`），定义层聚合也明确拒 `FILTER`（`semantic_compile.rs:1076-1081`）；③ 两个聚合直接相除不在消费语法内（比例须在定义层用 `MEASURE()` 派生，`docs/PROJECT.md:98`、`:103`）；④ 度量输出无别名（`:548-550`）；⑤ `* 1.0` 浮点字面量与后端 Decimal 语义不符（`docs/PROJECT.md:96`）；⑥ 执行面两表 |
| B6 | `query.rs:282-291` SELECT 项（`date_trunc(...)`） | ① SELECT 里 `date_trunc`（`:282-291`）；② 裸 `SUM`；③ `GROUP BY 1` 序号（`:292-299`）；④ `ORDER BY 1` 序号（`:300-311`）；⑤ `WHERE date_trunc('year', current_date)`（`sql.rs:800-845`） |
| B7 | JOIN | ① JOIN；② 裸 `SUM`；③ 字符串输出（`c.name`）；④ 执行面两表 |
| B8 | `query.rs:282-291` SELECT 项（裸 `COUNT(*)`） | ① 裸 `COUNT(*)`；② `NOT EXISTS (SELECT …)` 相关子查询不在谓词子集（`sql.rs:800-845`）；③ 度量输出无别名（`:548-550`）；④ 执行面 catalog 需两张表（`policy.rs:304-306`） |
| T1 | JOIN | 同 B3，另加 `LIMIT :n`：消费查询 `LIMIT` 只接受整数字面量（`:312-332`），`CompileRequest` 没有参数字段（`crates/metric-compiler/src/contract.rs:47-57`） |

### 3.3 后端受管查询今天能表达的语法范围（事实）

**A. 消费查询（`/query`）**

| 维度 | 今天允许 | 依据 |
|---|---|---|
| 语句 | 恰好一条 `SELECT`（可带末尾分号）；`FROM` 恰好一个关系、无 JOIN、无子查询/集合操作/`VALUES`；模型名 1—3 段（受管路径经 `catalog_query` 规范化到末段；直接 `compile` 路径只接受单段名且须等于定义名） | `query.rs:273-281`、`:355-361`、`:382-416`、`:448-453`；`crates/metric-catalog/src/store/managed/query.rs:86`；`planner.rs:163` |
| SELECT 项 | 公开维度引用（可别名）；`MEASURE(度量) AS 别名`；度量模式函数 `measure / previous_period / year_ago / pop_growth / yoy_growth / mtd / ytd / rolling_7d / rolling_30d`；`fixed(度量, 维度)`、`share(度量, 维度)`；`closing_sum(度量, 实体维度, 日期维度)`；`rank()`/`dense_rank()` `OVER (PARTITION BY 维度? ORDER BY MEASURE(m))` | `query.rs:105-134`、`:282-291`、`:524-556`；`query/ranking.rs:23-69` |
| WHERE | `NOT/AND/OR`/括号；`= <> < <= > >=` 列 vs 同类型字面量；`IS [NOT] NULL`；字面量＝数字/单引号字符串/布尔/`DATE`/`TIMESTAMP` | `sql.rs:800-845`、`:683-695`、`:711-728` |
| GROUP BY | 只引用公开维度，且与 SELECT 维度集合完全一致 | `query.rs:292-299`、`:584-597` |
| HAVING | 只支持 `MEASURE(...)` 与字面量比较或空值判断 | `query.rs:602-619` |
| ORDER BY | 只引用输出名，`ASC/DESC`、`NULLS FIRST/LAST` | `query.rs:300-311`、`:621-643` |
| LIMIT / QUALIFY | `LIMIT` 非负整数字面量 ≤ 10000，无 `OFFSET`、无参数；`QUALIFY 别名 <= N` 仅用于排名 | `query.rs:24`、`:312-332`；`query/analysis.rs:138-139`；`query/ranking.rs:107-124` |
| 分析模式组合 | 同比环比、月初至今、滚动、排名、固定粒度、期末各有互斥/叠加规则 | `query/analysis.rs:88-147` |
| 不允许 | 裸聚合、标量函数、`SELECT *`、`DISTINCT`、CTE、`UNION`、`OFFSET`、多语句、DDL/DML | `semantic_compile.rs:856-876` |

**B. 定义层（metric view YAML）**

- `source`：表名或受限 `SELECT`——显式列投影、别名、`WHERE`、**一次** `INNER`/`LEFT` 等值 `JOIN`（单个等值 `ON` 条件）；派生表最多 8 层、顶层非递归 CTE 最多 8 个、`UNION` 两个分支，展开后仍限一次 JOIN（`docs/PROJECT.md:89`、`:108-110`；`crates/metric-compiler/src/sql_source.rs:135`、`:337-354`、`:565`）。
- `dimensions[].expr`：列引用、搜索式 `CASE`、`UPPER`/`LOWER`/`COALESCE`、int64 加减乘除取余、Decimal 行级加减乘、`DATE_TRUNC('day|week|month|quarter|year', date|timestamp)`、`CAST(ts [AT TIME ZONE '…'] AS DATE)`、`ROUND`（`crates/metric-compiler/src/sql/row.rs:133-140`、`:170-196`、`:79-117`、`:361`；`docs/PROJECT.md:90-92`、`:102`、`:111-112`）。**没有 `current_date`、没有日期算术/`INTERVAL`、没有 `IN`/`BETWEEN`/`LIKE`**。
- `measures[].expr`：`SUM`、`COUNT`、`COUNT(DISTINCT)`、`MIN`、`MAX`、`AVG`、聚合参数行表达式、`MEASURE()` 派生、聚合后加减乘与比例、外层 `ROUND`/`COALESCE`/`CASE`（`docs/PROJECT.md:93-105`；`crates/metric-compiler/src/definition.rs:295-300`）。**禁止** `FILTER`、嵌套聚合、`SUM(DISTINCT)`、`MEDIAN`、聚合外裸列（`semantic_compile.rs:1052-1081`）。定义须至少一个度量（`docs/PROJECT.md:95`）。
- `filter`：模型级过滤，谓词子集同 WHERE（`semantic_compile.rs:1004-1039`）。
- 标量类型标签：`utf8 / int64 / boolean / date / timestamp / decimal(p,s)`（`sql.rs:39-63`）。

**C. 执行面（Doris，`metric-doris`）——比编译面窄得多**

| 约束 | 内容 | 依据 |
|---|---|---|
| 表数量 | catalog 恰好一张表，表名与列合同须与绑定一致；`sources` 恰好一个且逻辑名匹配 | `policy.rs:304-312`、`:265-270`；`emitter.rs:102-109` |
| 物理列类型 | 只接受 `bigint`、`datetime(6)`、`date`、`decimal(p,s)`；其他 `Error::Schema` | `policy.rs:390-400` |
| 表模型 | 只接受 `DUP`；`UNI`/`AGG` 拒为 `DataLoss` | `policy.rs:432-442` |
| 登记来源（057） | 只接受 `bigint`→`int64` 列、路径 `internal.readonly_lab.*`、策略 `bigint_v1`、须有到期时间与证据；临时 SQL 必须与登记计划的逻辑计划 + 输出 schema 完全一致 | `registered.rs:71-120`、`:90-99`；`policy.rs:256-297` |
| 结果列类型 | **只允许 `Int64`、`Decimal128`、`Date32`**；其他 `Error::UnsupportedType`（字符串维度、timestamp、boolean 都出不来） | `numeric.rs:126-141`（所有执行路径共用，`crates/metric-doris/src/lib.rs:203`） |
| 固定计划 | 11 个模型（`Items`…`InventorySnapshots`）、52 个计划；未匹配固定计划时 `Fixed` 权限拒为 `UnverifiedCombination` | `crates/metric-doris/src/models.rs:12-25`；`policy.rs:314-320`；`docs/PROJECT.md:126` |
| 动态许可 | `scans == 1 && aggregate`；操作白名单：`Source: Scan(0)`；`Aggregate: Group/Global/Sum/Average/Min/Max/CountAll/Count/CountDistinct`；`Row: ClosingDay/BusinessDate/DateTrunc`；`Row|PostAggregate: Project/Filter/Predicate/Not/IsNull/IsNotNull/Case/Coalesce/Add/Subtract/Multiply/Round`；`PostAggregate: Ratio`；`Sort`；`Limit` | `policy.rs:24-59` |
| 动态许可拒掉的 | JOIN（`InnerJoin`/`LeftJoin`）、`UnionAll`/`UnionDistinct`、`Rank` 窗口、`PeriodShift`/`DaysBefore`/`RunningSum`（同比环比、月初至今、滚动）、`Upper`/`Lower`、`IntegerDivision`/`Remainder`、源级投影与源级 JOIN、**无聚合的维度-only 查询**、非 `RemoteOnly` 策略、出现白名单外的 `Reason` | `policy.rs:24-59`；`crates/metric-compiler/src/backend/mod.rs:59-118`；`crates/metric-compiler/src/backend/requirements.rs:210-223`、`:307-318` |
| 登记来源形状（`bigint_v1`） | 只允许 `Project`、`Group`（单来源）、`Global`、`CountAll`、`Sum/Count/CountDistinct`（单来源）、`Limit`；**无 `Filter`、无 `Sort`** | `registered.rs:142-170` |
| 受管范围 | 单工作区、单逻辑来源；每个绑定一个读取器 | `crates/metric-server/src/binding.rs:59-68`、`:99-102`；`docs/PROJECT.md:128` |
| 授权 | 受管临时 SQL 需 `managed.execute` + `managed.sql`，动态计划另需 `managed.dynamic_sql`（缺省关闭）；客户端不能传策略 | `specs/047a-sql-console/spec.md`「受管接口」；`specs/047b-dynamic-sql-policy/spec.md:9-16`；`crates/metric-catalog/src/store/managed/query.rs:285-291`；`crates/metric-api/src/catalog/managed.rs:426-432` |

**D. 请求/响应大小与时间上限（事实）**

| 项 | 上限 | 依据 |
|---|---|---|
| HTTP 请求体 | 256 KiB（`MAX_REQUEST_BYTES`） | `crates/metric-compiler/src/contract.rs:8`、`:68-78`；`crates/metric-api/src/lib.rs:51`；`crates/metric-api/src/query.rs:32` |
| HTTP 响应体（受管） | 256 KiB，超限 `ByteLimit` | `crates/metric-api/src/catalog/managed.rs:443-445` |
| 客户端响应缓冲 | `MAX_REQUEST_BYTES + 1024` | `crates/metric-client/src/lib.rs:13-14`、`:187-192` |
| 单个 SQL 字段 | 16 KiB（`MAX_SQL_BYTES`） | `crates/metric-compiler/src/sql.rs:32`；`specs/047a-sql-console/spec.md`「HTTP 请求及响应沿用 256 KiB 预算，SQL 字段另限 16 KiB」 |
| AST 深度 | 64 | `crates/metric-compiler/src/sql.rs:34` |
| 消费 `LIMIT` | ≤ 10000 | `crates/metric-compiler/src/query.rs:24` |
| 读取器行数/字节/超时 | `max_rows` / `max_bytes` / `timeout_secs`，由部署绑定配置，无代码内默认值；超限整笔失败（`RowLimit`/`ByteLimit`），无部分结果 | `crates/metric-server/src/binding.rs:9-23`、`:38-42`；`crates/metric-doris/src/lib.rs:32-37`、`:110-140`；`crates/metric-doris/src/numeric.rs:143-165` |
| 受管写/查询整请求超时 | 10 秒 | `crates/metric-api/src/catalog.rs:436-438` |
| 独立查询并发 | 2 | `docs/PROJECT.md:117` |
| 平台侧（对照） | `max_rows=1000`、`query_timeout_s=10.0` | `src/genie/config/settings.py:20-21` |

**E. 与平台路径的对照（事实）**

平台 `SqlGuard` 只要求「单条只读 SELECT + 表在白名单内」，允许 JOIN、CTE、子查询，并把每张基表改写成带行过滤/列掩码的子查询，最后把 `LIMIT` 压到 `max_rows`（`src/genie/policy/sql_guard.py:46-60`、`:62-73`、`:75-116`）。评测的期望 SQL 与智能体 SQL 走同一个 guard（`src/genie/evals/runner.py:74`、`:91`），所以**平台路径下 11 条全部可执行，后端合同下 0 条可执行**——这是路径差异，不是 SQL 写错。

---

## 4. 逐题分级

### 4.1 分级判据（依据 §3 的事实）

- **A**：今天就能走后端受管查询合同。判据：单表来源；SELECT 只有公开维度引用与 `MEASURE() AS 别名`；`WHERE` 只用列 vs 字面量；输出列类型 ∈ {int64, decimal, date}；计划落在动态许可白名单内（有聚合、无窗口、无期间模式）。
- **B**：需在 metric view 定义层用 `source` 等值 JOIN（一次，`INNER`/`LEFT`）表达后才可走。**注意（事实）**：定义层 JOIN 今天只能编译、不能执行——`policy.rs:304-306` 与 `emitter.rs:102-109` 要求单表/单源；所以 B 级题进入验收还需要「多源执行」前置条件（§6.2 阶段 3）。
- **C**：需「受管临时 SQL（多表只读）」新规格。判据：定义层一次等值 JOIN 表达不了（≥2 次 JOIN、非等值连接、相关子查询、参数化 `LIMIT`、跨源比较等）。
- **D**：口径依赖平台 `sql_expressions` / `instructions` / `knowledge_store`，须改口径依据才能评。**本文把 D 作为叠加标记而非互斥分级**——同一题可以既是 B 又是 D；`分级` 列给主分级，`D` 列单列。

### 4.2 逐题分级表（种子 11 条；60 题集不存在，无法逐题分级）

| 题号 | 现有分层 | 涉及表 | 多表/子查询/被拒语法 | 分级 | D | 依据 |
|---|---|---|---|---|---|---|
| B1 | 无 | orders, customers | 多表 JOIN；裸 `SUM`；`date_trunc`/`current_date`/`INTERVAL` | **B** | 是 | 定义层 `source: SELECT … FROM orders o JOIN customers c ON o.customer_id = c.id`（一次等值 JOIN，`sql_source.rs:337-354`）＋度量 `net_sales: SUM(amount - discount)`（Decimal 行级减法，`docs/PROJECT.md:102`）＋消费 `WHERE region = 'east' AND order_date >= DATE '2026-11-01' AND order_date < DATE '2026-12-01'`（`sql.rs:800-845`）；全局聚合无字符串输出，绕开 `numeric.rs:126-141`。相对时间必须重钉为字面量或走固定计划的 `previous_period`（动态许可拒 `PeriodShift`，`policy.rs:38-57`）。口径来自 `agent.yaml:11`、`:18`、`:27-28` |
| B2 | 无 | orders, customers | 多表 JOIN；裸 `COUNT(*)`；字符串维度输出 | **B**（＋需结果类型扩展） | 是 | 同上 JOIN；`GROUP BY region` 在消费语法内（`query.rs:292-299`）；但 `region` 是 `utf8`，执行面结果类型只允许 int64/decimal/date（`numeric.rs:126-141`），需先扩结果类型。口径来自 `agent.yaml:19`、`:14-16`、`:22` |
| B3 | 无 | orders, customers | 多表 JOIN；裸 `SUM`；字符串输出 | **B**（＋需结果类型扩展） | 是 | `ORDER BY net_sales DESC LIMIT 5` 本身合规（`query.rs:300-311`、`:312-332`），不需要 rank 窗口（动态许可拒 `Rank`）；阻塞点是 JOIN 与字符串输出 `c.name`。口径来自 `agent.yaml:18`、`:27` |
| B4 | 无 | orders, products | 多表 JOIN；裸 `SUM`；`current_date - INTERVAL 30 DAY`；字符串输出 | **B**（＋需结果类型扩展＋日期重钉） | 是 | 同 B2/B3；「最近 30 天」须重钉为字面量区间，或用固定计划 `rolling_30d`（`query.rs:130-131`，动态许可拒 `DaysBefore`）。口径来自 `agent.yaml:18`、`:28` |
| B5 | 无 | orders, customers | 多表 JOIN；`FILTER`；裸聚合相除；无别名；浮点字面量 | **B** | 是 | 定义层改写：维度/行表达式 `CASE WHEN tier = 'A' THEN 1 ELSE 0 END`（`row.rs:361`）＋度量 `SUM(该表达式) / COUNT(*)`（int64 分母的组合除法，`docs/PROJECT.md:98`）；`FILTER` 在定义层被明确拒（`semantic_compile.rs:1076-1081`）。输出单列 decimal，不受结果类型限制。「大客户」口径来自 `agent.yaml:12` |
| B6 | 无 | orders | 单表；SELECT 里 `date_trunc`；`GROUP BY 1`；`ORDER BY 1`；`current_date`；裸 `SUM` | **A**（重钉后） | 是 | 唯二的单表题之一。定义层维度 `month: DATE_TRUNC('month', order_date)`（`row.rs:170-196`）＋度量 `net_sales: SUM(amount - discount)`；消费 `SELECT month, MEASURE(net_sales) AS net_sales FROM … WHERE order_date >= DATE '2026-01-01' AND order_date < DATE '2027-01-01' GROUP BY month ORDER BY month`；输出 date + decimal（`numeric.rs:126-141` 通过）；动态许可操作集合落在白名单内（`policy.rs:38-57`）。**前置**：demo 的 `amount/discount` 是 `DOUBLE`，后端无对应类型（`sql.rs:39-63`；`policy.rs:390-400`），物理表须为 `decimal`；「今年」须重钉为字面量区间。口径来自 `agent.yaml:18`、`:28` |
| B7 | 无 | orders, customers | 多表 JOIN；裸 `SUM`；字符串输出 | **B**（＋需结果类型扩展） | **否** | `SUM(discount)` 未在平台 `knowledge_store`/`instructions` 定义（`agent.yaml:9-30` 无「折扣总额」），口径可由题面直接给出；阻塞点同 B3 |
| B8 | 无 | customers（子查询读 orders） | 相关子查询 `NOT EXISTS`；裸 `COUNT(*)`；无别名 | **B**（需语义评审） | **否** | 定义层改写：`source: SELECT c.id, o.id AS order_id FROM customers c LEFT JOIN orders o ON o.customer_id = c.id`（`sql_source.rs:346` 允许 LEFT）＋维度 `no_order: CASE WHEN o.id IS NULL THEN 1 ELSE 0 END`＋度量 `customers_without_orders: SUM(no_order)`，全局聚合得 3。**推断**：语义正确性依赖「无订单客户在 LEFT JOIN 后恰好一行」，需评审与差分验证；执行仍被单表/单源约束阻塞 |
| E1 | 无 | 同 B1 | 同 B1 | **B** | 是 | 与 B1 逐字相同（`agent.yaml:33-40` 对 `:70-77`）；示例 SQL 不是评测题，但会进提示词（`src/genie/semantic/context.py:74-83`），口径依据同样要改 |
| E2 | 无 | 同 B2 | 同 B2 | **B**（＋需结果类型扩展） | 是 | 同 B2 |
| E3 | 无 | 同 B3 | 同 B3 | **B**（＋需结果类型扩展） | 是 | 同 B3 |
| T1 | 无 | orders, customers | 多表 JOIN；裸 `SUM`；字符串输出；`LIMIT :n` 参数 | **C** | 是 | 消费查询 `LIMIT` 只接受整数字面量（`query.rs:312-332`），`CompileRequest` 无参数字段（`contract.rs:47-57`）；参数化 Top-N 需要新规格或为每个 n 登记一条查询。口径来自 `agent.yaml:18`、`:27` |

**统计（事实）**：按原文写法 A＝0；重钉后 A＝1（B6）；B＝9（B1—B5、B7、B8、E1—E3）；C＝1（T1）；D 标记＝9（B1—B6、E1—E3、T1），非 D＝2（B7、B8）。

**推断**：B6 之所以能进 A，是因为它恰好同时满足「单表、维度是日期、无字符串输出、无相对时间函数」；这四条件在 demo 销售域里很罕见——`customers`/`products` 的维度几乎全是 `VARCHAR`，`orders` 除日期外全是 `DOUBLE`/`INTEGER`。所以「A 级题」的供给受数据模型限制，不只是受语法限制。

---

## 5. 口径依据依赖点

### 5.1 全部依赖点（事实，file:line）

**A. 题集与期望本身**

| # | 位置 | 依赖内容 |
|---|---|---|
| 1 | `agents/sales/agent.yaml:9-24` | `knowledge_store`：`synonyms`（`:10-13`，含「销售额＝净销售额」）、`joins`（`:14-16`）、`sql_expressions`（`:17-20`，三条聚合/派生口径）、`column_values`（`:21-24`） |
| 2 | `agents/sales/agent.yaml:26-30` | `instructions`：金额口径、自然月与 `current_date`、字面值过滤、排序约定 |
| 3 | `agents/sales/agent.yaml:32-54` | `example_sql` 三条：把平台口径写成可执行 SQL，注入提示词 |
| 4 | `agents/sales/agent.yaml:56-67` | `trusted_assets`：`top_customers` 的 SQL |
| 5 | `agents/sales/agent.yaml:69-123` | `benchmarks` 八条 `expected_sql`：期望 SQL 直接承载平台口径 |
| 6 | `tests/test_evals.py:8-22` | 合成基准（`BY_REGION`、`CUSTOMER_COUNT`），单表平台 SQL |

**B. 智能体运行路径（决定生成 SQL 的口径来源）**

| # | 位置 | 依赖内容 |
|---|---|---|
| 7 | `src/genie/semantic/context.py:57-73` | 把 `joins`/`synonyms`/`sql_expressions`/`column_values` 渲染成「表间关系 / 业务词 / **指标定义** / 取值字典」 |
| 8 | `src/genie/semantic/context.py:74-91` | 把 `example_sql`、`trusted_assets`、`instructions`（「业务规则」）拼进上下文 |
| 9 | `src/genie/runtime/builder.py:69` | `system_prompt(agent, mode, select_context(agent, services.catalog, question=""))`——空题面使**全部**表与全部口径条目进入每次评测的系统提示词 |
| 10 | `src/genie/runtime/prompts.py:3-23` | 系统提示词规则（「写一条只读的 SELECT」「用 `run_sql` 执行」） |
| 11 | `src/genie/tools/sql_tools.py:23-37` | `build_guard`：按用户权限与 agent 表清单构造平台 `SqlGuard` |
| 12 | `src/genie/tools/sql_tools.py:40-57` | `_run`：平台 guard 改写后交平台 DuckDB 执行，并把改写后的 SQL 记为 artifact |
| 13 | `src/genie/tools/sql_tools.py:135-186` | 三个工具 `describe_table` / `run_sql` / `run_trusted_asset`：智能体今天拿的是自由 SQL 工具 |
| 14 | `src/genie/policy/sql_guard.py:46-116` | 平台授权执行点：行过滤/列掩码靠改写 SQL 实现；`:107` `depth < 2` 时不再施加行过滤 |

**C. 评测 runner 与判定逻辑**

| # | 位置 | 依赖内容 |
|---|---|---|
| 15 | `src/genie/evals/runner.py:74` | `guard = build_guard(agent, services.catalog, services.policy, user_id)`——评测全程用平台 guard |
| 16 | `src/genie/evals/runner.py:86` | 取 `ctx.artifacts[-1]`（本轮最后一条 SQL）作为生成 SQL |
| 17 | `src/genie/evals/runner.py:87-90` | 无 `expected_sql` 即判失败（无 LLM judge） |
| 18 | `src/genie/evals/runner.py:91` | 期望＝`services.backend.execute(guard.rewrite(benchmark.expected_sql))`：**平台 DuckDB 现跑平台 SQL** |
| 19 | `src/genie/evals/runner.py:55-59` | `compare_results`：忽略列名与行序，按 `repr(tuple)` 比较——类型敏感（float/Decimal/文本） |
| 20 | `src/genie/evals/runner.py:16`、`:43-47` | `MAX_ROWS = 20` 只截断展示，不影响判定 |
| 21 | `src/genie/evals/runner.py:124-125` | `accuracy = passed / len(results)` |
| 22 | `src/genie/evals/service.py:36-37`、`:129-152` | 无基准题即 422；逐题写入结果与 `accuracy = passed / len(agent.benchmarks)` |
| 23 | `src/genie/cli.py:225-238` | `genie evaluate` 与 `--min-accuracy` 退出码 |
| 24 | `src/genie/agents/definition.py:23-27`、`:57-66` | `KnowledgeStore` 与 `AgentDefinition` 字段定义（口径字段在数据模型层） |
| 25 | `src/genie/agents/definition.py:97-113` | 加载校验：示例/期望/可信资产 SQL 只过平台 guard，不校验口径 |
| 26 | `src/genie/runtime/services.py:10-17` | `Services.backend` 是平台 `SqlBackend`（DuckDB） |

**D. 写入口径的入口**

| # | 位置 | 依赖内容 |
|---|---|---|
| 27 | `src/genie/actions/agents.py:35`、`:89`、`:217-225`、`:428-432` | `KNOWLEDGE` 四字段；`set_knowledge` 动作可写 `sql_expressions`（动作描述称「指标定义」） |
| 28 | `src/genie/agents/draft.py:28-37` | 新 agent 草稿默认带 `knowledge_store.sql_expressions` 与空 `benchmarks` |
| 29 | `web/src/features/agents/definition.ts:23-27`、`:54`、`:84-97` | 前端定义模型与 `sql_expressions`/`benchmarks` 映射 |
| 30 | `web/src/features/agents/knowledge-section.tsx` | 知识库编辑界面 |
| 31 | `web/src/features/agents/benchmarks-section.tsx:23`、`:51-67` | 基准题编辑（`question` + `expected_sql`） |
| 32 | `web/src/features/agents/test-backend.ts:44-69`、`:166-177`、`:229`、`:249` | 前端测试桩里的 `sql_expressions`/`instructions`/`benchmarks` 夹具与校验 |
| 33 | `web/src/features/agents/evaluations.tsx:39`、`:86-89`、`:192-193` | 评测页：基准题数、可启动条件、按题面回显 `expected_sql` |

**E. 文档与规格**

| # | 位置 | 依赖内容 |
|---|---|---|
| 34 | `docs/agent/configurable-subagent.md:40`、`:44`、`:53` | 字段表把 `sql_expressions` 写成「指标定义」；`benchmarks.expected_sql` 只用于 `genie evaluate` |
| 35 | `docs/agent/README.md:220` | 「评测只做结果集精确比较…8 题通过 7 题」 |
| 36 | `openspec/specs/agent-builder/spec.md:39`、`:95-123` | 「运行评测」「评测历史」需求；`:39` 把「指标定义」列为可增删对象 |
| 37 | `docs/PROJECT.md:31`；`docs/decisions/007-process-and-mode-boundaries.md:66` | 过渡期：平台问数结果不计入 60 题评测与试点验收 |

**结论（事实）**：评测期望、题面、runner、判定逻辑都把平台 `knowledge_store`/`instructions` 当口径来源——期望 SQL 与 `sql_expressions` 逐字对应（`agent.yaml:18` 对 `:72`、`:86`、`:94`、`:106`），runner 在平台 DuckDB 上现跑期望（`runner.py:91`），提示词把同一批口径喂给模型（`context.py:65-68`、`builder.py:69`）。**没有任何一处引用后端 metric view**；平台对后端零 HTTP 调用（`src/`、`tests/`、`web/`、`config/`、`agents/` 无 `METRIC_*` 或 `metric-server` 引用）。

### 5.2 「口径依据改为后端 metric view」需要动的地方（只列，不改）

| 层 | 需要动的地方 | 现状 → 目标 |
|---|---|---|
| 题集 | `agents/sales/agent.yaml:9-30` | `sql_expressions`/`synonyms` 中的口径条目降级为说明性上下文或删除；口径改由后端已发布模型的度量名引用 |
| 题集 | `agents/sales/agent.yaml:32-54`、`:56-67`、`:69-123` | 示例/可信资产/基准的 SQL 改为后端受管查询（或改为静态期望结果） |
| 平台模型 | `src/genie/agents/definition.py:23-27`、`:48-50`、`:57-66` | `KnowledgeStore` 去掉口径职责；`Benchmark` 增加模型/度量/期望结果/分层字段 |
| 平台校验 | `src/genie/agents/definition.py:97-113` | 从「过平台 guard」改为「按后端合同校验」（或直接调用后端编译/受管接口） |
| 提示词 | `src/genie/semantic/context.py:57-91`；`src/genie/runtime/prompts.py:3-23`；`src/genie/runtime/builder.py:69` | 「指标定义 / 业务规则 / 示例 SQL」改为引用后端已发布模型的公开维度与度量名；不再把口径 SQL 喂给模型 |
| 工具 | `src/genie/tools/sql_tools.py:23-37`、`:40-57`、`:135-186` | 智能体路径只保留受管查询工具（按项目经理裁决移除自由 `run_sql`）；`run_trusted_asset` 改为登记查询 |
| 授权 | `src/genie/policy/sql_guard.py:46-116`（尤其 `:107` 的 `depth < 2`） | 行过滤/列掩码移交后端；平台 guard 不再是授权执行点（过渡期冻结） |
| 评测 | `src/genie/evals/runner.py:55-59`、`:74`、`:86-96`、`:124-125` | 期望改为后端受管查询 + 静态期望结果；比较口径按后端 Decimal/文本重钉；不再用平台 guard 与平台 DuckDB |
| 评测服务 | `src/genie/evals/service.py:36-37`、`:129-152`；`src/genie/cli.py:225-238` | 支持分层统计、A/B/C 分列、C 单列不计入门槛 |
| 写入口径 | `src/genie/actions/agents.py:35`、`:89`、`:217-225`、`:428-432`；`src/genie/agents/draft.py:28-37` | 冻结或移除 `sql_expressions` 写入（ADR-007 决策 4/5 对此尚无一致结论，见架构师报告 §(a)） |
| 前端 | `web/src/features/agents/{definition.ts:23-27,54,84-97; definition-schema.ts; knowledge-section.tsx; benchmarks-section.tsx:23,51-67; test-backend.ts:44-69,166-177,229,249; evaluations.tsx:39,86-89,192-193}` | 字段与校验随平台模型改；评测页展示分层与后端模型 |
| 测试 | `tests/test_evals.py:8-22`；`tests/test_api_agents.py`、`tests/test_actions.py`、`tests/e2e/model.py` 中的 `sql_expressions`/`benchmarks` 夹具 | 夹具改为后端口径 |
| 文档/规格 | `docs/agent/configurable-subagent.md:40,44,53`；`docs/agent/README.md:220`；`openspec/specs/agent-builder/spec.md:39,95-123` | 同步字段语义与评测需求 |
| 平台新增 | 平台侧后端 HTTP 客户端（今天不存在） | 身份透传、错误码映射、版本协商（架构师报告已列缺口 8、9） |
| 后端新增 | 为 `sales.*` 三表定义并发布 metric view | 后端今天没有与 demo 三表对应的已发布模型；执行面只有 11 个 lab 模型（`models.rs:12-25`） |
| 命名映射 | 平台中文指标名（`agent.yaml:18-20`）↔ 后端名称 | 后端名称限小写 ASCII（首字符 `a-z`/`_`，其余 `a-z`/`0-9`/`_`）、长度 ≤ `MAX_NAME_BYTES`（`crates/metric-compiler/src/definition.rs:63-68`）——需映射表 |

---

## 6. 重排与切换顺序草案（建议/推断）

### 6.1 分层配比建议

**建议**：60 题按「A 40% / B 35% / C 10% / 回归与边界 15%」配置，即 A 24、B 21、C 6、回归与边界 9；D 标记必须清零后才允许进入验收。

理由（推断）：
- A 是唯一在「身份透传 + `metric-duckdb` 落地后」立刻可验的层，必须占最大份额，否则试点门槛无从计算。
- B 覆盖 demo 销售域的真实业务问题（跨表分组、Top-N、占比、反连接），是产品价值所在；但它依赖「多源执行」这一执行面扩展，配比不宜超过 A。
- C 单列、不计入门槛，避免用新规格的能力撑验收数字。
- 回归与边界（空集、全 NULL、溢出、Decimal 精度、精确去重、排序并列）不考「问数准确率」，考语义正确性；后端已有对应验收先例（`docs/PROJECT.md:94`、`:96`、`:97`、`:107`）。

**门槛口径建议**：试点门槛按「A ∪ B（45 题）准确率 ≥90%」＋「C（6 题）单列报告」＋「回归与边界 9 题全部通过」；不要把 C 与回归题混进 60 题分母。

### 6.2 阶段与前置条件

| 阶段 | 内容 | 前置条件 | 验收指标 |
|---|---|---|---|
| 0 口径依据切换 | 11 条种子与后续 60 题的期望改为「后端模型 + 受管查询 + 静态期望结果」；平台 `sql_expressions`/`instructions` 降级为说明性上下文；冻结平台口径写入 | ADR-007 决策 4/5 会签；跨层 HTTP 合同（身份、错误码、版本）定稿草案；后端为 `sales.*` 发布 metric view | §5.1 的 37 处依赖点中「题集/runner/判定/提示词」四类清零；D 标记题数＝0；平台不再执行 `expected_sql` |
| 1 A 级题试点 | 只放 A 级题（单表、数值/日期维度、字面量过滤、普通聚合）；智能体路径只给受管查询工具 | ① 身份透传切片落地（否则不得切换，`docs/PROJECT.md:33`）；② `metric-duckdb` 只读执行面通过验收并可经 HTTP 合同调用（`docs/PROJECT.md:32`；ADR-007 决策 4 退役条件 1）；③ **许可与策略注入解耦**：行级过滤/列掩码的注入点与执行许可判定（`policy.rs:299-336`）分离，避免为加策略而改许可；④ 物理列类型改造为 decimal/int64/date（`policy.rs:390-400`） | A 级题在受管路径上「编译 → 许可 → 执行」三段全绿；无 `UnsupportedType`/`RowLimit`/`ByteLimit`；与平台 DuckDB 结果差分一致（Decimal 重钉后） |
| 2 结果类型扩展 | 允许 `Utf8`（以及评估是否放开 timestamp/boolean）输出列 | 后端 `specs/` 切片：`numeric.rs:126-141` 输出类型白名单、Doris wire 校验（`emitter.rs:39-69`）、`registered.rs` 的 `bigint_v1` 形状 | 字符串维度分组/排序/NULL 往返一致；中文字面值与排序稳定；不回归现有 int64/decimal/date 合同 |
| 3 多源执行 | 定义层 `source` 的一次等值 JOIN 可执行 | 后端切片：放宽 `policy.rs:304-306`/`:265-270` 的单表约束与 `emitter.rs:102-109` 的单源约束为「多源许可」；动态许可白名单加入 `InnerJoin`/`LeftJoin` 与源级投影（`policy.rs:38-57`）；行列级授权在多源下仍成立 | B 级题全部经 `source` JOIN 走通；与平台 DuckDB 差分一致；多源下的授权与审计无缺口 |
| 4 受管临时 SQL（多表只读） | 新规格（不扩 047b） | 独立规格与安全会签；与自由 SQL 工作区的边界（人写 vs 智能体）定稿 | C 级题单列可执行；不进入试点门槛分母 |
| 5 全量验收 | 60 题（A∪B 45 + C 6 + 回归 9） | 阶段 0—3 完成；LLM judge（若引入）与结果集精确比较的分工定稿 | A∪B ≥90%；回归 9/9；越权 0；停止生成 <5s；审计可导出（团队计划 `:41`） |

### 6.3 哪些题先切（建议）

1. **先切 B6**（唯一重钉后即 A 的题）：它同时验证「定义层时间维度 + 度量 + 字面量日期区间 + date/decimal 输出」这条最短链路。
2. **再切 B7、B8**（非 D 的两题）：口径不依赖平台 `knowledge_store`，可先只做「后端模型定义 + 期望重钉」，不必等口径依据全面切换；B8 同时验证 LEFT JOIN + CASE 的反连接写法。
3. **然后切 B5**（无字符串输出）：验证「定义层派生比例替代 `FILTER`」这一改写模式。
4. **最后切 B1—B4**（D 标记 + 字符串输出）：依赖阶段 0 与阶段 2。
5. **T1 留到阶段 4**（参数化 `LIMIT` 需新规格）。

### 6.4 现状能否支撑「准确率 ≥90%」

**事实**：60 题集不存在，无法对 60 题计数。以现存 11 条种子外推：按原文 A＝0；重钉后 A＝1（B6）；B＝9；C＝1。

**推断**：**不足以支撑。** 理由：
1. 90% 门槛要求 60 题里至少 54 题可评；即使按 §6.1 的配比（A∪B＝45 题），也要求 A∪B 至少 41 题可走后端合同。
2. 今天 A 级供给受三重限制：单表（`policy.rs:304-306`）、输出类型 int64/decimal/date（`numeric.rs:126-141`）、动态许可只覆盖普通聚合（`policy.rs:24-59`）。demo 销售域三张表里，`customers`/`products` 的维度几乎全是 `VARCHAR`，`orders` 除日期外是 `DOUBLE`/`INTEGER`——能进 A 的题基本只有「`orders` 单表的数值/日期聚合」。
3. B 级题今天「编译得过、执行不了」（`emitter.rs:102-109`），在阶段 3 之前不能计入。
4. 统计上（推断）：45 题的 90% 意味着最多错 4 题；单题失败对门槛影响约 2.2 个百分点，评测集噪声会很大，建议同时报置信区间或分阶段门槛。

**补题方向（只给方向，不写题）**：
- 单表 `orders` 的数值/日期聚合：订单数、金额、折扣额、按月/按日趋势、固定日期区间汇总、精确去重客户数（`COUNT DISTINCT`，动态许可允许）。
- 单表 `customers`/`products` 的计数与分组（**需阶段 2** 结果类型扩展）。
- 一次等值 JOIN 的分组聚合：地区×订单数、品类×净销售额、Top-N（`ORDER BY` + `LIMIT`，不用 rank 窗口）、占比（定义层派生比例）、反连接（LEFT JOIN + CASE）（**需阶段 3**）。
- 边界与回归：空集、全 NULL、Decimal 精度与溢出、排序并列、行数/字节上限附近。
- **避免**：相对时间函数（`current_date`/`INTERVAL`，除非走固定计划的期间模式）、`FILTER`、裸聚合、参数化 `LIMIT`、≥2 次 JOIN、相关子查询、窗口排名（动态许可拒 `Rank`）。

---

## 7. 未验证项（需要真正跑代码/跑评测才能确认）

1. **60 题评测集是否存在于仓库之外**（群内文档、owner 本地、其他机器）。本次只核对了本机 11 个工作树、`/tmp`、Orca 附件与暂存目录。
2. **编译器对 11 条 SQL 的实际错误码/阶段/路径**：本文的「首个拒绝点」按 `bind` 检查顺序推断，未运行 `cargo test -p metric-compiler` 或 `metric compile`（`metric compile` 需服务；本机 `/Users/jimmylu/.local/bin/metric` 版本 0.1.0，与 HEAD 的一致性也未验证）。
3. **定义层 `source` JOIN 模型能否通过 `compile`**：包括 B1—B5、B7 的 INNER JOIN 写法与 B8 的 LEFT JOIN + CASE 写法；以及 B8 的语义（无订单客户在 LEFT JOIN 后是否恰好一行）。
4. **动态许可对具体计划的操作集合**：B6 改写后的计划是否落在 `supports_dynamic` 白名单内（尤其定义层 `DATE_TRUNC` 维度与 Decimal 行级减法分别被归到哪个 `Phase`）；`assess_backend` 未运行。
5. **后端执行面对 demo 三表的实际拒绝**：无 Doris/DuckDB 执行面可跑（`metric-duckdb` 不存在，`docs/PROJECT.md:65`、`:130`）；`UnsupportedType`/`Schema`/`ReadBlocked` 均为代码推断。
6. **Decimal 重钉后的期望数值**：demo 为 `DOUBLE`，§2.3 的数值含浮点尾差；后端 Decimal 语义下的期望结果未计算。
7. **时间相关题的锚定流程**：B1/B4/B6 的「上月/最近 30 天/今年」在固定日期字面量下的重钉与回归流程；以及固定计划期间模式（`previous_period`/`rolling_30d`/`ytd`）在评测中的可用性。
8. **平台 runner 改造后的比较口径**：后端受管响应行是文本（`crates/metric-doris/src/text.rs:58`），`compare_results` 的 `repr` 比较（`runner.py:55-59`）是否需要改为类型感知比较，未验证。
9. **平台 `sql_guard.py:107` 的 `depth < 2` 行过滤缺口**：代码事实已核对，但是否可被实际查询利用（与 `config/users.yaml` 的子查询谓词叠加）未验证。
10. **两个演示库副本是否一致**：主仓副本（seed 于 2026-12-24）与 `sec-authz-verify` 副本（文件时间 2026-12-26）未比对；`genie seed` 以当天为锚（`seed.py:20`），内容可能不同。
11. **前端与 openspec 的评测需求是否还有未列出的口径依赖**：本次只按 grep 命中列出（§5.1），未逐文件通读 `web/src/features/agents/*` 与 `openspec/specs/agent-builder/spec.md` 全文。
12. **阶段 2/3 的后端改动量**：结果类型扩展与多源执行的实际切片范围、工作量与回归面未评估。

---

## 附：本文引用的关键文件清单

- 后端编译：`crates/metric-compiler/src/query.rs`、`query/analysis.rs`、`query/ranking.rs`、`sql.rs`、`sql/row.rs`、`sql/temporal.rs`、`sql_source.rs`、`planner.rs`、`lib.rs`、`contract.rs`、`backend/mod.rs`、`backend/emitter.rs`、`backend/requirements.rs`
- 后端执行：`crates/metric-doris/src/policy.rs`、`registered.rs`、`numeric.rs`、`lib.rs`、`text.rs`、`models.rs`、`models/permits.rs`、`src/models/*.json`、`src/items.json`
- 后端服务：`crates/metric-api/src/lib.rs`、`query.rs`、`catalog.rs`、`catalog/managed.rs`；`crates/metric-catalog/src/store/managed/query.rs`；`crates/metric-server/src/binding.rs`；`crates/metric-client/src/lib.rs`
- 后端测试与规格：`crates/metric-compiler/tests/semantic_compile.rs`、`specs/047a-sql-console/spec.md`、`specs/047b-dynamic-sql-policy/spec.md`
- 平台：`agents/sales/agent.yaml`、`src/genie/evals/{runner,service}.py`、`src/genie/agents/{definition,draft}.py`、`src/genie/semantic/context.py`、`src/genie/runtime/{builder,prompts,services}.py`、`src/genie/tools/sql_tools.py`、`src/genie/policy/sql_guard.py`、`src/genie/actions/agents.py`、`src/genie/backends/seed.py`、`src/genie/config/settings.py`、`src/genie/cli.py`、`tests/test_evals.py`
- 前端：`web/src/features/agents/{definition.ts,benchmarks-section.tsx,test-backend.ts,evaluations.tsx,knowledge-section.tsx}`
- 文档：`docs/PROJECT.md`、`docs/decisions/007-process-and-mode-boundaries.md`、`docs/agent/README.md`、`docs/agent/configurable-subagent.md`、`openspec/specs/agent-builder/spec.md`

## 更正（2026-12-26）

种子共 12 条（8 benchmarks + 3 example_sql + 1 trusted_asset），原文「11 条」有误。§4.2 的「B＝9」按其题号实为 10 条，A=1、B=10、C=1。
