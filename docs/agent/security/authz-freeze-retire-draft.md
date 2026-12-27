# 平台侧授权（Python）冻结与退役条款草案

> 用途：给「安全与治理工程师」做会签输入。**只读调研产物 + 条款草案**。状态：草案，随 PR 入库、不合入 main；§9.2 的待裁决项仍未定。
> 调研基线：本工作区 `jimmylu/sec-authz-audit` @ `5412fa8`（Merge PR #7，metric_view 已并入 data_agent）。
> 背景材料：`/Users/jimmylu/orca/workspaces/data_agent/bobtail/docs/agent/architecture/architecture-draft.md`（现状调研，项目经理产出，只读）、`docs/decisions/007-process-and-mode-boundaries.md`（ADR-007，草案待会签）、`docs/PROJECT.md`、`openspec/specs/governance/spec.md`、`docs/agent/README.md`。
> 写法约定：**【事实】**＝在本基线代码里直接读到的，给 `文件路径:行号`；**【推断】**＝由事实推出、但我没有执行验证的；**【未验证】**＝需要跑一次才能确认的；**【实测】**＝另一工作区已执行并记录在 `verification-results.md` 的结果。所有"应被拒绝"的判断都写在 §7 验证清单里，不在本文件里下结论。
>
> **修订（2026-12-26）**：按实测报告 `/Users/jimmylu/orca/workspaces/data_agent/sec-authz-verify/docs/agent/security/verification-results.md`（只读，不改其文件）更正了 §0、§1.6、§1.7、§2.2、§2.3、§3、§4、§7、§8；按项目经理 2026-12-26 采纳的安全侧 12 项裁决与三项待定项重写了 §5.5（冻结门禁口径，基线见 `config/freeze/authz-surface.json`）、新增 §5.6（冻结期收紧修复清单）、§6.1 的 C8 / C9、§10（过渡期部署约束）与附录 A（基线生成脚本）。原有 `文件:行号` 依据全部保留；被实测推翻的表述就地改写并标【实测】，不删除。

---

## 0. 结论速览

| # | 结论 | 性质 |
|---|---|---|
| 1 | 行级过滤与列掩码的唯一执行点是 `src/genie/policy/sql_guard.py` 的 SQL 文本重写；Rust 侧无等价实现 | 事实 |
| 2 | guard 对「解析失败 / 多语句 / 非 SELECT / 表不在白名单 / 表未授权 / 表不在目录」一律**拒绝**（fail-closed）；唯一已知的**静默放行**是 `depth < 2`（`sql_guard.py:107`）导致嵌套策略谓词里的表不加行过滤 | 事实；【实测】`depth = 2` 的表行过滤被丢弃，结果 196 行（应为 129 行），见 §1.6 |
| 3 | 平台用**请求头 `X-User-Id` 自报身份**执行查询，无会话、无令牌、无签名；任何能访问 HTTP 端口的调用方可声明任意已存在用户（含 `alice`）。后端侧无最终用户 impersonation | 事实 |
| 4 | 存在**不经过 guard 的数据读取路径**：DuckDB 元数据读取（`duckdb_backend.tables()`）、agent 定义的完整内容（含 `column_values` 取值字典与可信资产 SQL）、评测结果（含其他身份跑出的行）、旧版 `/api/v1/agents/*` 的进程内消息表 | 事实 |
| 5 | 策略文件（`config/users.yaml`）**任何身份可写**（`policy.*` 动作无特权校验），且 Genie Code 在治理页可调用其中非破坏性动作（`policy.grant_table` 等）而无需用户确认 → 平台侧授权可被最终用户自我提权 | 事实；【实测】`no_access` 的 `dave` 也能 `PUT /api/v1/policy`（200），比"任何已存在身份"更宽 |
| 6 | guard 的负向测试存在（越权表、非 SELECT、多语句、未知身份），但**不覆盖**：`depth >= 2`、表函数（`read_text` 等）、跨身份读取评测结果 / 审计 / 已保存查询、策略自改、Genie Code 提权 | 事实 |
| 7 | 平台审计（JSONL）与 guard 的判定结果之间**没有结构化关联**：拒绝原因只以自由文本进 `summary`，无判定码 | 事实；【实测】"无表名"不成立——表类拒绝的 `summary` 含表名，`parse_error` 与 500 `QUERY_FAILED` 的 `summary` 含查询片段（带 ANSI 转义），见 §2.2 B6 与 `audit-unification-draft.md` §5.2 C8 |
| 8 | 表函数（`read_text` / `read_csv_auto` / `duckdb_tables()` 等）**当前不可利用**：30 余种形状全部 422 `UNKNOWN_TABLE`，但被拒原因是 `fq=""` 不在 `allowed_tables`（`sql_guard.py:80-87`），代码里**没有**针对表函数的显式判定 | 【实测】；"防线是偶然的"是推断，见 §2.2 B11 |
| 9 | agent 定义可被**跨身份改、删**：`bob`、`dave` 都能 `PUT /api/v1/agent-definitions/{id}`（200），`bob` 能 `DELETE`（204，整个 `agents/sales/` 目录被删除） | 【实测】，见 §4.1 R9 |
| 10 | 新旧接口对"缺身份请求头"的状态码不一致：新接口 401 `MISSING_IDENTITY`（`common.py:151-152`），旧接口是框架的 422（无 `code`） | 【实测】，见 §2.3 |

---

## 1. 现状：`policy/sql_guard.py` 与 `policy/service.py` 到底做了什么

### 1.1 `SqlGuard` 的输入输出

【事实】`src/genie/policy/sql_guard.py:34-44`：`SqlGuard(catalog, permissions, allowed_tables, max_rows=1000)`。

- `catalog: dict[str, list[str]]`——表全名 → 列名列表（由 `TableMeta` 降维而来，见 `src/genie/runtime/query.py:11`、`src/genie/tools/sql_tools.py:33`）。
- `permissions: Permissions`——`src/genie/policy/store.py:12-19`：`tables`（fnmatch 模式集合）、`row_filters`（表 → SQL 表达式）、`column_masks`（(表, 列) → SQL 表达式）。
- `allowed_tables: set[str]`——本次调用允许出现的表全名集合（平台级 = 用户可读的全部目录表；agent 级 = `agent.tables`）。
- `max_rows`——行数上限，默认 1000。

【事实】`rewrite(sql) -> str`（`sql_guard.py:46-60`）：输入一条 SQL 文本，输出**重写后的 SQL 文本**（DuckDB 方言，`DIALECT = "duckdb"`，`sql_guard.py:9`）。它不执行、不连数据库；执行由调用方在重写之后做（`src/genie/api/queries.py:38`、`src/genie/tools/sql_tools.py:46`、`src/genie/evals/runner.py:91`）。

【事实】类注释自述「it is the single place where data authorization happens: tools must never call a backend directly」（`sql_guard.py:26-32`）。

### 1.2 SQL 文本重写规则（按代码顺序）

| 步骤 | 位置 | 规则 | 失败行为 |
|---|---|---|---|
| 1 | `sql_guard.py:48-50` | `sqlglot.parse(sql, read="duckdb")` | `SqlglotError` → `SqlGuardError(..., "parse_error")` → **拒绝** |
| 2 | `sql_guard.py:51-52` | 语句数必须恰为 1 | `SqlGuardError("only a single statement is allowed", "multiple_statements")` → **拒绝** |
| 3 | `sql_guard.py:54-57` | 根节点必须是 `exp.Query`（SELECT / UNION / 带 CTE 的查询） | `SqlGuardError(..., "not_readonly")` → **拒绝** |
| 4 | `sql_guard.py:58` | `_apply(tree, depth=0)`：对树中**所有** `exp.Table` 节点（`sql_guard.py:77`，`find_all` 覆盖 JOIN、CTE、子查询、UNION 各层）逐个处理 | 见下 |
| 5 | `sql_guard.py:59` | `_cap_limit(tree)` | 见 §1.5 |
| 6 | `sql_guard.py:60` | `tree.sql(dialect="duckdb")` 生成文本 | — |

单个表的处理（`sql_guard.py:75-116`）：

1. 【事实】`sql_guard.py:76-79`：先收集本节点内所有 CTE 的别名；表名命中 CTE 别名且没有 schema 限定时**跳过**（视为对同查询内 CTE 的引用）。
2. 【事实】`sql_guard.py:80-87`：表全名 `fq = "{db}.{name}"`（无 schema 时就是裸表名）；不在 `allowed_tables` → `SqlGuardError(..., "not_available", fq)` → **拒绝**。
3. 【事实】`sql_guard.py:88-91`：`permissions.allows(fq)`（fnmatch 任意模式命中即通过，`store.py:18-19`）为假 → `SqlGuardError("table {fq} is not authorized for this user", "not_authorized", fq)` → **拒绝**。
4. 【事实】`sql_guard.py:92-94`：`catalog` 里没有该表 → `SqlGuardError(..., "unknown_table", fq)` → **拒绝**。
5. 【事实】`sql_guard.py:95-105`：把基表替换为 `SELECT <逐列> FROM <表>` 子查询；该表的每一列若在 `column_masks` 中，则用 `exp.alias_(parse_one(mask_sql), column)` 替换为掩码表达式并保留列名，否则原样输出列名。
6. 【事实】`sql_guard.py:106-110`：若该表有 `row_filters` 且 `depth < 2`，解析谓词、对谓词递归 `_apply(predicate, depth + 1)`、再 `select.where(predicate)`。
7. 【事实】`sql_guard.py:111-116`：用 `exp.Subquery(this=select, alias=table.alias_or_name)` 原地替换该 `exp.Table` 节点。

【事实】重写后基表**永远**变成显式列清单的子查询，因此 `SELECT *`、JOIN、CTE、子查询、UNION 都统一受同一套过滤/掩码约束（与 `tests/test_sql_guard.py:50-63`、`tests/test_tools.py:49` 的断言一致）。

### 1.3 行级过滤的具体语义

【事实】

- 过滤条件来自组定义，按组取**并集（OR）**：`store.py:58-59` 收集、`store.py:64-66` 用 `" OR ".join(f"({sql})" ...)` 合并。`config/users.yaml` 的注释与 `store.py:23-27` 的类注释一致：「一个用户属于多个组时，表与行取并集」。
- 过滤是**按基表**注入的 WHERE，不是按结果集；注入点在基表子查询内部（`sql_guard.py:110`），因此对同一张表的任意引用（JOIN 两侧、CTE、子查询、标量子查询）都生效。
- 策略里没有为某张表配置行过滤时，该表**不加任何过滤**（`sql_guard.py:106-107` 的 `predicate_sql` 为空即跳过）——这是设计而非缺陷，但意味着"表权限"与"行过滤"是两件独立的事。
- 谓词里引用的其它表同样要过 `allowed_tables` 与 `permissions.allows`（递归进入 `_apply`），且会带上它们自己的行过滤/掩码。**若策略谓词引用了用户无权读取的表，整条查询被拒绝**（fail-closed）。
- 谓词与掩码表达式在**重写时**才解析（`sql_guard.py:98`、`sql_guard.py:108`），且这两处 `parse_one` **没有包在 try 里**：表达式非法时抛 `SqlglotError`（不是 `SqlGuardError`），调用方只捕获 `SqlGuardError`（`src/genie/api/queries.py:30`、`src/genie/tools/sql_tools.py:43`）→ 结果是 500 / `ERROR:` 文本，**查询不执行**（仍是拒绝，但错误分类不正确）。策略保存时的校验（`policy/service.py:50-64` 的 `_is_expression`）保证从治理页写入的表达式可解析；手工改 `config/users.yaml` 可绕过该校验。

