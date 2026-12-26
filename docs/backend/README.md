# Metric View

> 本文件原为 metric_view 仓库根 README，合并进 data_agent 后移到这里。文中的命令与路径仍在**仓库根目录**执行。平台总览见 [根 README](../../README.md)。仓库现在是 [`jimmylu/dataagent`](https://github.com/jimmylu/dataagent)；原仓库 `jimmylu/metric_view` 的历史经 filter-repo 重写后并入，映射表见 [迁移记录](../agent/migration/README.md)。

Metric View 是一个 Rust 实现的语义层后端。它接收 Spark metric view 0.1 结构的 YAML 定义、请求内的表结构（catalog）和 PostgreSQL 风格的消费查询，编译成 DataFusion 类型化逻辑计划，并通过 HTTP API 和命令行客户端 `metric` 提供服务。

编译路径不扫描数据，也不持久化模型。模型目录、发布和只读执行是可按需启用的受管能力：目录用 PostgreSQL 保存不可变版本、发布记录和审计，查询在部署方核验过的 Doris 明细表上按固定许可计划执行。唯一执行引擎是 Doris。

**当前状态。** 内部版本 `v0.2.0` 已于 2026-12-22 发布，仅供内部使用；发布资产（Linux amd64 服务包、两个客户端包、镜像归档与 `compose.yaml`）仍挂在原仓库的 [GitHub Release](https://github.com/jimmylu/metric_view/releases/tag/v0.2.0)，待 P5 在本仓库重建 Release 后改指新地址。tag `v0.1.0`、`v0.2.0` 已按提交映射表在本仓库重建（目前只在本地，未推送）。交付范围是可信本机或受控网络中的独立后端服务。生产验收仍有阻塞：目标主机、业务峰值、跨日长稳和生产规模恢复尚待验证；严格依赖审查仍有 3 项传递依赖停维，发布前由 owner 批准的书面风险例外放行（[ADR-006](../decisions/006-unmaintained-dependency-exception.md)）。上线前先读 [043 验收结论和限制](../../specs/043-doris-service-acceptance/evidence.md)与[v0.2.0 发布说明](../plans/2026-12-22-release-readiness/release-notes.md)。产品边界见 [docs/PROJECT.md](../PROJECT.md)。

## 特性

- **零扫描语义编译**：返回结果列的名称、类型、可空性和逻辑计划调试文本，不连接数据库。入口是 `POST /v1/compile` 和 `metric compile`。
- **模型定义**：来源可以是表名或受限 SELECT（子查询、CTE、UNION、一次等值 JOIN）；支持计算维度、定点 Decimal、派生度量、`HAVING`、时间类型与时区、日历分桶和时间过滤。
- **高级分析**：同比与环比、月初至今与年初至今、滚动窗口、排名与 Top N、固定粒度与占比、期末库存。
- **Doris 执行许可**：内置 11 个模型、52 个固定计划；每次执行重新核对构建、会话、表结构和明细保真声明。受管临时 SQL 可按账号开启动态执行许可。
- **模型目录**：不可变版本、血缘与变更检查、发布与回滚、撤销、查询状态与取消、脱敏审计、受限 DDL 与退役。
- **统一目录**：格式 5 登记表、模型、字段和依赖；按对象授权的 `SHOW` 与 `DESCRIBE`；会话命名空间；Doris 表注册与表结构演化；Gravitino、Unity Catalog 外部目录的只读同步。
- **语义互操作评估**：判断 Unity Catalog Metric View 或 Ossie 定义能否等价搬进本地模型，给出草稿或差异；只读，不导入。
- **独立进程**：服务端 `metric-server` 与客户端 `metric` 分开构建，客户端经 Rust SDK `metric-client` 访问服务端；远程接入使用双向 TLS 1.3；提供 Linux amd64 非 root 容器镜像。

## 快速开始

需要 Rustup、Git、Python 3.11+ 和 C 构建工具。原生依赖 AWS-LC 另需 CMake，TLS 测试需要 OpenSSL 3+ 命令行。仓库固定 Rust 1.98.1（`rust-toolchain.toml`），`Cargo.lock` 固定依赖。

```bash
python3 scripts/check.py            # 完整门禁：格式、Clippy、测试、rustdoc 和进程检查
cargo run --locked -p metric-server # 监听 127.0.0.1:8080，只提供编译和探活
```

另开终端，从仓库根目录运行客户端：

```bash
export METRIC_CATALOG_ADDR=127.0.0.1:8080
cargo run --locked -p metric-cli -- --help
fixtures=crates/metric-cli/tests/fixtures
cargo run --locked -p metric-cli -- compile --request "$fixtures/request.json"
cargo run --locked -p metric-cli -- compile --name sales_metrics \
  --metric-view "$fixtures/metrics.yaml" --catalog "$fixtures/catalog.json" \
  --query - < "$fixtures/query.sql"
```

`--request -` 和 `--query -` 从 stdin 读取。`GET /healthz` 报告进程存活；`GET /readyz` 在所有模式下只声明 `compile` 能力。

受管模式（目录、发布、SQL 控制台）需要 PostgreSQL 和 Doris，从[单机操作手册](../cli-deployment.md)开始。模型定义与查询写法见[定义模型与查询语义](../guides/modeling.md)。

## 构建与测试

| 程序 | 构建 | 用途 |
|---|---|---|
| `metric-server` | `cargo build --release --locked -p metric-server` | 服务端，持有目录和 Doris 配置，直接启动 HTTP |
| `metric` | `cargo build --release --locked -p metric-cli` | 客户端，供人和 Agent 定义、维护、发布、发现与消费模型 |

`metric` 在进程内调用 `metric-client`，经 HTTP 或 HTTPS 访问 `metric-server`。客户端不离线编译，也不直连数据库。

| 命令 | 作用 |
|---|---|
| `python3 scripts/check.py` | 本地与 CI 共用的完整门禁，日志写入 `.artifacts/check.log` |
| `cargo test --workspace --all-features --locked` | 全部 Rust 测试；需要 Docker、PostgreSQL 或 Doris 的用例默认忽略 |
| `cargo build --release --locked --workspace --bins` | 构建两个程序的 Release 版本 |
| `python3 scripts/package_service.py` | 生成服务包 `.artifacts/metric-<系统>-<架构>.tar.gz`，含格式 5 升级工具 `bin/catalog_upgrade`、`sql/` 下的四个可选 SQL、`LICENSE` 和 `THIRD_PARTY_LICENSES.md`；加 `--client-only` 只生成客户端包，同样含两份许可文件 |
| `python3 scripts/benchmark_compile.py --samples 30` | 测 CLI 调用服务和直接 HTTP 编译的延迟；默认使用 `target/release/metric`，`--server` 指定服务端，`--reference` 指定对照客户端 |

本地门禁通过不等于远端 CI 已通过：合并前要核实远端 CI 对应具体 SHA。

CI 在 push 和 PR 上运行 `quality`（ubuntu-24.04，20 分钟超时），入口就是 `python3 scripts/check.py`。`dependency-security` 每周一和手动触发，运行 `cargo audit --file Cargo.lock --deny unsound`：停维、提示和撤回警告逐条打印但不导致失败，不健全（unsound）警告仍导致失败，见 [ADR-006](../decisions/006-unmaintained-dependency-exception.md)。需要 Docker、PostgreSQL、Doris 或容器的集成专项见[贡献指南](../../CONTRIBUTING.md#运行验证)。

## 配置

服务端按启动参数选择模式，查询和目录互斥：

| 模式 | 启动参数 | 依赖 |
|---|---|---|
| 编译 | `metric-server` | 无数据库 |
| 独立查询 | `metric-server --enable-query` | 一个 Doris 绑定和 `METRIC_QUERY_TOKEN` |
| 纯目录 | `metric-server --enable-catalog` | PostgreSQL 目录格式 2 |
| 受管服务 | `metric-server --enable-catalog --enable-managed` | PostgreSQL 目录格式 4 或 5，Doris |

其他启动参数：

- `--bind <地址>`：监听地址，默认 `127.0.0.1:8080`；未启用 `--mtls` 时只允许回环。
- `--mtls`：启用双向 TLS 1.3，所有路由要求客户端证书。
- `--allow-private-databases`：允许连接隔离私网中的数据库，不改变 HTTP 监听范围。

| 环境变量 | 使用方 | 用途 |
|---|---|---|
| `METRIC_CATALOG_ADDR` | 客户端 | 服务地址，回环 `IP:端口` 或 `https://主机:端口` |
| `METRIC_CATALOG_TOKEN` | 客户端 | 目录、审计和 DDL 的 Bearer 令牌 |
| `METRIC_QUERY_TOKEN` | 两端 | 独立查询的 Bearer 令牌 |
| `METRIC_CLIENT_CERT_FILE`、`METRIC_CLIENT_KEY_FILE`、`METRIC_SERVER_CA_FILE` | 客户端 | 双向 TLS 的客户端证书、私钥和服务端 CA |
| `METRIC_CATALOG_CONFIG` | 服务端 | 目录库连接、逻辑来源和身份 |
| `METRIC_CATALOG_PASSWORD` | 服务端 | 目录库密码 |
| `METRIC_MANAGED_CONFIG` | 服务端 | 受管工作区、来源、Doris 绑定、配额和可选的发现连接 |
| `METRIC_DORIS_CONFIG` | 服务端 | 独立查询的 Doris 绑定 |
| `METRIC_DORIS_PASSWORD` | 服务端 | Doris 只读账号密码 |
| `METRIC_PROVIDERS_CONFIG` | 服务端 | 外部目录实例 |
| `METRIC_SERVER_CERT_FILE`、`METRIC_SERVER_KEY_FILE`、`METRIC_CLIENT_CA_FILE` | 服务端 | 双向 TLS 的服务端证书、私钥和客户端 CA |

`METRIC_CATALOG_CONFIG`、`METRIC_MANAGED_CONFIG`、`METRIC_PROVIDERS_CONFIG` 和两个密码变量另有对应的 `_FILE` 变量，用于从只读挂载的文件读取；同一项的直接变量与 `_FILE` 变量互斥。控制台和 `-c`、`-f` 还支持 `~/.config/metric/client.json`。密码文件格式、私网数据库、外部目录凭据和轮换步骤见[运维手册](../operations.md)。

## 文档索引

| 文档 | 内容 |
|---|---|
| [docs/README.md](../README.md) | 文档导航 |
| [docs/PROJECT.md](../PROJECT.md) | 当前产品边界、切片状态与已知限制 |
| [docs/cli-deployment.md](../cli-deployment.md) | 单机部署教程：编译、打包、建库、发布并查一次库存 |
| [docs/guides/console.md](../guides/console.md) | SQL 控制台与临时查询 |
| [docs/guides/catalog.md](../guides/catalog.md) | 模型目录与受管发布 |
| [docs/guides/modeling.md](../guides/modeling.md) | 定义模型与查询语义 |
| [docs/guides/doris.md](../guides/doris.md) | Doris 执行、许可与本机验证 |
| [docs/integration.md](../integration.md) | HTTP、CLI 与 Rust SDK 接入 |
| [docs/operations.md](../operations.md) | 部署、配置、备份、升级与故障恢复 |
| [docs/semantic-interop.md](../semantic-interop.md) | 外部语义定义的互操作支持矩阵 |
| [docs/engineering/](../engineering/) | SDD 流程、Rust 约束、语义测试、工程验证 |
| [docs/decisions/](../decisions/) | 架构决策记录 |
| [docs/plans/](../plans/) · [specs/](../../specs/) · [validation/](../../validation/) | 历史计划、切片规格与验收证据、验证探针 |
| [CONTRIBUTING.md](../../CONTRIBUTING.md) | 贡献流程、代码边界与验证命令 |
| [CHANGELOG.md](../../CHANGELOG.md) | 变更记录 |

## 许可证

本项目采用 [Apache License 2.0](../../LICENSE)，版权人 jimmylu。`Cargo.toml` 声明 `license = "Apache-2.0"` 与 `publish = false`。第三方许可清单见 [THIRD_PARTY_LICENSES.md](../../THIRD_PARTY_LICENSES.md)，随服务包、客户端包和镜像分发。
