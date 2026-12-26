# 演示数据快照可复现性核实（只读）

核实日期：2026-12-26 · 核实对象：本工作区 `HEAD` = `fb243e9b3e7c567e84a94be3148c892fcae6dbd6`（核实当时的 `origin/main`；评测集规格 `docs/agent/evals/eval-set-spec.md` 的代码事实核实基线是 `5412fa8`）
执行环境：duckdb 2.0.1（与 `uv.lock` 一致）、Python 3.14；生成代码取自本工作区 `src/`
性质：只读核实。未改代码、未提交、未推送、未开 PR、未动 `main`。

结论先行：**逻辑内容在固定日期锚点下可复现；`.duckdb` 文件字节不可复现（sha256 每次不同）；默认调用路径的日期锚点是 `date.today()`，跨天逻辑内容也不可复现。**

---

## 1. 生成路径与确定性

### 1.1 生成 demo 数据的唯一路径

`src/genie/backends/seed.py:seed_demo_db(path, today=None)` 是唯一写 `data/*.duckdb` 的代码。
`src/genie/workspace/seed.py:seed_workspace` 不碰数据库，只写工作区里的示例看板/查询。

调用点（全部**不传** `today`，即全部取运行当天）：

| 调用点 | 数据位置 |
|---|---|
| `src/genie/cli.py:188` `genie seed` | `<root>/data/demo.duckdb`（`settings.db_path`） |
| `tests/conftest.py:19` `env` fixture | `tmp_path/demo.duckdb` |
| `tests/test_backend.py:11` | `tmp_path/demo.duckdb` |
| `tests/test_semantic.py:14` | `tmp_path/demo.duckdb` |
| `tests/test_session_startup.py:34` | `tmp_path/data/demo.duckdb` |
| `tests/e2e/serve.py:49` | 临时根目录 `demo.duckdb` |

PR #22（分支 `jimmylu/fix-seed-anchor`）把锚点显式化：`genie seed` 新增 `--as-of`，上表的测试与 e2e 调用点改为显式传 `DEMO_AS_OF = 2026-12-24`。该 PR 合入后，本节「全部不传 `today`」与 §4 风险 1 不再成立，以合入后的代码为准。

### 1.2 非确定来源逐项

| 来源 | 是否存在 | 说明 |
|---|---|---|
| 随机种子 | 已固定 | `random.Random(42)`（`seed.py:25`），同一解释器下序列确定 |
| 当前时间 | **存在，且是唯一的实质非确定源** | `today = today or date.today()`（`seed.py:20`）。锚点平移多少天，`sales.orders.order_date` 整体平移多少天 |
| 字典/集合遍历序 | 无 | `REGIONS`/`TIERS`/`CATEGORIES` 是 list，`products` 是按 id 顺序的 list；没有 set/dict 迭代参与生成 |
| 哈希随机化 | 无 | 无 `hash()`/`set` 参与 |
| 浮点累加顺序 | 生成侧无 | `round(product[3] * quantity, 2)`、`round(amount * rng.choice([...]), 2)` 逐行确定；DuckDB 侧 `SUM(DOUBLE)` 在本数据集上未表现出线程数差异（threads=1/2/4/8 结果一致），但这不是通用保证 |
| `uuid4` / `time.time()` | 生成侧无 | `backends/seed.py` 内没有；`workspace/seed.py`、`workspace/store.py` 有（`utcnow()`、`uuid4`），只影响工作区 JSON，不影响数据库内容 |
| 文件内部元数据 | **存在** | DuckDB 文件头校验和、库标识与 catalog 元数据字节每次新建都不同（见 §2.3） |

补充风险（未实测，按版本语义判断）：`random.Random(42)` 的 `choice`/`randrange`/`uniform` 依赖 CPython `random` 实现，跨大版本没有书面保证；文件字节还依赖 duckdb 存储版本（`pyproject.toml` 写 `duckdb>=2.0`，实际由 `uv.lock` 钉在 2.0.1）。

### 1.3 数据量与日期范围（实测）

`today=2026-12-24`（与已有 `data/demo.duckdb` 的锚点一致）：