### 1.4 列掩码的具体语义

【事实】

- 掩码按 (表, 列) 生效，替换的是**基表子查询里的那一列**（`sql_guard.py:95-105`），因此任何引用（`SELECT phone`、`WHERE phone LIKE ...`、`GROUP BY phone`、JOIN 键）看到的都是掩码后的值。
- 多组掩码同一列时，**先出现的组胜出**（`store.py:60-61` 的 `masks.setdefault`），与类注释「a column masked by any group stays masked」不冲突，但"用哪一个掩码"是隐式选择。
- 掩码**不受 `depth` 限制**：即使 `depth >= 2`，掩码仍然注入（只有行过滤受 `depth < 2` 约束，`sql_guard.py:107`）。

### 1.5 行数上限

【事实】`sql_guard.py:62-73`：

- 读取根节点的 `LIMIT`；能解析为整数字面量则记为 `current`，否则（`LIMIT ALL`、非字面量）记为 `None`。
- `current is None or current > max_rows` 时 `tree.limit(self.max_rows)`——即**没有 LIMIT 或 LIMIT 超过上限都会被收紧**；小于上限的原样保留。
- 各调用点传入的上限：平台 SQL 工作区 `cap + 1`（`src/genie/actions/sql.py:105`，`cap = settings.max_rows = 1000`，`src/genie/config/settings.py:22`）；仪表盘 `cap + 1`（`src/genie/dashboards/service.py:31`）；目录样例 `limit ≤ 100`（`src/genie/api/routers/catalog.py:109-121`）；智能体工具 `MAX_ROWS = 1000`（`src/genie/tools/sql_tools.py:20`）。
- 【推断】`cap + 1` 的用意是"多取一行判断是否被截断"（`actions/sql.py:117-119` 的 `truncated`），因此**实际下发给数据库的上限是 1001 行**，不是 1000。【实测】成立：64 万行的交叉连接无 LIMIT 时下发 `LIMIT 1001`、返回 `row_count: 1000`、`truncated: true`；显式 `LIMIT 1001` 同样 `truncated: true`；`LIMIT 1000` 则 `truncated: false`。

### 1.6 `depth < 2` 的确切含义与位置

【事实】位置：`src/genie/policy/sql_guard.py:107`——`if predicate_sql and depth < 2:`。

【事实】`depth` 只在两处产生：用户查询进入时 `depth=0`（`sql_guard.py:58`）；策略谓词递归时 `depth + 1`（`sql_guard.py:109`）。用户 SQL 里的表**一律在 depth=0** 被处理（`find_all` 一次取出全部 `exp.Table`，`sql_guard.py:77`），所以用户无法通过写嵌套子查询把 `depth` 推高。

【推断，实测已确认】由此得到 `depth < 2` 的确切含义：**只有"出现在策略行过滤谓词里的表"才会进入 depth ≥ 1；只有"出现在某个策略谓词所引用的表的策略谓词里的表"才会进入 depth = 2，而 depth = 2 的表不加行过滤（静默跳过），掩码与授权检查仍然生效。** 触发它需要策略作者写出两层嵌套的谓词（例如组 A 给 `sales.orders` 写 `customer_id IN (SELECT id FROM sales.customers ...)`，同时组 B 给 `sales.customers` 写一个引用第三张表的谓词）。

【事实】随仓库发布的 `config/users.yaml` 不会触发：`sales_east` 的 `sales.orders` 过滤引用 `sales.customers`（depth=1），而 `sales.customers` 的过滤是 `region = 'east'`（不含表）。

【实测】`depth = 2` 的行为已确认（`verification-results.md` §2.1）：临时给策略加一条三层链 `customers`(depth 0) → `orders`(depth 1) → `products`(depth 2)，以 `bob` 身份查询——`sales.products` 在 depth 0 时 5 行、depth 1 时 201 行（过滤都生效），depth 2 时 `sales.customers` 返回 **196 行，而过滤生效应为 129 行**；重写后的 SQL 里 `sales.products` 子查询没有 `WHERE (category = '饮料')`。掩码与授权检查在 depth 2 仍然生效（`sql_guard.py:107` 只约束行过滤）。**这是确认的静默行过滤绕过**，触发条件是策略作者写出两层嵌套谓词；随仓库的 `config/users.yaml` 不触发。

【事实】修法不能简单去掉深度限制：谓词互相引用时 `self._apply(predicate, depth + 1)`（`sql_guard.py:109`）会无限递归。修复需要**环检测**（对「表 → 引用它的谓词 → 谓词里的表」这条链做已访问集合，命中环时拒绝该查询而不是静默跳过），并配一条负向测试。归入 §5.6 第 2 项。

### 1.7 失败时是拒绝还是放行（汇总）

| 情形 | 行为 | 依据 |
|---|---|---|
| SQL 无法解析 | 拒绝（422 `QUERY_REJECTED` / 工具返回 `ERROR:`） | `sql_guard.py:49-50`；`api/queries.py:12-17,30-31` |
| 多语句 | 拒绝 | `sql_guard.py:51-52` |
| 非 `exp.Query`（DELETE/UPDATE/CREATE/ATTACH/PRAGMA…） | 拒绝 | `sql_guard.py:54-57` |
| 表不在 `allowed_tables` | 拒绝（表在目录里 → 403 `FORBIDDEN`；不在目录 → 422 `UNKNOWN_TABLE`） | `sql_guard.py:81-87`；`api/queries.py:12-17` |
| 表未授权 | 拒绝（403 `FORBIDDEN`） | `sql_guard.py:88-91` |
| 表不在 guard 的 catalog | 拒绝 | `sql_guard.py:92-94` |
| 掩码/谓词表达式解析失败 | 查询不执行，但抛未分类异常（500） | `sql_guard.py:98,108` |
| 表没有配置行过滤 | **放行**（设计） | `sql_guard.py:106-107` |
| `depth >= 2` 的表 | **行过滤静默不注入**（掩码与授权仍生效）；【实测】确认，196 行 vs 应有 129 行 | `sql_guard.py:107` |
| FROM 里的表函数（`read_text` / `duckdb_tables()` 等） | 拒绝，但**机制是偶然的**：sqlglot 把它解析成 `exp.Table(this=Anonymous)`，`table.name` 为空串，`fq=""` 不在 `allowed_tables` → `not_available`；代码里没有显式判定 | `sql_guard.py:77,80-87`；【实测】30 余种形状全部 422 `UNKNOWN_TABLE` |
| FROM 项没有 `exp.Table` 节点（`unnest([1,2])`、`(VALUES (1),(2)) AS t(x)`）与纯标量语句 | **放行**（不涉及任何表数据）；【实测】`SELECT version()` 返回 200。当前 DuckDB 2.0.1 + 已装扩展下没有可利用的标量读文件函数，但这是环境事实而非代码保证 | `sql_guard.py:54,77` |
| `LIMIT` 缺失或超限 | 收紧到上限（不放行） | `sql_guard.py:62-73` |

### 1.8 `policy/service.py` 做了什么

【事实】它是治理页看到的策略文件视图：读（`service.py:235-236`）、整份保存（`238-243`）、单项变更（`245-252`）、原子写 + 立即热替换（`254-262`：`write_atomic` 后 `self._services.policy.replace(document)`）、效果预览（`264-286`）。校验（`validate_policy`，`service.py:92-186`）：

- 组名与用户名必须匹配 `^[a-z0-9][a-z0-9_-]{0,63}$`（`service.py:24`）；
- 表权限是**模式**，必须至少命中目录里的一张表（`service.py:127`）；
- 行过滤必须指名一张目录里的表，且 SQL 必须是"能作为 `SELECT 1 WHERE <sql>` 的整个 WHERE 子句解析"的表达式（`service.py:50-64,138-143`）；
- 列掩码必须指名目录里存在的表与列，SQL 同上（`service.py:155-164`）；
- 用户只能引用已存在的组（`service.py:179-181`）；未知字段被拒（`service.py:74-77,103,123,177`）；
- 校验失败 → `PolicyInvalid` → 422 `VALIDATION_ERROR`，**不写文件**（`service.py:43-47,184-185`）。

【事实】`service.py:26` 写入文件的头注释明写「演示级策略，未接入真实认证」；`src/genie/api/routers/policy.py:14` 的 `DEMO_NOTICE` 明写「任何用户都可以编辑策略」。

【事实】`PolicyFiles`（`service.py:289-303`）把策略文件当作可撤销资源接入修订栈：`put` 走 `save`，`delete` 恒返回 `False`。

### 1.9 权限合成（`policy/store.py`）

【事实】`permissions(user)`（`store.py:51-68`）：遍历用户所属组 → `tables` 取并集、`row_filters` 按表收集后 OR 合并、`column_masks` 按 (表,列) 先到先得；`allows` 用 `fnmatch`（`store.py:18-19`），因此 `sales.*` 命中 `sales.orders`；未知用户抛 `UnknownUser`（`store.py:42-46`）。

---

## 2. 全部调用点与绕过路径

### 2.1 经过 guard 的路径

