# `authz-surface.json` 说明（授权冻结门禁基线）

> 性质：门禁基线 + 生成说明。状态：草案，随 PR 入库、不合入 main；`generated_from` 仍是基线 `5412fa8`。
> 基线 commit：`5412fa8a21b80c8a9f6cdfb4dc4ed93bbbd2f6eb`（`generated_from`）。
> 条款出处：`docs/agent/security/authz-freeze-retire-draft.md` §5.5。

## 1. 检查语义

**当前集合必须与基线完全相等。增加和减少都失败。**

- 增加 = 出现新的授权执行点或新的直连面，必须评审。
- 减少 = 有路径不再经过 guard（或不再经过受控的后端），同样必须评审——「只增失败」是错的。
- 任何差异（增、减、改名、换文件）都要带 `approval_ref` 走一次基线更新；基线更新与例外清单的关系见 §5。
- 比较的是**集合**，不是顺序，也不是行号。

## 2. 键的构成

| 字段 | 键 / 含义 | 口径 |
|---|---|---|
| `call_sites[]` | `file` + `symbol` + `callee` | `file` 是仓库相对路径；`symbol` 是 AST 上由外到内的 `def`/`class` 链，用 `.` 连接（嵌套函数写成 `外层.内层`，模块级写 `<module>`）；`callee` 取六个受控值之一：`SqlGuard` / `build_guard` / `guard_for` / `rewrite` / `backend.execute` / `DuckDBBackend`。**不含行号**——行号会漂 |
| `policy_module.files` | `src/genie/policy/*.py` | 只列 `.py`，不含 `__pycache__` |
| `policy_module.exports` | 模块名 → 公开符号 | 模块级 `def` / `class` / 赋值（含带注解的赋值）里名字不以 `_` 开头的，加上 `__all__` 里列的名字；**不含 import 进来的名字**（import 变动不应触发授权门禁） |
| `direct_connection_imports` | `src` / `web` 两个面 | 对 `duckdb`、`psycopg`、`psycopg2`、`sqlalchemy`、`asyncpg`、`mysql` 的 import / require；Python 看 `import X` / `from X import …` / `import Y as X`，前端看 `import … from 'X'` / `require('X')` |
| `policy_keys` | `config/users.yaml` 的结构键 | 根键（缩进 0）加组定义里的键（缩进 4）。缩进 2 的是实例名（用户 id、组名），不是键 |
| `max_rows` | 两处定义值 | `src/genie/config/settings.py:20` 与 `src/genie/tools/sql_tools.py:20` |

## 3. 生成命令

在仓库根目录、基线 commit 上：

```sh
python3.14 /tmp/authz-freeze-scan/scan_authz_surface.py > config/freeze/authz-surface.json
git diff --exit-code config/freeze/authz-surface.json   # 可重复：两次生成必须无差异
```

- 脚本只用标准库，但**必须用不低于 `requires-python` 的解释器运行**（当前 3.14）：3.13 及以下会把 `src/genie/session/stream.py` 判为无法解析并回退到文本扫描。脚本**不留在仓库里**，全文贴在 `docs/agent/security/authz-freeze-retire-draft.md` 附录 A。
- 门禁实现应当是同一段扫描逻辑的常驻版本：解析不了的源文件一律判失败，解析器版本低于 `requires-python` 也判失败（见 §4 最后一条）。

## 4. 扫描口径与取舍