| 表 | 行数 | 日期列 |
|---|---|---|
| `sales.customers` | 200 | 无 |
| `sales.products` | 20 | 无 |
| `sales.orders` | 800 | `order_date` |

- `MIN(order_date)=2026-06-28`、`MAX(order_date)=2026-12-24`、800 行、`order_date` 与 `amount` 均无 NULL —— 与已知事实一致。
- 日期区间恒为 `[锚点-179 天, 锚点]`（`rng.randint(0, 179)`），两端都取得到。
- 换锚点只动 `orders.order_date`：`today=2026-12-26` → MIN 2026-06-30 / MAX 2026-12-26；`customers`、`products` 的内容哈希不变。
- 参考值：`SUM(amount)=311066.3199999995`、`SUM(discount)=12111.700000000004`（DOUBLE 累加，非精确十进制）。

---

## 2. 同一 commit 连续两次生成：sha256 与差异

命令（固定锚点 `today=date(2026,12,24)`，两次调用完全相同）：

```sh
seed_demo_db("/tmp/seedtest2/run1.duckdb", today=date(2026,12,24))
seed_demo_db("/tmp/seedtest2/run2.duckdb", today=date(2026,12,24))
```

### 2.1 文件 sha256

| 文件 | sha256 | 大小 |
|---|---|---|
| 第 1 次 `run1.duckdb` | `2d0f5ac61d7d3a05b5ac0f89118f34601dbd445bd0c6a36f8e7905ca5ed9d0aa` | 1060864 |
| 第 2 次 `run2.duckdb` | `d6886ab17df9e4abf08879df13437e6c00043cbe471c145404cedcd42303d6cd` | 1060864 |
| 早前另一轮的第 1 次 | `3521d626a4b3958b945899db9aeceebb15252ec08fe4c0a190b5ef984cf2cbab` | 1060864 |
| 早前另一轮的第 2 次 | `4c9195f5cb98a3890045dc9bcc356374a87b562bb79516026e59bf7e234a2ba5` | 1060864 |
| 早前另一轮的第 3 次 | `ccb7c3f6c15ecbece1f8b9d3ab183af7d1f1bb0d90b9444d54fe23dd6eaa0dc3` | 1060864 |
| 本地已有 `data/demo.duckdb`（另一工作副本，未入库） | `00119692aa849d88f56b854240164a9d7271529474687acd1e244699a7f9756b` | 1060864 |

**五次生成的 `.duckdb` 文件 sha256 互不相同。文件级 sha256 不可复现。**

### 2.2 逻辑内容（表、行数、列值排序后哈希）

对每张表取 `DESCRIBE` 列清单 + 全部行按 `repr` 排序后做 sha256：

| 表 | 行数 | 第 1 次 | 第 2 次 |
|---|---|---|---|
| `sales.customers` | 200 | `be9517f2899d593c…` | `be9517f2899d593c…` |
| `sales.products` | 20 | `bbf49ed4f4416424…` | `bbf49ed4f4416424…` |
| `sales.orders` | 800 | `2dc2b619053d0750…` | `2dc2b619053d0750…` |

规范化摘要（canonical digest）：按 `table_name` 字典序遍历 `sales` schema，每表取 `DESCRIBE` 的 (name, type)、`duckdb_tables()` 的表注释、`duckdb_columns()` 的列注释、全部行按 `repr` 排序后序列化（`json.dumps(..., ensure_ascii=False, sort_keys=True)`）再 sha256。

| 对象 | canonical digest |
|---|---|
| 第 1 次 / 第 2 次（锚点 2026-12-24） | `b2a9da3fa81fcd8d28c5f280ed9377bc6b3f3bf2148435fdc6a78019be03a27b` |
| 本地已有 `data/demo.duckdb`（锚点 2026-12-24） | `b2a9da3fa81fcd8d28c5f280ed9377bc6b3f3bf2148435fdc6a78019be03a27b` |
| 默认锚点（`date.today()`=2026-12-26） | `ddf76ebd683ee0356fcc56e30b73891ed4f6c647be00f18cb75cc98d104e850b` |