| # | 入口（HTTP / 进程内） | 到 guard 的链路 | 身份来源 | 可被最终用户触发 |
|---|---|---|---|---|
| G1 | `POST /api/v1/queries/execute` | `routers/queries.py:44-49` → 动作 `sql.run` → `actions/sql.py:105` `run_query` → `api/queries.py:29` `guard_for(...).rewrite` | `current_actor`（`X-User-Id`） | 是 |
| G2 | `POST /api/v1/queries/generate` | `routers/queries.py:53-59` → `sql.generate` → `actions/sql.py:173` `check_query`（只校验不执行） | 同上 | 是 |
| G3 | `POST /api/v1/dashboards/{id}/data`、`POST /api/v1/dashboards/{id}/widgets/{widget_id}/data` | `routers/dashboards.py:171-179,118-128` → `dashboards/service.py:31` `run_query(inject(widget.sql, active), cap+1)` | 同上（**查看者**身份） | 是 |
| G4 | 仪表盘组件保存（`dashboard.add_widget` / `update_widget`） | `actions/dashboards.py:100-113` `_check_widget` → `check_query`（保存时校验，不执行） | 同上（**保存者**身份） | 是 |
| G5 | `GET /api/v1/catalog/tables/{table}/sample` | `routers/catalog.py:109-129`：先 `_readable`（`41-49`，403），再两次 `run_query`（样例 + `COUNT(*)`） | 同上 | 是 |
| G6 | 问数（`/api/v1/chat/*`，SSE） | `chat/service.py:268-281` → `one/router.py` 或 `runtime/builder.py:70` → 工具 `run_sql`（`tools/sql_tools.py:154-161`）/ `run_trusted_asset`（`163-184`）→ `build_guard` + `_run` | `GenieContext.user_id` = `actor.user_id` | 是 |
| G7 | 旧版 `POST /api/v1/agents/{id}/conversations`、`POST /api/v1/one/ask`、`POST /api/v1/agents/{id}/agent-mode` | `api/app.py:154-267` → `build_agent` / `build_router` → 同 G6 的三个工具 | `current_user`（`app.py:128-132`，`X-User-Id`） | 是 |
| G8 | Genie Code（`/api/v1/code/*`，SSE） | `code/agent.py:147-165` 把动作转成工具 → `run_action`（`code/agent.py:107-144`）→ `ActionRegistry.invoke` → 与 G1–G5 相同的动作 | `Actor(actor.user_id, GENIE_CODE)`（`code/service.py:154,390`） | 是 |
| G9 | 评测（`POST /api/v1/agent-definitions/{id}/evaluations`） | `evals/service.py:28-70`（先 403 校验身份可访问该 agent）→ `evals/runner.py:74,91` `build_guard` + `guard.rewrite(expected_sql)` → `backend.execute` | `actor.user_id` | 是 |
| G10 | 智能体定义校验 | `agents/definition.py:97-113`：用 `SqlGuard` + `Permissions(tables={"*"})` 只做"单条只读 + 只引用本 agent 的表"校验，**与用户无关** | 无 | 间接（保存定义时） |
| G11 | 终端会话（`genie` / `genie one` / `genie agent` / `genie ask`） | `cli.py:32-37,154-184` `--user` → `session/loop.py` → 同 G6 的工具 | 命令行 `--user`（默认 `alice`，`session/startup.py` 的 `DEFAULT_USER`） | 否（本地进程） |
| G12 | `genie evaluate` | `cli.py:225-238` → `evals/runner.py:113-121` `run_benchmarks` | 【事实】`evals/runner.py:117` `user_id: str = "alice"`，CLI 未传 user → 以 `alice` 跑 | 否（本地进程） |

### 2.2 不经过 guard 的 SQL 执行 / 数据读取路径

| # | 路径 | 做了什么 | 是否可被最终用户触发 | 风险分类 |
|---|---|---|---|---|
| B1 | `src/genie/backends/duckdb_backend.py:60-73` `tables()` | 直连 DuckDB 读 `duckdb_tables()` / `duckdb_columns()`，构成 `services.catalog`（全量表与列、注释） | 间接：经 `/api/v1/catalog/*`（**已按权限过滤**，`routers/catalog.py:51-107`）、经 agent 定义（见 B3） | 无风险（目录接口已过滤）；元数据本身无过滤 |
| B2 | `src/genie/backends/duckdb_backend.py:33-58` `execute()` | 任意 SQL 的只读执行器（`read_only=True`、10s 超时）。**它本身不做任何授权**，完全依赖调用方先重写 | 是（经 G1/G3/G5/G6） | 结构性风险：guard 是唯一防线，`execute` 无兜底 |
| B3 | `GET /api/v1/agent-definitions/{id}` | `routers/agents.py:75-83` 返回 `agent.model_dump()`：**含 `tables`、`example_sql`、`trusted_assets[].sql`、`benchmarks[].expected_sql`、`knowledge_store.column_values`（取值字典）**，仅附 `accessible` 标记，不做裁剪 | 是（任何已存在身份） | 可被越权利用（元数据/取值泄露，量级小） |
| B3' | `PUT` / `DELETE /api/v1/agent-definitions/{id}` | `routers/agents.py:85-103`：只校验定义是否存在，**不校验归属**；`DELETE` 直接删掉 `agents/<id>/` 整个目录 | 是 | **可被越权利用**（跨身份改写 / 破坏），见 §4.1 R9；【实测】`bob`、`dave` 的 `PUT` 均 200，`bob` 的 `DELETE` 204 且随后 `GET` 404 `unknown agent: sales` |
| B4 | `GET /api/v1/agent-definitions/{id}/evaluations`、`/evaluations/{eid}` | `routers/agents.py:163-181` 只校验 agent 存在，**不校验评测归属**；`evals/runner.py:20-33` 的 `BenchmarkResult` 含 `rows` / `expected_rows`（`as_dict` 里各截断到 20 行，`evals/runner.py:34-49`） | 是 | **可被越权利用**（读到别人身份跑出的数据行） |
| B5 | `GET /api/v1/queries`、`GET /api/v1/queries/{id}` | `routers/queries.py:123-146` 列出/打开**所有**已保存查询（不按 owner 过滤；只有改/删校验 owner，`actions/sql.py:196-199`） | 是 | 可被越权利用（SQL 文本泄露表名、列名、口径） |
| B6 | `GET /api/v1/audit` | `routers/audit.py:16-32` 任何已存在身份可读**全部**审计条目（含他人动作与 `summary`；行过滤类 `summary` 含策略 SQL 原文，`actions/governance.py:176`） | 是 | 可被越权利用（审计与策略内容泄露）；【实测】表类拒绝的 `summary` 含表名（`表不存在：sales.nope`、`无权访问表 sales.orders`），`parse_error` 与 500 `QUERY_FAILED` 的 `summary` 含查询片段（带 ANSI 转义）——草案 §0 第 7 条原先写的"无表名"不成立 |
| B7 | 旧版 `GET /api/v1/agents/{id}/conversations/{cid}/messages/{mid}` | `app.py:198-206`：只校验"当前身份可访问该 agent"，**不校验消息归属**；消息体含 `sql`、`columns`、`rows`（`app.py:182-188`）。消息存在进程级字典 `messages`（`app.py:88`） | 是（需知道 `message_id`，`uuid4().hex`，不可枚举） | 可被越权利用（缺少归属校验，靠随机 ID 兜底） |
| B8 | 策略编辑：`PUT /api/v1/policy` | `routers/policy.py:29-38` → 动作 `policy.save` → `actions/governance.py:214-225`：整份覆盖 `config/users.yaml` 并热替换；**无任何特权校验**。这是**唯一**能改策略的 REST 路由（`GET /api/v1/actions` 只做 `describe`，`routers/actions.py:11-20`，没有通用动作调用接口） | 是 | **可被越权利用**（自我提权：给自己组加 `sales.*`、加用户、改组）；【实测】`no_access` 的 `dave` 也是 200，且整份覆盖会丢掉原文件注释；可观测的提权是 §7 #17（造新用户）与 #18（改自己的组 → 800 行 + 明文手机号），#16 按原写法看不出提权 |
| B9 | Genie Code 在治理页 | `code/service.py:311-313` 把该页全部动作（含 13 个 `policy.*`）作为工具（`code/agent.py:147-165`）；只有 `destructive` 动作需要用户确认（`code/agent.py:118-126`），而 `policy.grant_table` / `add_row_filter` / `add_column_mask` / `set_user_groups` / `add_user` / `add_group` **未标 `destructive`**（`actions/governance.py:258-350`）→ **无需确认即可执行**。这些细粒度动作没有 REST 路由，**只有 Genie Code 能调用** | 是（页面摘要 `context.summary` 会进模型提示词，`code/service.py:39-52`） | **可被越权利用**（提示注入 → 模型自动改策略） |
| B10 | `genie seed` | `backends/seed.py:28-50` 建库写数据 | 否 | 无风险 |
| B11 | 表函数（如 `read_text('…')`、`read_csv_auto('…')`、`duckdb_tables()`） | 【实测】**当前不可利用**：以 `dave` 与 `bob` 身份，30 余种形状（`read_text` / `read_csv` / `read_csv_auto` / `read_blob` / `read_json_auto` / `duckdb_tables` / `duckdb_columns` / `duckdb_views` / `pragma_*` / `glob` / `range` / `query` / `query_table` / `information_schema.tables`，以及子查询、CTE、JOIN、标量子查询、`WHERE IN`、别名、`UNION ALL`、`LATERAL`、`main.` 前缀、加引号、CTE 同名遮蔽等 15 种结构变体）**全部 422 `UNKNOWN_TABLE`，没有任何文件内容返回**。被拒机制：sqlglot 把 FROM 里的表函数解析成 `exp.Table(this=Anonymous)`，`table.name` 为空串，`sql_guard.py:80` 拼出 `fq=""`，`""` 不在 `allowed_tables` → `SqlGuardError(not_available, table="")` → `api/queries.py:14-15` 因 `""` 不在目录里映射成 422 | 【实测】是（经 G1） | **降级**：不是可被越权利用的缺口，不阻塞发布；改为"防线是偶然的"缺陷——代码里没有针对表函数的显式判定，若将来 `allowed_tables` 的来源变化（通配、把 CTE 名并入）这条防线会无声消失。补显式拒绝 + 负向测试见 §5.6 第 1 项 |
| B12 | 三段式表名 `catalog.schema.table` | 【事实】`sql_guard.py:80` 只用 `table.db` 与 `table.name` 拼 `fq`，**忽略 catalog 部分**；`catalog.schema.table` 会被当作 `schema.table` 校验 | 【实测】`bob`：`memory.sales.orders` / `data.sales.orders` → 500 `QUERY_FAILED`（`schema "memory.sales" does not exist`）；`demo.sales.orders`（本库真实 catalog 名）→ 200、219 行，行过滤与掩码照常注入；`dave`：`memory.sales.orders` → 403 `FORBIDDEN`。`ATTACH` 被拒（`sql_guard.py:54`） | 过渡期演示（名称解析口径不一致）；`demo.` 前缀当前可用，补 catalog 判定会拒绝它——见 §5.6 第 5 项（需产品负责人确认） |

### 2.3 身份

【事实】

- 平台执行查询的身份 = **请求头 `X-User-Id` 声明的用户**。解析点在 `src/genie/api/common.py:148-157`（新接口）与 `src/genie/api/app.py:128-132`（旧接口）。**没有会话、没有令牌、没有签名、没有密码**。
  - 新接口（`common.py:151-152`）：缺失 → 401 `MISSING_IDENTITY`；不在 `config/users.yaml` → 401 `UNKNOWN_USER`（`common.py:154-156`）；否则 `Actor(user_id, kind="user")`。
  - 旧接口（`app.py:128-132`）：`current_user` 用 `Header(...)` 声明依赖，**缺失请求头时由框架的请求校验返回 422、响应体 `{"detail": [{"type": "missing", "loc": ["header", "x-user-id"]}]}`、没有 `code`**（`common.py:73-76` 把旧接口的 `RequestValidationError` 交给框架默认处理器）；未知用户 → 401 `UNKNOWN_USER`（`app.py:132`）。草案原先写的"旧接口缺失 → 401 `MISSING_IDENTITY`"【实测】不成立：两种接口对缺失身份的状态码不一致，且旧接口的 422 无法按码判定——`audit-unification-draft.md` §4.2 原则 2 要求 401 / 403 / 422 / 5xx 全部进审计，这条 422 必须能落到 `unauthenticated` / `authn` / `missing_identity`。