1. 匹配落在 AST 的**调用节点**上，模式锚定在被调用者片段的末尾。因此 `guard_for(...).rewrite(sql)`（`src/genie/api/queries.py:29`）记两条：`guard_for` 与 `rewrite`，各一次，不重复计。注释、字符串里的同形文本不算。
2. **定义不算调用点**：`def build_guard`（`src/genie/tools/sql_tools.py:23`）、`def guard_for`（`src/genie/runtime/query.py:7`）被排除，只在脚本文本里列出。
3. `DuckDBBackend` 这个键对应的类实名是 `DuckDbBackend`（`src/genie/backends/duckdb_backend.py:23`）；两种拼写都映射到同一个键，所以单纯改拼写不触发门禁，换成别的名字会（集合减少）。
4. `policy_keys` 之外的键（**不在基线里**，评审时自行决定是否纳入）：行过滤 / 列掩码条目里的 `table`、`sql`、`column`，以及用户条目里的 `groups`。
5. `max_rows` 记的是两处**定义值**（1000 / 1000）。调用点传的是 `cap + 1`（`src/genie/actions/sql.py:105`、`src/genie/dashboards/service.py:31`），实际下发给数据库的上限是 1001——这是 `authz-freeze-retire-draft.md` T5 的已知项，不是基线的一部分。
6. **解析器版本必须不低于 `requires-python`**（`pyproject.toml:5` 为 `>=3.14`）。`src/genie/session/stream.py:144` 的 `except ValueError, KeyError, TypeError:` 是 PEP 758 无括号写法，在 3.14 合法、3.13 及以下是 SyntaxError——不是死代码，也不需要修。基线已用 Python 3.14.8 重新生成核对：`unparsed=[]`，16 条 `call_sites` 与本文件逐字节一致。**门禁实现必须把「有文件无法解析」判为失败**，并且解析器版本低于 `requires-python` 时也判失败（否则会把 PEP 758 的合法文件误判为无法解析，或让扫描静默降级）。

## 5. 与 `gates.json`、`exceptions.json` 的关系

- `gates.json`（**尚不存在**，本轮不新建）：记录每个门禁的 `mode`，取值 `report` / `block` / `retired`。本基线只服务 `authz-surface` 这一个门禁；`max_rows` 断言与 `SqlGuard` 调用点集合都归它。
- `config/freeze/exceptions.json`（**尚不存在**，本轮不新建）：例外清单，每条带 `approval_ref` 与到期。例外**不修改基线**：基线仍与当前集合相等，例外只是「某条已知的差异在到期前不算失败」，到期自动失效；基线更新才是把差异固化进集合。
- 两条 mode 不变式：口径门禁离开观察期后不得回到 `report`；允许两个门禁处于不同 mode。
- 完整表述见 `docs/agent/security/authz-freeze-retire-draft.md` §5.5。

## 6. `call_sites` 逐条（16 条）

行号只给人读，**不参与比较**（基线里没有行号）。

| # | file | symbol | callee | 当前行号 |
|---|---|---|---|---|
| 1 | `src/genie/agents/definition.py` | `validate_agent` | `SqlGuard` | 97 |
| 2 | `src/genie/agents/definition.py` | `validate_agent.check` | `rewrite` | 105 |
| 3 | `src/genie/api/queries.py` | `check_query` | `guard_for` | 29 |
| 4 | `src/genie/api/queries.py` | `check_query` | `rewrite` | 29 |
| 5 | `src/genie/api/queries.py` | `run_query` | `backend.execute` | 38 |
| 6 | `src/genie/cli.py` | `_services` | `DuckDBBackend` | 57 |
| 7 | `src/genie/evals/runner.py` | `benchmark_runner` | `build_guard` | 74 |
| 8 | `src/genie/evals/runner.py` | `benchmark_runner.run` | `backend.execute` | 91 |
| 9 | `src/genie/evals/runner.py` | `benchmark_runner.run` | `rewrite` | 91 |
| 10 | `src/genie/runtime/query.py` | `guard_for` | `SqlGuard` | 10 |
| 11 | `src/genie/session/startup.py` | `prepare_services` | `DuckDBBackend` | 41 |
| 12 | `src/genie/tools/sql_tools.py` | `_run` | `backend.execute` | 46 |
| 13 | `src/genie/tools/sql_tools.py` | `_run` | `rewrite` | 42 |
| 14 | `src/genie/tools/sql_tools.py` | `build_guard` | `SqlGuard` | 32 |
| 15 | `src/genie/tools/sql_tools.py` | `build_tools.run_sql` | `build_guard` | 158 |
| 16 | `src/genie/tools/sql_tools.py` | `build_tools.run_trusted_asset` | `build_guard` | 181 |

对应 `authz-freeze-retire-draft.md` §2.1 的 G1–G12：G1–G5 汇入 #3–#5（`api/queries.py`），G6 与 G7 汇入 #12–#16（`tools/sql_tools.py`），G9 是 #7–#9，G10 是 #1–#2，G11 / G12 的后端实例化是 #6、#11。`src/genie/backends/duckdb_backend.py` 里的 `con.execute(...)`（直连执行）不在 `call_sites` 里——它由 `direct_connection_imports` 与 §5.3 第 4 条覆盖。