**本报告的规范化摘要为独立配方，与 PR #22 的 `src/genie/backends/digest.py` 的 `logical_digest` 不可互认，不得用于入库判定。** 入库判定以 `digest.py` 的 `logical_digest` 为准，评测集规格 §7 引用的是该工具的值。

**结论：同一 commit + 固定锚点下逻辑内容完全等价（与本地已有文件也等价）；不固定锚点时 `orders` 逻辑内容改变。**

### 2.3 差异在哪（字节级）

`run1.duckdb` 与 `run2.duckdb` 逐字节比对：文件等长，**共 34 个字节不同，全部落在文件前 13 400 字节内**（1060864 字节的数据页一个字节都没差）：

| 偏移 | 长度 | 内容 |
|---|---|---|
| `0x0000–0x0007` | 8 | 文件头校验和 |
| `0x007c–0x008b` | 16 | 库标识（每次新建随机） |
| `0x3004–0x3007` | 4 | 块头校验和 |
| `0x30a9`、`0x3249`、`0x33e6` 起 | 各 15 | catalog 元数据块（`sales.customers` / `sales.orders` / `sales.products` 条目）内的校验与标识字节 |

即：**只是文件内部头/元数据（校验和、库标识、catalog 元数据）差异，逻辑内容完全一致。** 早前另一轮比对为 37 字节、同样全部在文件头 13.3KB 内，字节数随运行略有出入，位置同类。

### 2.4 聚合结果的线程敏感性（附加核实）

对同一文件用 `SET threads TO 1/2/4/8` 跑 `SUM(amount)`、`SUM(discount)`、`SUM(amount-discount)`、`AVG(amount)`，四次结果完全一致（`311066.3199999995 / 12111.700000000004 / 298954.61999999976 / 388.83289999999937`）。800 行规模下未见并行累加导致的尾数差异；不作为通用保证。

---

## 3. 不可复现部分的最小修法建议

### 3.1 必须先修的：日期锚点

现状 `today = today or date.today()` 让"数据截至今天"成为隐变量，跨天即漂移。最小改动（不改生成算法）：

1. `seed_demo_db` 增加显式锚点默认值，例如 `DEFAULT_AS_OF = date(2026, 12, 24)`，`today: date | None = None` 时用该常量而非 `date.today()`；或由环境变量 `GENIE_SEED_AS_OF` 注入，未设置时用常量。
2. `genie seed` 增加 `--as-of YYYY-MM-DD`（缺省用常量），把锚点写进终端输出，便于记录。
3. `tests/conftest.py`、`tests/test_backend.py`、`tests/test_semantic.py`、`tests/test_session_startup.py`、`tests/e2e/serve.py` 显式传同一锚点；否则测试与 e2e 的 `order_date` 随运行日漂移。
4. 与锚点绑定的相对时间口径同步处理：`agents/sales/agent.yaml` 的 instructions「数据截至今天，用 current_date 计算相对时间」、`src/genie/workspace/seed.py:109` 的示例查询 `CURRENT_DATE - INTERVAL 30 DAY`——它们的结果集随运行日变化，评测必须按 `as_of` 解析为绝对区间。

### 3.2 快照身份用什么哈希

`.duckdb` 文件 sha256 **不能**作为快照身份：同一逻辑内容每次生成都不同，且随 duckdb 版本变化。建议二选一：

- **逻辑摘要（推荐）**：schema + 列类型 + 表/列注释 + 每表全部行按规范排序后的 sha256（配方见 §2.2）。在固定锚点下稳定（`b2a9da3f…`）。
- **规范导出**：`EXPORT DATABASE` 到目录（`schema.sql` + 各表 CSV）后对目录内容做 sha256，可读、可 diff、可入库。

同时把 duckdb 版本钉死（保持 `uv.lock` 冻结 + `uv sync --frozen`；如需更强约束，`pyproject.toml` 由 `duckdb>=2.0` 改为 `duckdb==2.0.1`）。

### 3.3 是否需要把数据快照作为受控制品入库

判断依据：