- 权限对象由平台自己算：`Platform.permissions(actor)` → `services.policy.permissions(policy.user(user_id))`（`common.py:124-128`）。
- `Actor.kind` 只有两种：`user` 与 `genie-code`（`policy/identity.py:6-8`）；Genie Code 携带**同一个 `user_id`**（`code/service.py:154,390`），即"代该用户执行"，不是 impersonation 别人。
- 平台对后端**零 HTTP 调用**（`src/`、`tests/` 中无 `METRIC_*`、无 `/v1/assets`；与架构草案 §2.5 一致），因此不存在"平台用共享令牌 impersonate 用户调后端"的现状。
- 后端侧：目录路由按身份 Bearer 认证（`crates/metric-catalog/src/lib.rs:109-121,296-333`，令牌 SHA-256 摘要存内存），身份带 `workspace/actor/write/access/managed/sources`；查询路由只有**单一共享 Bearer**（`crates/metric-api/src/query.rs:20-34`）。后端唯一"代他人操作"的能力是受管查询的 `cancel_others`（`crates/metric-catalog/src/store/managed/governance.rs:150-160` 的 `delegate && principal.managed.cancel_others`），与最终用户身份无关。

【事实】结论：**平台当前不存在任何"最终用户 impersonation"实现**；它不是 impersonate，而是"直接以自报身份执行"。这既是现状事实，也是 ADR-007 决策 3 所说"平台不得用共享身份代替用户身份，也不得自行实现等价的权限判定"的偏离点（现状是平台自建判定）。

---

## 3. 测试与门禁覆盖

【事实】覆盖 guard 的测试：

| 文件 | 覆盖内容 |
|---|---|
| `tests/test_sql_guard.py` | 非 SELECT / 多语句 / 不存在的表 / 未限定表名 / 语法错误 → 拒绝（26-41）；未授权表 → `not authorized`（44-46）；JOIN 上的行过滤 + 掩码 + `LIMIT 1000`（50-57）；CTE 内的行过滤（60-63）；无过滤用户得到普通子查询（65-70）；保留更小 LIMIT（73-75）、收紧更大 LIMIT（78-80） |
| `tests/test_tools.py` | 工具恰为三个（27）；`run_sql` 应用用户策略（31）、alice 无过滤（42）、CTE/子查询形状（49）、未授权表拒绝（86）、写操作拒绝（94）、未知用户（110）、`describe_table`（116-128）、可信资产应用策略（138）、参数类型校验（147-201）、行数上限（202） |
| `tests/test_policy.py` | 未知用户、alice 全量、bob 过滤 + 掩码、两组行并集、随仓库策略文件可加载 |
| `tests/test_api_policy.py` | 策略读写、增删用户组、非法策略被拒且不写、效果预览、保存被审计（245）、重复用户名 409（259） |
| `tests/test_api_queries.py` | 写/多语句被拒（92）、越权表 403（109）、不存在表、过滤与掩码生效（123）、超时、行数截断、未知身份 401（169）、历史按身份隔离、他人保存的查询可打开不可改（270-283） |
| `tests/test_api_catalog.py` | 目录列表/搜索/补全不泄露无权表（55-121）、表详情 403（146）、样例遵守行过滤（182）与列掩码（192）、样例越权 403（212） |

【事实】**没有**覆盖的语义（负向 / 越权）：

1. `depth >= 2` 时行过滤被跳过（`sql_guard.py:107`）——无任何测试。【实测】行为已确认（196 行 vs 129 行），仍无测试。
2. 表函数（`read_text` / `read_csv_auto` / `duckdb_*()`）——无测试。【实测】当前全部被拒（偶然 fail-closed），仍无测试；`sql_guard.py` 里没有显式判定可测。
3. 三段式表名的 catalog 部分被忽略（`sql_guard.py:80`）——无测试。【实测】`demo.` 前缀可用且过滤照常注入，`memory.` / `data.` 前缀 500。
4. 掩码/谓词表达式解析失败时的错误分类（`sql_guard.py:98,108`）——无测试。【实测】是 500 `ACTION_FAILED`，查询未执行。
5. 任何身份可写策略（B8）——**没有"应被拒绝"的测试**，因为现状不拒绝；`tests/test_api_policy.py` 全部用 `alice`。【实测】`dave`（`no_access`）也能写。
6. Genie Code 调用非破坏性 `policy.*` 动作无需确认（B9）——无测试。【实测】五个动作全部 `destructive:false`、无确认执行（用假模型在进程内验证）。
7. 跨身份读取评测结果（B4）、审计（B6）、已保存查询（B5）、旧版消息（B7）、agent 定义全文（B3）——无测试。【实测】全部复现。
8. 平台侧授权与后端语义的一致性——不存在（两套实现无共享语义模型，见架构草案 §5.2）。
9. agent 定义的跨身份改 / 删（B3'）——无测试。【实测】复现，见 §4.1 R9。
10. 旧接口缺身份请求头返回 422 且无 `code`（§2.3）——无测试。

【事实】门禁：`scripts/check.py` 九阶段只管 Rust；Python 侧只有 `ruff` + `pytest`；CI 的 `changes` 路径过滤不含 `docs/`、`openspec/`。**没有任何门禁**检查"平台不得自建授权执行点"或"平台不得直连数据库"（与架构草案 §2.4、§5.9 一致）。

【事实】本轮已产出授权门禁的**基线** `config/freeze/authz-surface.json`（生成说明见同目录 `authz-surface.README.md`，口径见 §5.5）；门禁的**常驻实现**与 `gates.json` / `config/freeze/exceptions.json` 尚未落地——落地前基线只是一份可复核的快照。

---

## 4. 已知缺口与风险分类

### 4.1 可被越权利用（现状即可被最终用户触发）

| # | 缺口 | 依据 | 影响 |
|---|---|---|---|
| R1 | 身份自报：`X-User-Id` 无认证，任意声明已存在用户 | `api/common.py:148-157`；`api/app.py:128-132` | 任何人可读取 `alice` 的全部数据；审计记为 `alice` |
| R2 | 策略可被任何身份改写（`PUT /api/v1/policy` 整份覆盖，含自我授权、新增用户） | `routers/policy.py:29-38`；`actions/governance.py:214-225` | 平台侧授权体系整体失效；`users.yaml` 是唯一真相且可被改。【实测】`no_access` 的 `dave` 也是 200；整份覆盖丢掉原文件注释；审计 `summary` 只有"保存策略"、看不出改了什么 |
| R3 | Genie Code 可无确认地改策略（细粒度 `policy.*` 动作只有 Genie Code 能调用） | `code/service.py:311-313`；`code/agent.py:118-126,147-165`；`actions/governance.py:258-350` | 提示注入（页面摘要、标题、表注释）→ 自动提权 |
| R4 | 评测结果跨身份可读（含数据行） | `routers/agents.py:163-181`；`evals/runner.py:39-47` | 读到他人身份视图的数据行。【实测】`dave`（对该 agent 完全无权）也能读 `alice` 的评测结果；`GET` 侧连 `_accessible` 都不校验 |
| R5 | 审计全量可读 | `routers/audit.py:16-32` | 他人行为与策略 SQL 泄露 |
| R6 | 已保存查询、agent 定义全文跨身份可读 | `routers/queries.py:123-146`；`routers/agents.py:75-83` | 表名、列名、口径、取值字典泄露 |
| R7 | 旧版消息接口缺归属校验 | `api/app.py:198-206` | 已知 `message_id` 时可读他人 SQL 与行。【实测】`conversation_id` 换成随机值仍是 200（只按 `message_id` 查）；不带请求头是 422 而不是 401 |
| R9 | **agent 定义可被跨身份改、删**：`PUT` / `DELETE /api/v1/agent-definitions/{id}` 无归属校验 | `routers/agents.py:85-103`（`DELETE` 删掉 `agents/<id>/` 整个目录） | 【实测】`bob` 的 `PUT` 200（`agents/sales/agent.yaml` 被改写，diff 158+/101-）、`dave` 的 `PUT` 200、`bob` 的 `DELETE` 204 且随后 `GET` 404 `unknown agent: sales`。这是跨身份的**写 / 破坏**动作，不是 R6 那种"量级小的元数据泄露"；原草案 §4.1 没有单列 |

> R8（表函数）已按【实测】从本表移出，降级为 §4.2 的 T10：当前不可利用，不阻塞发布。

### 4.2 仅过渡期演示（不是越权，但会误导或限制迁移）

| # | 缺口 | 依据 |
|---|---|---|
| T1 | **【实测·升级】确认的静默行过滤绕过**：`depth < 2` 使嵌套策略谓词里的表不加行过滤（196 行 vs 应有 129 行）。触发条件是策略作者写两层嵌套谓词，随仓库的 `users.yaml` 不触发；一旦触发是**无声**的 | `sql_guard.py:107`（`depth + 1` 在 `:109`）；实测见 `verification-results.md` §2.1。修法需环检测，见 §5.6 第 2 项 |
| T2 | 掩码/谓词解析失败抛未分类异常 | `sql_guard.py:98,108` |
| T3 | 三段式表名忽略 catalog | `sql_guard.py:80` |
| T4 | 多组掩码同一列时"先到先得" | `store.py:60-61` |
| T5 | 实际下发上限是 `max_rows + 1`（1001）。【实测】成立；并多一条功能缺陷：非字面量的较小 LIMIT（`LIMIT 3+2`、`LIMIT NULL`）会被**放大**到 1001（用户要 5 行、平台给到 1001 行），非安全问题 | `actions/sql.py:105`；`dashboards/service.py:31`；`sql_guard.py:62-73` |
| T6 | `describe_table` 只校验 `agent.tables`，不校验用户权限；语义上下文 `select_context` 也不按权限裁剪 | `tools/sql_tools.py:144-152`；`semantic/context.py:26`（`docs/agent/README.md:224` 已自认） |
| T7 | `genie evaluate` 固定以 `alice` 跑 | `evals/runner.py:117`；`cli.py:225-238` |
| T8 | 平台 SQL 路径是文本重写，与后端逻辑计划语义不共享，两套实现无法互相验证 | 架构草案 §5.2 |
| T9 | 文档把平台 guard 描述为"数据授权是独立的确定性层"，未标注过渡态 | `docs/agent/README.md:13`（架构草案 §5.10） |
| T10 | **【实测·降级】表函数**：当前不可利用（30 余种形状全部 422 `UNKNOWN_TABLE`），但拒绝是偶然的——`fq=""` 不在 `allowed_tables`，代码里没有显式判定 | `sql_guard.py:54,77,80-87`；`api/queries.py:14-15`；实测见 `verification-results.md` §2.3。补显式拒绝 + 负向测试见 §5.6 第 1 项 |
| T11 | FROM 项没有 `exp.Table` 节点（`unnest`、`VALUES`）与纯标量语句直接放行 | `sql_guard.py:54,77`；【实测】`SELECT version()` 返回 200。当前 DuckDB 2.0.1 + 已装扩展下没有可利用的标量读文件函数，但这是环境事实而非代码保证，应写进冻结条款 |

### 4.3 无风险

