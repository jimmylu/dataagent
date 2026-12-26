# data_agent

一个仓库，两层能力：**Genie 问数智能体平台**（Python + Web）与 **Metric View 语义层后端**（Rust）。两层各自独立构建、独立部署，**目标态**通过 HTTP 合同接入；该合同尚未落地，平台层今天对后端零 HTTP 调用（见 [docs/PROJECT.md](docs/PROJECT.md)、[ADR-007](docs/decisions/007-process-and-mode-boundaries.md)、[ADR-008](docs/decisions/008-action-ownership-and-registry.md)）。本 README 是平台总览，各层的完整说明在各自的文档入口。

| 层 | 位置 | 文档入口 | 门禁 |
|---|---|---|---|
| 平台与智能体（Genie） | `src/genie/`、`tests/`、`agents/`、`config/`、`web/` | [docs/agent/README.md](docs/agent/README.md) | `uv run ruff check .`、`uv run pytest`、`pnpm lint` / `pnpm build` / `pnpm test` |
| 语义层后端（Metric View） | `crates/`、`specs/`、`scripts/`、`validation/`、`deploy/` | [docs/backend/README.md](docs/backend/README.md)、[docs/README.md](docs/README.md) | `python3 scripts/check.py`（九阶段）、`python3 scripts/check_specs.py` |

## 两层各做什么

**Genie（平台与智能体层）。** 仿 Databricks Genie 系列的问数智能体：Genie Agents（`agents/<id>/agent.yaml` 定义）、Genie One（统一入口与路由）、Genie Code（页面级助手）。**产品写操作（动作）在平台层只实现一次**（`src/genie/actions/` 的动作注册表：入参校验、权限判定、审计、失败回滚与撤销），Rust 后端不实现动作，只提供被动作调用的查询、目录与口径能力（见 [ADR-008](docs/decisions/008-action-ownership-and-registry.md)）。`genie serve` 同时提供 HTTP API 与六个 Web 产品面（问数、SQL 工作区、仪表盘、数据目录、Agent 构建器、治理）。详见 [docs/agent/README.md](docs/agent/README.md)。

> **过渡期冻结路径（不是目标态）。** 平台侧的 **DuckDB 只读后端**（`src/genie/backends/duckdb_backend.py`）冻结为「不新增指标语义、不作为口径权威、仅服务本地演示」。平台侧的**数据授权**（`src/genie/policy/sql_guard.py`：只读校验、表白名单、行过滤与列掩码、行数上限）在过渡期仍是唯一执行点，冻结为「只修 bug、不新增语义、不得放宽现有限制」，**不降级为演示**；其退役条件由安全与治理工程师另定。目标态下身份、授权、数据访问与后端侧审计都归后端，平台只转发、不做数据权限判定（ADR-007 决策 3、决策 4）；在身份透传与 `metric-duckdb` 两个切片落地前，问数结果只作演示，不计入 60 题评测与试点验收。

**Metric View（语义层后端）。** Rust 实现的语义层后端：接收 Spark metric view 0.1 结构的 YAML 定义、请求内的表结构和 PostgreSQL 风格的消费查询，编译成 DataFusion 类型化逻辑计划，通过 HTTP API（`metric-server`）与命令行客户端 `metric` 提供服务；模型目录、发布与只读执行是可按需启用的受管能力。详见 [docs/backend/README.md](docs/backend/README.md) 与 [docs/PROJECT.md](docs/PROJECT.md)。

引擎现状：后端的规划层是 DataFusion，执行引擎目前是 Doris（硬依赖，feature 化另立切片）；平台层的 SQL 后端是 DuckDB 只读实现，**属过渡期冻结路径**（见上方说明与 ADR-007 决策 4 的退役条件）。规划层保留 DataFusion、执行层收敛到 DuckDB 的引擎替换是独立切片，不在本次仓库合并范围内。

## 快速开始

平台层（Python 3.14 + [uv](https://docs.astral.sh/uv/)，命令在仓库根执行）：

```bash
uv sync
cp .env.example .env        # 填入 MINIMAX_API_KEY
uv run genie seed           # 生成演示库 data/demo.duckdb
uv run genie                # 交互式会话
uv run genie serve          # 平台服务（默认 http://127.0.0.1:8000）
uv run pytest               # 测试（不调用真实模型）

cd web                      # 前端：Node 22 + pnpm
pnpm install
pnpm build                  # 产物在 web/dist，由 genie serve 托管
```

后端层（Rustup、Git、Python 3.11+、C 构建工具；工具链由 `rust-toolchain.toml` 固定）：

```bash
python3 scripts/check.py            # 完整门禁：格式、Clippy、测试、rustdoc 与进程检查
cargo run --locked -p metric-server # 监听 127.0.0.1:8080，只提供编译和探活
```

## 规格体系

仓库里并存两套规格，边界见 [AGENTS.md](AGENTS.md)：

- `specs/`：Rust 后端的切片规格与验收证据（`spec.toml`、`spec.md`、`plan.md`、`tasks.md`、`evidence.md`），由 `scripts/check_specs.py` 做机器门禁。
- `openspec/`：平台与智能体层的需求与变更（能力规格在 `openspec/specs/`，变更与归档在 `openspec/changes/`）。

## 目录结构

```
crates/  Cargo.toml  Cargo.lock  rust-toolchain.toml   Rust workspace（11 个成员 + test-support）
specs/                Rust 后端切片规格与验收证据
scripts/              后端门禁与发布脚本（check.py、check_specs.py 等）
validation/  deploy/  about.toml  about.md.hbs  THIRD_PARTY_LICENSES.md
docs/                 后端手册（PROJECT、operations、integration、decisions、engineering、guides…）
docs/backend/         后端 README（原仓库根 README）
docs/agent/           平台层文档：README、configurable-subagent.md、plans/、research/
openspec/             平台与智能体层的规格与变更
src/genie/  tests/    Python 智能体层与测试
agents/  config/      agent 定义与用户/数据策略
web/                  前端（Vite + React），构建产物在 web/dist
AGENTS.md  CLAUDE.md  CONTRIBUTING.md  CHANGELOG.md  CODE_OF_CONDUCT.md
```

## 许可证

本仓库采用 [Apache License 2.0](LICENSE)，版权人 jimmylu。Rust 依赖的第三方许可清单见 [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md)。