- **不需要入库二进制**：只要锚点固定 + 逻辑摘要作身份，同一 commit 重算即可得到相同逻辑内容；入库 1 MB 二进制反而引入"仓库文件与 seed 脚本漂移"的第二份权威。
- **需要入库受控快照的情形**：① 无法保证锚点固定（例如后端受管查询用真实数据）；② 评测要求的 `expected_result` 依赖 DuckDB 之外的执行面；③ 需要跨 duckdb 版本长期冻结。这三种情形下入库受控快照（例如 `data/snapshots/demo-as-of-2026-12-24.duckdb` + `SHA256SUMS`，走 Git LFS 或发布制品），并在 `.gitignore` 的 `data/*.duckdb` 之外单列白名单。
- **注意**：任何以"文件 sha256 可重算"为门槛的入库检查今天必然失败（文件头含随机库标识）。必须先改为逻辑摘要/规范导出哈希，或改为入库受控快照。早期草稿曾把本地 `data/demo.duckdb` 的文件 sha256（`00119692aa849d88f56b854240164a9d7271529474687acd1e244699a7f9756b`）当快照身份，现行规格 `docs/agent/evals/eval-set-spec.md` 已改为逻辑摘要，`file_sha256` 仅记录、不参与判定。

---

## 4. 评测与回归对数据路径的依赖

评测运行器在 `src/genie/evals/runner.py`（另有 `src/genie/evals/service.py`）。以下按实际路径描述。

| 消费者 | 数据来源 | 是否依赖仓库里的 `data/*.duckdb` |
|---|---|---|
| `src/genie/evals/runner.py` | 不自己取数据；用传入的 `services.backend` 执行 `expected_sql` 与 agent 生成的 SQL，按 `compare_results`（忽略列名与行序、`repr` 比较、类型敏感）判分 | 否。数据由调用方给；`EvaluationService`（`src/genie/evals/service.py`）用平台 `Services`，即 `settings.db_path` = `data/demo.duckdb`，**运行时需已 seed** |
| `tests/test_evals.py` | 走 `tests/conftest.py` 的 `env` fixture，`seed_demo_db(tmp_path/"demo.duckdb")`，锚点 = 运行当天 | 否 |
| `tests/e2e/serve.py`（web-e2e 后端） | `build_app()` 在**临时根目录**里 `seed_demo_db(root/"demo.duckdb")`，锚点 = 运行当天；同时复制 `agents/sales/agent.yaml`、`config/users.yaml`，托管 `web/dist` | 否。仓库 `data/` 完全不参与；`web/playwright.config.ts` 的 `webServer` 每次新起后端、`reuseExistingServer: false` |
| CI `python` 作业 | `uv sync --frozen` → `uv run ruff check .` → `uv run pytest`；数据全部由各测试 fixture 现场 seed 到 `tmp_path` | 否 |
| CI `web-e2e` 作业 | `uv sync --frozen` + `pnpm --dir web test:e2e` → Playwright 拉起 `uv run python -m tests.e2e.serve`，临时目录现场 seed | 否 |
| 本地 `genie` CLI / `genie serve` / 评测页面 | `settings.db_path` = `<root>/data/demo.duckdb`；文件不存在时 `src/genie/session/startup.py:33` 报 `database ... not found; run \`genie seed\` first` | 是（但由用户本地 `genie seed` 生成，不是仓库文件） |

**没有任何 CI 作业假设 `data/demo.duckdb` 已存在**——所有自动化路径都现场 seed。真正的依赖风险在两处：

1. 所有 seed 调用都不传锚点，测试与 e2e 的 `order_date` 随运行日漂移。当前 `tests/` 里的断言只用到与锚点无关的量（行数 200/800、列名、注释、策略改写），`web/e2e/*.spec.ts` 不断言数据值，所以**今天不会红**；一旦评测集入库绝对区间的 `expected_result`，或 e2e 断言"近 30 天订单"这类相对时间结果，漂移就会变成偶发失败。
2. 评测页面/CLI 依赖本地已 seed 的文件，且该文件不在仓库内、无法按 sha256 校验。

---

## 5. 附：本次核实用到的命令与产物

```sh
# 两次生成（固定锚点）与哈希；生成代码取自本工作区 src/
python /tmp/seedtest3.py
```

产物目录 `/tmp/seedtest2/`（`run1.duckdb`、`run2.duckdb`）与早前 `/tmp/seedtest/` 为临时文件，未写入仓库。