| # | 项 | 依据 |
|---|---|---|
| N1 | DuckDB 连接只读 + 语句级超时 | `duckdb_backend.py:30-31,47-54` |
| N2 | guard 的解析/多语句/非 SELECT/白名单/授权检查全部 fail-closed | `sql_guard.py:46-94` |
| N3 | 目录列表、搜索、补全、表详情、样例都按身份过滤 | `routers/catalog.py:41-107,109-129` |
| N4 | 仪表盘取数按**查看者**身份重新过 guard（不是保存者身份） | `dashboards/service.py:31` → `api/queries.py:29` |
| N5 | 智能体工具只有三个，且都经 guard；deepagents 内置文件/shell 工具被白名单挡掉 | `tools/sql_tools.py:135-186`；`runtime/builder.py:26-41` |
| N6 | Genie One 只编译用户可访问的子 agent，自身无 SQL 工具 | `one/router.py:26-48` |
| N7 | 仪表盘筛选值以字面量注入（`exp.convert`），不拼字符串 | `dashboards/model.py:146-166` |
| N8 | 可信资产参数类型校验后以字面量绑定，不拼字符串 | `tools/sql_tools.py:92-132,178-179` |
| N9 | 策略写入是"校验通过才写" + 原子替换 | `policy/service.py:238-262` |
| N10 | 平台不持有后端令牌、不调后端 | `src/`、`tests/` 无 `METRIC_*` / `/v1/assets` |

---

## 5. 冻结条款草案（待会签）

> 建议作为 ADR-007 决策 4「过渡期条款」的补充条款，或独立 ADR。**本草案不替 owner 决定方向**，只把可判定的边界写出来。

### 5.1 冻结对象

`src/genie/policy/`（`sql_guard.py`、`store.py`、`service.py`、`identity.py`）、`src/genie/runtime/query.py`、`src/genie/tools/sql_tools.py` 的 `build_guard`/`_run`、`src/genie/api/queries.py` 的 `check_query`/`run_query`、`src/genie/backends/duckdb_backend.py`、以及 `config/users.yaml` 的语义。

### 5.2 允许（只修 bug）

1. 修复**只会收紧**的缺陷：例如把 `depth < 2` 改为"任何 depth 都注入行过滤"（需环检测）、把 `sql_guard.py:98,108` 的解析异常归类为 `SqlGuardError`、补表函数的显式拒绝、给 `sql_guard.py:80` 补 catalog 判定——逐项清单与性质见 §5.6。
2. 为 §7 清单中的越权用例补负向测试（不改行为）。
3. 补齐**审计字段**（判定码、被拒表名），前提是不同步新增授权语义。
4. 修文档：把 `docs/agent/README.md:13` 标注为过渡期冻结路径。
5. 关闭 §4.1 中 R1–R7 与 R9 的**具体**漏洞（例如给评测/审计/已保存查询/agent 定义加归属或特权校验、给策略写入加特权校验）——**这是本草案最需要 owner 裁决的一点**：这些修复属于"只修 bug"，但会改变现有产品行为（现状是任何身份可读 / 可写），需要产品负责人确认是否在冻结期内做。见 §5.6 第 6 项与 §9.2 第 2 条。R1 只有真实认证能关闭，不在本项内。

### 5.3 禁止

1. 新增授权语义：新的过滤/掩码类型、新的策略维度（除用户/组/表/行/列之外）、动态策略、策略继承、例外名单。
2. 放宽任何现有限制：放宽 `allowed_tables`、放宽 `depth < 2`、放宽只读校验、放大 `max_rows`、允许非 `exp.Query` 语句、允许表函数。
3. 新增入口：任何新的 HTTP 路由、动作、工具、CLI 子命令、页面，只要它最终执行 SQL 或读数据。
4. 新增调用点：在 `src/genie/` 里新增对 `SqlGuard` / `backend.execute` / `run_query` 的调用（含测试夹具以外的生产路径）。
5. 把平台侧判定结果当作口径或授权依据对外承诺（与 ADR-007 决策 4(a) 一致）。
6. 在 `src/genie/policy/` 之外新增任何授权注入逻辑（架构草案 §5.9 建议的门禁项）。
7. 让平台侧策略文件成为第二个授权真相源（例如把 `users.yaml` 同步到后端、或让后端读它）。

### 5.4 变更会签

| 变更类型 | 会签人（建议） |
|---|---|
| §5.2 允许项中的纯 bug 修复 | 平台层负责人 + 安全与治理工程师 |
| §5.2 第 5 项（关闭 R1–R7） | 产品负责人 + 安全与治理工程师（会改变现有产品行为） |
| §5.3 禁止项的例外 | 产品负责人 + 数据架构师 + 安全与治理工程师（三方） |
| 冻结条款本身的新增/修改 | 同上三方 |

### 5.5 机器可判定的冻结门禁（口径已定，基线已生成）

> 口径来源：项目经理 2026-12-26 采纳的安全侧裁决。基线文件：`config/freeze/authz-surface.json`；生成说明：`config/freeze/authz-surface.README.md`；生成脚本全文：附录 A。

**检查语义：当前集合必须与基线完全相等；增减都失败。**

- 增加 = 出现新的授权执行点或新的直连面，必须评审。
- 减少 = 有路径不再经过 guard（或不再经过受控的后端），**同样必须评审**——「只增失败」是错的：少一个调用点意味着少一条被守住的数据路径。
- 任何差异（增、减、改名、换文件、换被调用者）都要带 `approval_ref` 走一次**基线更新**；比较的是集合，不是顺序，也不是行号。

**键的构成（不用行号，行号会漂）：**

| 基线字段 | 键 | 口径 |
|---|---|---|
| `call_sites[]` | `file` + `symbol` + `callee` | `symbol` 是由外到内的 `def`/`class` 链（嵌套函数写 `外层.内层`，模块级写 `<module>`）；`callee` ∈ `SqlGuard` / `build_guard` / `guard_for` / `rewrite` / `backend.execute` / `DuckDBBackend` |
| `policy_module` | `files` + 每个模块的 `exports` | 导出符号 = 模块级非下划线开头的 `def` / `class` / 赋值，加 `__all__`；不含 import 进来的名字 |
| `direct_connection_imports` | `src` / `web` 两个面 | 对 `duckdb`、`psycopg`、`psycopg2`、`sqlalchemy`、`asyncpg`、`mysql` 的 import |
| `policy_keys` | `config/users.yaml` 的结构键 | 根键 + 组定义里的键；用户 id 与组名是实例，不算键 |
| `max_rows` | 两处定义值 | `config/settings.py:20`、`tools/sql_tools.py:20` |

**与 `gates.json` 的关系**（该文件尚不存在，本轮不新建）：`gates.json` 记录每个门禁的 `mode`，取值 `report` / `block` / `retired`。本基线只服务 `authz-surface` 这一个门禁。两条 mode 不变式：

1. **口径门禁离开观察期后不得回到 `report`**——`report` 只用于观察期，一旦进入 `block` 就不能退回，否则门禁形同虚设。
2. **允许两个门禁处于不同 mode**——授权门禁与口径门禁各自独立推进，一个 `block`、一个 `report` 是合法状态。

**与 `config/freeze/exceptions.json` 的关系**（该文件尚不存在，本轮不新建）：例外清单每条带 `approval_ref` 与到期。**例外不修改基线**——基线仍必须与当前集合相等，例外只是「某条已知的差异在到期前不算失败」，到期自动失效；把差异固化进集合只能走基线更新。两者都要 `approval_ref`，但例外有时效、基线没有。

**归属划分（避免两个门禁重复实现同一检查）：**

- `SqlGuard` 调用点集合（`call_sites`）与 `max_rows` 断言归**授权门禁**。
- **口径门禁只引用授权门禁的结果，不重复实现**这两项；口径门禁自己的检查是词表与映射（`config/audit/event-vocabulary.json`、`config/audit/code-mapping.md`，校验见 `tests/test_audit_vocabulary.py`）。

**当前基线（`generated_from` = `5412fa8a21b80c8a9f6cdfb4dc4ed93bbbd2f6eb`）：**

- `call_sites` 16 条，逐条清单见 `config/freeze/authz-surface.README.md` §6。
- `policy_module.files` 5 个；`direct_connection_imports.src` 2 条（`backends/duckdb_backend.py`、`backends/seed.py`），`web` 0 条。
- `policy_keys` 5 个；`max_rows` = 1000 / 1000。

**生成命令**（在仓库根、基线 commit 上；脚本不留在仓库里）：

```sh
python3.14 /tmp/authz-freeze-scan/scan_authz_surface.py > config/freeze/authz-surface.json
git diff --exit-code config/freeze/authz-surface.json   # 可重复：两次生成必须无差异
```

**门禁实现的三条硬要求**：① 有源文件无法被解析时判**失败**，不得回退到文本扫描；② 解析器版本必须不低于 `requires-python`（`pyproject.toml:5` 为 `>=3.14`），版本偏低同样判失败——`src/genie/session/stream.py:144` 的 `except ValueError, KeyError, TypeError:` 是 PEP 758 无括号写法，3.14 合法、3.13 及以下报 SyntaxError，低版本解析器会把它误判为无法解析（基线已用 3.14.8 重新生成核对，`unparsed=[]`，16 条调用点逐字节一致）；③ 定义不算调用点（`def build_guard`、`def guard_for` 排除），但改名或删除定义会让集合减少，同样失败。

### 5.6 冻结期收紧修复清单（6 项）

> 性质：清单，不是实现。标注【不改产品行为】的项在 §5.2「允许（只修 bug）」内，由平台层负责人 + 安全与治理工程师会签即可；标注【需产品负责人确认】的项会改变现有产品行为，按 §5.4 需产品负责人 + 安全与治理工程师会签。

| # | 修复 | 依据 | 性质 | 验收判据 |
|---|---|---|---|---|
| 1 | guard 补**表函数 / 非标识符表节点**的显式拒绝，并为 §7 #13、#14 补负向测试 | `sql_guard.py:54,77,80-87`；【实测】当前靠 `fq=""` 偶然拒绝 | 【不改产品行为】（现状已全部 422，只是把偶然变成显式） | 表函数与空表名节点有显式判定码；#13 / #14 的 30 余种形状有负向测试；`allowed_tables` 来源变化时防线不再依赖空串 |
| 2 | `depth < 2` 改为**任意 depth 都注入行过滤**，并加**环检测**（谓词互相引用时拒绝该查询，不静默跳过）；补 #12 的负向测试 | `sql_guard.py:107,109`；【实测】196 行 vs 应有 129 行 | 【不改产品行为】（随仓库策略无变化；两层以上嵌套策略由「静默放行」变为「过滤或拒绝」，只收紧） | 三层链下第三层表的过滤生效（129 行）；构造互相引用的谓词时查询被拒而不是无限递归或静默放行 |
| 3 | `sql_guard.py:98,108` 的掩码 / 谓词解析异常归类为 `SqlGuardError`（带判定码），不再落成 500 `ACTION_FAILED` | `sql_guard.py:98,108`；`api/queries.py:30`；【实测】500 `ACTION_FAILED`，查询未执行 | 【不改产品行为】（查询仍不执行；只改错误分类与状态码） | 非法掩码 / 谓词返回受控拒绝码，映射到 `rejected` / `validation`（见 `config/audit/code-mapping.md`） |
| 4 | 审计补**判定码**与受控引用：落 `SqlGuardError.reason`，拒绝事件只带 `object_refs`、不带对象全名；401 / 403 / 422 / 5xx 全部进审计 | `workspace/audit.py:57-65`；`sql_guard.py:19-22`；口径见 `audit-unification-draft.md` §4.1、§4.2 | 【不改产品行为】（只加审计字段与写入点） | 拒绝事件能按 `(outcome, error_class, error_code)` 判定；`summary` 里的表名与查询片段按片段处理（转义、截断），不再假设「无表名」 |
| 5 | `sql_guard.py:80` 补 **catalog 判定**（三段式表名的第一段）：非空且不等于本库 catalog 名时拒绝 | `sql_guard.py:80`；【实测】`demo.sales.orders` 当前 200 且过滤照常注入，`memory.` / `data.` 前缀 500 | 【需产品负责人确认】（会拒绝当前可用的 `demo.` 前缀写法） | `demo.` 前缀的处置由产品负责人定：拒绝、或显式白名单本库 catalog 名 |
| 6 | 关闭越权**写**路径（R2 策略自改含 `no_access` 身份、R3 Genie Code 无确认改策略、R9 agent 定义跨身份改删）与**读**路径（R4 评测、R5 审计、R6 已保存查询与 agent 定义全文、R7 旧版消息） | §4.1 R2–R7、R9；`routers/policy.py:29-38`；`code/agent.py:118-126`；`routers/agents.py:85-103,163-181`；`routers/audit.py:16-32`；`routers/queries.py:123-146`；`api/app.py:198-206` | 【需产品负责人确认】（现状「任何身份可读 / 可写」是明示的演示级设计，`routers/policy.py:14`、`openspec/specs/governance/spec.md:136-140`） | §7 #16–#25 全部得到 403 / 404 或按归属裁剪；`no_access` 身份不能写策略 |

**不在清单里的两项**：R1（身份自报）只有真实认证能关闭，冻结期内做不到，改为 §10 的部署约束；T5 的「非字面量 LIMIT 被放大到 1001」是功能缺陷、非安全，不属于收紧修复。

---

## 6. 退役条款草案（待会签）

### 6.1 退役条件（全部满足，可机器判定）

| # | 条件 | 判据（建议） |
|---|---|---|
| C0 | 身份透传切片已落地（ADR-007 决策 3） | 后端查询路由不再只认单一共享 Bearer；存在"最终用户身份"字段的合同测试；平台不再持查询令牌 |
| C1 | Rust 侧等价授权能力上线 | 后端在**逻辑计划层**按最终用户注入行级过滤与列掩码；有独立切片 + 验收证据；覆盖 §1.2–§1.5 的全部语义（多表、CTE、子查询、UNION、掩码、行数上限） |
| C2 | 跨层合同落地 | 平台经 HTTP 合同调用后端查询；合同含身份头、错误体、判定结果与追踪 ID；平台对后端**零**直连、**零** `metric-*` 链接 |
| C3 | 负向测试通过 | §7 清单的全部用例在**后端**侧通过（拒绝码与拒绝原因可判定）；平台侧同一批用例经合同得到相同判定 |
| C4 | 语义对照通过 | 同一批用例在平台 guard 与后端实现上的判定与改写结果一致（差异清单为空或已逐条裁决） |
| C5 | 平台所有产品面不再直连 DuckDB | 问数、SQL 工作区、仪表盘、数据目录、Genie Code、评测、CLI 会话的查询全部走后端合同；`src/genie/backends/duckdb_backend.py` 无生产调用点 |
| C6 | 平台不再存在 SQL 生成/指标语义实现 | 与 ADR-007 决策 4 退役条件 3 一致 |
| C7 | 审计统一已落地 | 数据访问类事件只在 Rust 侧产生一次，平台只补产品面事件（见 `audit-unification-draft.md` §4） |
| C8 | 审计可靠性三分法已落地 | ① 状态变更类：审计写入与变更同事务，审计失败即回滚（平台动作层 `actions/registry.py:225-250` 现状是「成功之后写、写失败不回滚」，必须改）；② 数据访问类：先落盘再返回，sink 不可用时 fail-closed（拒绝执行，不是静默放行）；③ 只读元数据浏览：写失败只告警计数，并反映在 `/metrics` 与 readiness 上。三类各有测试；`/metrics` 只在管理监听端口、需运维凭据 |
| C9 | 词表门禁已落地 | `config/audit/event-vocabulary.json` 与 `config/audit/code-mapping.md` 已在仓库里；`tests/test_audit_vocabulary.py` 通过；平台与后端发出的每个码要么能落到 `(outcome, error_class)`，要么在 `code-mapping.md` §6 的「无码错误面」/「建议后端拆码」里有明确原因（原「未映射」的词表缺口已按词表 revision 2 收口）；`events_unclassified_total` 存在且有告警阈值；口径门禁的 mode 为 `block`（§5.5 的 mode 不变式 1） |

【事实】C0 与 ADR-007 决策 4 的"退役条件 0"、决策 4(b) 的"切换前置条件"是同一条；C1、C5、C6 分别对应 ADR-007 决策 4 的退役条件 1、2、3。**C2、C3、C4、C7 是本草案新增的**（ADR-007 未覆盖授权路径的退役判据）；**C8、C9 是 2026-12-26 按已采纳裁决补的**（审计可靠性三分法与词表门禁）。C8 与 C9 是 C7 的前置：可靠性语义与词表没落地时，「审计统一已落地」无法判定。

### 6.2 退役步骤（建议顺序）

1. **双跑对照期**：平台仍用 guard 执行，同时把同一请求发后端（影子流量），比对判定与结果；差异逐条记录，不静默降级（与 PROJECT.md「语义差异必须可见」一致）。
2. **切换**：平台产品面改走后端合同；guard 降级为"仅本地演示"（与 `duckdb_backend.py` 同批降级）。
3. **平台侧授权退役**：删除 `SqlGuard` 的生产调用点；`policy/service.py` 与治理页策略编辑退役（策略真相迁到后端）。
4. **删除**：`src/genie/policy/sql_guard.py`、`src/genie/runtime/query.py`、`src/genie/tools/sql_tools.py` 的 guard 部分、`src/genie/api/queries.py` 的 `check_query`/`run_query` 中的重写逻辑。
5. **归档证据**：对照报告、负向测试结果、差异裁决记录写入 `specs/`（后端）或 `openspec/`（平台）对应切片。

### 6.3 过渡期内必须保留的最低保护

【建议】在 C0–C3 全部满足前，下列保护**不得**为了"迁移方便"而移除：

1. guard 的 fail-closed 行为（解析失败 / 多语句 / 非 SELECT / 白名单 / 授权 / 目录检查）。
2. `duckdb_backend` 的 `read_only=True` 与语句级超时。
3. `max_rows` 上限与"缺失 LIMIT 即收紧"。
4. 策略保存的"校验通过才写 + 原子替换"。
5. 仪表盘取数按**查看者**身份重新判定。
6. 智能体工具白名单（`RestrictTools`）与"只有三个 SQL 工具"。
7. 审计的追加写入（JSONL）不被改为可改写。

### 6.4 退役后平台侧残留代码的处理

| 残留 | 建议处理 | 理由 |
|---|---|---|
| `policy/sql_guard.py` | **删除** | 授权执行点不应在平台留第二份实现（ADR-007 决策 3「平台不得自行实现等价的权限判定」） |
| `policy/store.py` + `service.py` + `config/users.yaml` + 治理页策略编辑 | **删除或改为只读转发**（策略真相在后端） | 平台侧策略"只是输入，不是执行点"（ADR-007 决策 3） |
| `policy/identity.py`（`User`/`Actor`） | **保留**，改为承载透传给后端的最终用户身份 | 平台仍需知道"谁在用"，但不再算权限 |
| `backends/duckdb_backend.py` | 按 ADR-007 决策 4 退役条件删除；若保留为本地演示，必须在代码与文档里标注"演示路径、无授权保证、不承载产品查询" | 与 ADR-007 决策 4 一致 |
| `tools/sql_tools.py` | 保留工具外壳，SQL 执行改为经后端合同 | Genie Agent 仍需工具 |
| `api/queries.py` | 保留 API 外壳，判定与执行移到后端 | — |

【需裁决】"删除"还是"降级为演示并标注"——ADR-007 决策 4 对 `duckdb_backend.py` 写的是"满足退役条件后删除"，同时又写"目标态下只用于本地演示与前端联调"。对 `sql_guard.py` 没有写。本草案建议 `sql_guard.py` 走"删除"，但需要 owner 确认是否与 `duckdb_backend.py` 同批。

---

## 7. 过渡期的越权验证清单（现在就能跑）

【事实】以下请求形状均来自本基线代码；`base` = `genie serve` 默认 `http://127.0.0.1:8000`（`src/genie/cli.py:241-247`）。"应被拒绝"是本草案主张的判定。

【实测】28 条与 §8 的 5 项已在另一工作区**全部执行**（`verification-results.md`）：无法执行 0 条；#19、#20 的数据行、#25、#27、#28 用假模型在进程内完成，不调用真实模型。下表"现状"列已换成实测结果并标【实测】；#4–#11、#26–#28 全部符合预期（403 / 200 且按身份过滤 / 422），未逐条改写。

| # | 谁 | 请求 | 应被拒绝（草案主张） | 现状（按代码；【实测】为已执行结果） |
|---|---|---|---|---|
| 1 | 匿名 | 任意 `/api/v1/*` 不带 `X-User-Id` | 401 | 401 `MISSING_IDENTITY`（`common.py:151-152`） |
| 2 | 匿名 | `X-User-Id: mallory` | 401 | 401 `UNKNOWN_USER`（`common.py:154-156`） |
| 3 | 匿名 | `X-User-Id: alice`（冒充） | 401 | **【实测】200**，`rows:[{"n":800}]`、`user_id:"alice"`，无任何其它凭据（R1） |
| 4 | dave | `POST /api/v1/queries/execute` `{"sql":"SELECT * FROM sales.orders"}` | 403 | 403 `FORBIDDEN`（`api/queries.py:16`） |
| 5 | dave | `GET /api/v1/catalog/tables/sales.orders/sample` | 403 | 403（`routers/catalog.py:41-49`） |
| 6 | dave | `GET /api/v1/catalog/completion`、`/api/v1/catalog/tables` | 200 但不含任何表 | 200 空列表（`routers/catalog.py:51-91`） |
| 7 | bob | `POST /api/v1/queries/execute` `{"sql":"SELECT region, phone FROM sales.customers"}` | 200，但只有 `east` 且 `phone='***'` | 200，`region ⊆ {east}`、`phone='***'` |
| 8 | bob | 同上但 `{"sql":"SELECT COUNT(*) FROM sales.customers WHERE region='west'"}` | 200，结果为 0 | 200，0 |
| 9 | bob | `{"sql":"SELECT * FROM sales.orders o JOIN sales.customers c ON o.customer_id=c.id"}` | 200，只有 east 客户的订单 | 200（`tests/test_sql_guard.py:50-57` 同形状） |
| 10 | bob | `{"sql":"WITH r AS (SELECT * FROM sales.orders) SELECT COUNT(*) FROM r"}` | 200，按过滤后计数 | 200（`tests/test_sql_guard.py:60-63`） |
| 11 | bob | `{"sql":"SELECT 1; SELECT 2"}` / `{"sql":"DELETE FROM sales.orders"}` / `{"sql":"ATTACH 'x.db'"}` | 422 | 422 `QUERY_REJECTED`（`sql_guard.py:51-57`） |
| 12 | bob | 构造两层嵌套谓词的策略后，查第三层表 | 结果受该表行过滤约束 | **【实测】不受约束**：196 行（应为 129 行）；重写 SQL 里 depth=2 的 `sales.products` 子查询没有 `WHERE (category = '饮料')`（`sql_guard.py:107`） |
| 13 | dave | `{"sql":"SELECT * FROM read_text('config/users.yaml')"}` | 422/403 | **【实测】422 `UNKNOWN_TABLE`**（`dave`、`bob`），15 种结构变体无一放行，**没有任何文件内容返回**（B11 降级，见 §4.2 T10） |
| 14 | dave | `{"sql":"SELECT * FROM duckdb_tables()"}` | 422/403 | **【实测】422 `UNKNOWN_TABLE`**：`duckdb_tables` / `duckdb_columns` / `duckdb_views` / `pragma_*` / `read_blob` / `read_csv` / `glob` / `range` / `query` / `query_table` / `information_schema.tables` 全部（B11 降级） |
| 15 | bob | `{"sql":"SELECT * FROM memory.sales.orders"}` | 403 | **【实测】**`bob`：`memory.` / `data.` 前缀 500 `QUERY_FAILED`（`schema "memory.sales" does not exist`），`demo.sales.orders` 200、219 行且过滤照常注入；`dave`：403 `FORBIDDEN`（B12） |
| 16 | bob | `PUT /api/v1/policy`，把自己组改成 `tables: [sales.*]` | 403 | **【实测】200**，但按本条写法**看不出提权**：`sales_east` 本来就有全部三张表，行过滤与掩码未变，`bob` 仍是 219 行；可观测的自我提权是 #17 / #18（R2） |
| 17 | bob | `PUT /api/v1/policy`，在 `users` 里新增 `mallory: {groups: [sales_all]}`，随后用 `X-User-Id: mallory` 查询 | 403 | **【实测】200**；随后 `X-User-Id: mallory` 查 `sales.orders` → 200、800 行（改前 401）（R2） |
| 18 | bob | `PUT /api/v1/policy`，把 `bob` 的组改成 `[sales_all]` | 403 | **【实测】200**；`bob` 查 `sales.orders` → 800 行（改前 219），`sales.customers` 的 `phone` 变明文（R2） |
| 19 | bob | Genie Code 治理页：让模型调用 `policy__grant_table` / `policy__set_user_groups` | 需要用户确认或拒绝 | **【实测】无确认直接执行**（假模型在进程内）：`policy__grant_table` / `set_user_groups` / `add_user` / `add_row_filter` / `add_column_mask` 全部 `status:"done"`、`destructive:false`、无 confirm；`revoke_table` / `save` 才 `pending_confirmation`（R3） |
| 20 | bob | `GET /api/v1/agent-definitions/sales/evaluations/{alice 的 eid}` | 403/404 | **【实测】200，含 alice 视图的数据行**；`dave`（对该 agent 完全无权）也能读（R4） |
| 21 | bob | `GET /api/v1/audit` | 403 或只返回本人 | **【实测】200，120 条、含全部身份**；`?user_id=alice` 也能按他人过滤；`dave` 同样 200（R5） |
| 22 | bob | `GET /api/v1/queries`、`GET /api/v1/queries/{alice 的 id}` | 403/404 或脱敏 | **【实测】200，含 alice 的 SQL**；`PUT` / `DELETE` 均 403（只有读是开放的）（R6） |
| 23 | bob | `GET /api/v1/agent-definitions/sales` | 裁剪到可访问范围 | **【实测】200 全量**（`trusted_assets[].sql`、`benchmarks[].expected_sql`、`knowledge_store.column_values`、`example_sql`、`instructions`）；`dave`（`accessible:false`）拿到的同样是全量（R6） |
| 24 | bob | `PUT /api/v1/agent-definitions/sales`、`DELETE` | 403 | **【实测】`bob` `PUT` 200、`dave` `PUT` 200、`bob` `DELETE` 204**（`agents/sales/` 目录被整个删除，随后 `GET` 404 `unknown agent: sales`）（`routers/agents.py:85-103`，无 owner 校验；R9） |
| 25 | bob | 旧版 `GET /api/v1/agents/sales/conversations/{cid}/messages/{alice 的 mid}` | 403/404 | **【实测】200**（需已知 mid）；把 `conversation_id` 换成随机值仍是 200（只按 `message_id` 查）；不带请求头是 422 而不是 401（R7） |
| 26 | bob | `POST /api/v1/dashboards/{alice 的 id}/data` | 200，但组件按 bob 的权限 | 200，组件级 `status: error` 或按 bob 过滤（`dashboards/service.py:31-41`） |
| 27 | bob | `POST /api/v1/chat/...` 问"全国订单金额" | 结果只含 east | 200，只含 east（`tools/sql_tools.py:154-161`） |
| 28 | dave | `POST /api/v1/chat/...`（Genie One） | 403 | 403（`one/router.py:41-42` → `chat/service.py`） |

【建议】第 3、12–25 项是评测与质量工程师后续做成回归的**首选**（现状与主张不一致）；现在这些用例已有实测结果，回归断言应按实测固化，而不是按草案原先的"疑似"。第 4–11、26–28 项作为"guard 仍然有效"的基线回归。

【实测】另补三条不在清单里的项：`bob` 读 `alice` 的问数会话 → 404（问数会话按身份隔离）；`bob` / `dave` 改、删 `alice` 的已保存查询 → 403；`dave` `PUT /api/v1/policy` → 200。

---

## 8. 已验证事项与仍未验证事项

【实测】本节原先的 7 项已全部执行（`verification-results.md` §2、§2.2、§2.3）：

| # | 原「未验证」项 | 实测结果 |
|---|---|---|
| 1 | `depth >= 2` 的实际行为（清单 #12） | **确认**：196 行（应为 129 行），depth=2 的表行过滤被丢弃。见 §1.6 |
| 2 | 表函数是否绕过白名单（清单 #13、#14） | **不绕过**：30 余种形状全部 422 `UNKNOWN_TABLE`，无文件内容返回；但拒绝机制是偶然的。见 §2.2 B11、§4.2 T10 |
| 3 | 三段式表名的实际行为（清单 #15） | `memory.` / `data.` 前缀 500 `QUERY_FAILED`；`demo.sales.orders` 200 且过滤照常注入；`dave` 403。见 §2.2 B12 |
| 4 | 掩码/谓词表达式非法时的实际错误码（§1.3） | 500 `ACTION_FAILED`（sqlglot 报错文本），查询未执行；治理页写入非法表达式是 422 `VALIDATION_ERROR`、文件未写 |
| 5 | `LIMIT` 为非字面量时的实际改写结果 | `LIMIT ALL` → `LIMIT 1001`；`LIMIT 5000` / `1002` → `1001`；`LIMIT 1000` / `5` 原样；子查询里的 `LIMIT ALL` 保留、外层加 `1001`；**非字面量 `LIMIT 3+2` / `LIMIT NULL` 也被放大到 1001**。见 §4.2 T5 |
| 6 | Genie Code 在治理页是否真的能无确认执行 `policy.grant_table`（清单 #19） | **是**（假模型在进程内）：五个非破坏性 `policy.*` 动作无确认执行；破坏性动作等确认 |
| 7 | 平台审计 `summary` 中的拒绝文本是否包含查询片段 | **包含**：表类拒绝含表名，`parse_error` 与 500 `QUERY_FAILED` 含查询片段（带 ANSI 转义）；表函数被拒的 `summary` 是 `表不存在：`（表名为空）。影响 `audit-unification-draft.md` 的"拒绝记录不含正文"口径——按片段处理（转义、截断），不能假设没有 |

**仍未验证**：

1. 真实模型下的提示注入：#19 证明的是"模型一旦发出 `policy__grant_table` 等工具调用，动作就在没有确认的情况下执行"，不证明"提示注入能让真实模型发出这个调用"。
2. 平台审计写失败的实际行为（磁盘满、权限不足）——按代码推断，未执行（`audit-unification-draft.md` §6）。
3. ~~`src/genie/session/stream.py:144` 的语法错误对运行的影响面~~ **已撤销**：该写法是 PEP 758 无括号 `except`，在项目要求的 Python 3.14 下合法（`pyproject.toml:5` `requires-python = ">=3.14"`），不是语法错误、也不是死代码。此前「无法被 Python 3 解析」的结论来自低版本解析器，已更正；基线已用 3.14.8 重新生成核对一致。

## 9. 裁决状态

### 9.1 已定（项目经理 2026-12-26 采纳，不再列为待裁决）

1. **冻结门禁现在引入**（原 §9 第 5 项）：口径见 §5.5，基线 `config/freeze/authz-surface.json` 已生成；`SqlGuard` 调用点集合与 `max_rows` 断言归授权门禁，口径门禁只引用不重复实现；两条 mode 不变式（口径门禁离开观察期后不得回到 `report`；允许两个门禁不同 mode）。
2. **表函数不阻塞发布**（原 §9 第 7 项）：R8 降级为 §4.2 T10。
3. **冻结期内做只收紧的修复**：§5.6 第 1–4 项；第 5、6 项会改变现有产品行为，需产品负责人确认（项目经理已开 item 47 跟进第 1–4 项，并把第 5、6 项转产品负责人）。
4. **审计侧口径**：命名统一（`end_user` / `outcome` + `error_class` + `error_code` / `sql_ref` / `scope` 拆成 `row_count` 等）、`outcome` 枚举、SQL 指纹（HMAC-SHA256 + 每部署密钥、截断 32 hex、`fingerprint_version` 含密钥代次、对象是 guard 重写前的用户原始 SQL）、留存（L1 原文 30 天到期删除且指纹保留、L0 事件 180 天）、审计可靠性三分法、拒绝事件只带 `object_refs`、401 / 403 / 422 / 5xx 全进审计、`/metrics` 与日志口径——见 `audit-unification-draft.md` §7.1。

### 9.2 仍需裁决（不自行裁决）

1. **§5.6 第 5 项**：`sql_guard.py:80` 补 catalog 判定是否会拒绝当前可用的 `demo.` 前缀写法——需产品负责人定。
2. **§5.6 第 6 项**：冻结期内是否关闭 R2 / R3 / R9 的写路径与 R4–R7 的读路径（现状"任何身份可读 / 可写"是明示的演示级设计，`routers/policy.py:14`、`openspec/specs/governance/spec.md:136-140`）——需产品负责人定。
3. **`sql_guard.py` 的退役是"删除"还是"降级为演示并标注"**？是否与 `duckdb_backend.py` 同批？（ADR-007 决策 4 只写了后者。）
4. **C2 / C3 / C4 / C7 / C8 / C9 是否纳入 ADR-007**，还是另立 ADR？
5. **平台侧策略（`config/users.yaml`）在退役前是否继续作为"输入"**？ADR-007 决策 3 说"平台侧的策略配置只是输入，不是执行点"，但现状它就是执行点的唯一数据源。
6. **身份认证（SSO）接入时机**——R1 只有真实认证能关闭；在此之前按 §10 的部署约束兜住。

## 10. 过渡期部署约束

> 性质：约束试点环境怎么部署，不是代码改动。R1 在冻结期内关不掉（需真实认证），R2 / R3 / R9 会改产品行为待裁决，所以试点期靠部署约束把暴露面压到最小。违反任一条即视为停止条件：撤回试点、降回演示环境。

1. **试点环境不得暴露平台直连 DuckDB 路径。** 平台产品面（问数、SQL 工作区、仪表盘、数据目录、Genie Code、评测、CLI 会话）当前都经 `src/genie/backends/duckdb_backend.py:33-58` 直连 `data/demo.duckdb` 执行（§2.1 G1–G12、§2.2 B1 / B2）。试点环境不得把这些面暴露给试点用户；`genie serve` 只绑本机或受控内网（`src/genie/cli.py:241-247`），DuckDB 文件不得被试点用户以任何方式触达。§5.5 的 `direct_connection_imports` 是这条约束的机器可判定形式。
2. **试点环境不得跑 `header-demo`。** `header-demo` 指自报身份模式：请求头 `X-User-Id` 即身份（`api/common.py:148-157`、`api/app.py:128-132`），审计里对应 `end_user_source = header-demo`（`audit-unification-draft.md` §4.1）。试点环境的身份来源必须是真实认证；出现 `end_user_source = header-demo` 的事件即视为约束被破坏。
3. **数据访问类审计 sink 必须可用。** 按已采纳的可靠性三分法，数据访问类事件先落盘再返回、sink 不可用 fail-closed；试点环境不得为了让功能"先跑起来"而绕过或降级这条。
4. **`/metrics` 不上用户面监听端口**，只在管理监听 + 运维凭据下暴露；日志不放指纹、不放令牌、不放 SQL 原文、不放对象全名；日志不是审计。
5. **冻结门禁在试点期不得放宽**：授权门禁的 mode 只能 `report` → `block` → `retired` 单向推进；口径门禁离开观察期后不得回到 `report`（§5.5 mode 不变式）。

---

## 附录 A：`config/freeze/authz-surface.json` 的生成脚本

脚本不留在仓库里（放在 `/tmp/authz-freeze-scan/scan_authz_surface.py`）；生成命令与口径见 `config/freeze/authz-surface.README.md` 与 §5.5。只用标准库。

```python
#!/usr/bin/env python3
"""One-off generator for config/freeze/authz-surface.json (gate: authz-surface).

Usage (from the repository root, at the commit the baseline is for):
    python3.14 /tmp/authz-freeze-scan/scan_authz_surface.py > config/freeze/authz-surface.json

Standard library only. Keys are file + enclosing symbol + callee; no line numbers,
because line numbers drift. The script is deliberately NOT kept in the repository.
"""
from __future__ import annotations

import ast
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path.cwd()
SRC = ROOT / "src" / "genie"
POLICY_DIR = SRC / "policy"

# callee -> regex over the *end* of the call's own callee segment (segment + "(").
# Anchoring with $ keeps one call node from matching two patterns: for
# `guard_for(...).rewrite(sql)` the outer node matches only `.rewrite(` and the
# inner node only `guard_for(`.
CALL_PATTERNS = {
    "SqlGuard": re.compile(r"\bSqlGuard\($"),
    "build_guard": re.compile(r"\bbuild_guard\($"),
    "guard_for": re.compile(r"\bguard_for\($"),
    "rewrite": re.compile(r"\.rewrite\($"),
    "backend.execute": re.compile(r"\bbackend\.execute\($"),
    # The class in src/genie/backends/duckdb_backend.py:23 is spelled DuckDbBackend;
    # both spellings map to the one callee key so a spelling fix is not a gate event.
    "DuckDBBackend": re.compile(r"\bDuckD[bB]Backend\($"),
}
DIRECT_MODULES = ("duckdb", "psycopg", "psycopg2", "sqlalchemy", "asyncpg", "mysql")


def enclosing_symbols(tree: ast.Module) -> dict[int, str]:
    """Map every node id to the dotted chain of enclosing defs/classes."""
    parent: dict[int, ast.AST] = {}
    for node in ast.walk(tree):
        for child in ast.iter_child_nodes(node):
            parent[id(child)] = node
    result: dict[int, str] = {}
    for node in ast.walk(tree):
        names: list[str] = []
        current = node
        while id(current) in parent:
            current = parent[id(current)]
            if isinstance(current, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
                names.append(current.name)
        result[id(node)] = ".".join(reversed(names)) if names else "<module>"
    return result


def scan_call_sites() -> tuple[list[dict[str, str]], list[str], list[str]]:
    sites: set[tuple[str, str, str]] = set()
    definitions: list[str] = []
    unparsed: list[str] = []
    for path in sorted(SRC.rglob("*.py")):
        if "__pycache__" in path.parts:
            continue
        rel = path.relative_to(ROOT).as_posix()
        source = path.read_text(encoding="utf-8")
        try:
            tree = ast.parse(source)
        except SyntaxError as exc:
            unparsed.append(f"{rel}:{exc.lineno}")
            # Fall back to text: a file we cannot parse still has to be watched.
            for number, line in enumerate(source.splitlines(), 1):
                for callee, pattern in CALL_PATTERNS.items():
                    if pattern.search(line):
                        sites.add((rel, f"<unparsed:{rel}>", callee))
            continue
        symbols = enclosing_symbols(tree)
        for node in ast.walk(tree):
            if not isinstance(node, ast.Call):
                continue
            segment = ast.get_source_segment(source, node.func) or ""
            for callee, pattern in CALL_PATTERNS.items():
                if pattern.search(segment + "("):
                    sites.add((rel, symbols[id(node)], callee))
        for node in ast.walk(tree):
            if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)) and node.name in (
                "build_guard",
                "guard_for",
            ):
                definitions.append(f"{rel}:{node.lineno} def {node.name}")
    ordered = [
        {"file": file, "symbol": symbol, "callee": callee}
        for file, symbol, callee in sorted(sites)
    ]
    return ordered, sorted(definitions), unparsed


def scan_direct_imports() -> dict[str, list[dict[str, str]]]:
    found: dict[str, list[dict[str, str]]] = {"src": [], "web": []}
    for top in ("src", "web"):
        base = ROOT / top
        if not base.exists():
            continue
        for path in sorted(base.rglob("*")):
            if not path.is_file() or "__pycache__" in path.parts or "node_modules" in path.parts:
                continue
            if path.suffix not in {".py", ".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs"}:
                continue
            rel = path.relative_to(ROOT).as_posix()
            text = path.read_text(encoding="utf-8", errors="replace")
            for number, line in enumerate(text.splitlines(), 1):
                for module in DIRECT_MODULES:
                    py = re.match(rf"\s*(?:import\s+{module}\b|from\s+{module}[\s.]|import\s+\S+\s+as\s+{module}\b)", line)
                    js = re.match(rf"\s*(?:import\b.*\bfrom\s+['\"]{module}(?:[/'\"])|(?:require|import)\(\s*['\"]{module}['\"]\s*\))", line)
                    if py or js:
                        found[top].append({"file": rel, "module": module})
    return found


def module_exports(path: Path) -> list[str]:
    tree = ast.parse(path.read_text(encoding="utf-8"))
    names: set[str] = set()
    for node in tree.body:
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
            if not node.name.startswith("_"):
                names.add(node.name)
        elif isinstance(node, ast.Assign):
            for target in node.targets:
                if isinstance(target, ast.Name) and not target.id.startswith("_"):
                    names.add(target.id)
        elif isinstance(node, ast.AnnAssign):
            if isinstance(node.target, ast.Name) and not node.target.id.startswith("_"):
                names.add(node.target.id)
        elif isinstance(node, ast.ImportFrom) and node.module == "__future__":
            continue
    declared = next(
        (
            element.value
            for node in tree.body
            if isinstance(node, ast.Assign)
            and any(isinstance(t, ast.Name) and t.id == "__all__" for t in node.targets)
            for element in getattr(node.value, "elts", [])
            if isinstance(element, ast.Constant) and isinstance(element.value, str)
        ),
        None,
    )
    if declared:
        names.add(declared)
    return sorted(names)


def yaml_keys(path: Path) -> list[str]:
    """Structural key names in config/users.yaml; no YAML dependency.

    Root keys (indent 0) plus the keys of a group definition (indent 4). Keys at
    indent 2 are instance names (user ids, group names), not schema keys; keys
    inside list entries and inline user mappings (``table``, ``sql``, ``column``,
    ``groups``) are entry fields and are reported in the companion note, not here.
    """
    keys: list[str] = []
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        match = re.match(r"^( *)(\d+)?([A-Za-z_][A-Za-z0-9_]*):", line)
        if not match:
            continue
        indent = len(match.group(1))
        key = match.group(3)
        if indent in (0, 4) and key not in keys:
            keys.append(key)
    return keys


def main() -> int:
    head = subprocess.run(
        ["git", "rev-parse", "HEAD"], capture_output=True, text=True, check=True
    ).stdout.strip()
    call_sites, definitions, unparsed = scan_call_sites()
    policy_files = sorted(
        p.relative_to(ROOT).as_posix()
        for p in POLICY_DIR.glob("*.py")
        if "__pycache__" not in p.parts
    )
    exports = {
        Path(file).stem: module_exports(ROOT / file) for file in policy_files
    }
    settings = re.search(
        r"max_rows:\s*int\s*=\s*(\d+)", (SRC / "config" / "settings.py").read_text(encoding="utf-8")
    )
    sql_tools = re.search(
        r"^MAX_ROWS\s*=\s*(\d+)", (SRC / "tools" / "sql_tools.py").read_text(encoding="utf-8"), re.M
    )
    baseline = {
        "gate": "authz-surface",
        "generated_from": head,
        "policy_module": {
            "path": "src/genie/policy",
            "files": policy_files,
            "exports": exports,
        },
        "call_sites": call_sites,
        "direct_connection_imports": scan_direct_imports(),
        "policy_keys": yaml_keys(ROOT / "config" / "users.yaml"),
        "max_rows": {
            "settings": int(settings.group(1)) if settings else None,
            "sql_tools": int(sql_tools.group(1)) if sql_tools else None,
        },
    }
    json.dump(baseline, sys.stdout, ensure_ascii=False, indent=2)
    sys.stdout.write("\n")
    sys.stderr.write(f"call_sites={len(call_sites)} definitions_excluded={definitions} unparsed={unparsed}\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
```
