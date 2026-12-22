# 贡献指南

项目提供 Rust HTTP 服务和 CLI。当前只交付 Doris 只读执行，M5 由实际用户需求触发重评。先读[产品范围](docs/PROJECT.md)、[文档导航](docs/README.md)、[代码阅读指引](docs/blog/rust-code-reading-guide.md)和对应 `specs/<切片>/{spec.md,plan.md}`。历史验证、参考源码和提案用于理解背景。

## 从一次改动开始

1. 使用 Git、Rustup、仓库固定的工具链和 Python 3.11+。准备 C 编译器和 CMake 构建 AWS-LC，使用 OpenSSL 3+ CLI 生成短期测试证书。从仓库根运行 `rustup show`、`cargo test --workspace --all-features --locked --test cli`。初次构建 DataFusion 需要较多时间和磁盘空间。
2. 先描述用户输入、预期输出、错误、权限、预算、兼容性和非目标。按 [SDD](docs/engineering/sdd.md) 修改对应合同。新切片建立 `spec.md`、`plan.md`、`spec.toml`、`tasks.md` 和 `evidence.md`。每项验收有唯一 ID，映射到真实测试文件和名称。
3. 用最小失败用例复现，记录基线及失败原因。只改与目标相关的模块，先跑专项再跑完整门禁。涉及公开行为时按[文档与变更记录](#文档与变更记录)同步更新手册。
4. 记录实际命令、退出结果、环境、失败与限制。未执行的测试单独写明。`implemented` 需要可核对的实现、测试和证据。

## 代码边界

| 改动 | 主要位置 | 重点回归 |
|---|---|---|
| 模型、SQL、类型、规划与生成 | `crates/metric-compiler` | 作用域、粒度、schema、零扫描、NULL、边界和错误 |
| Doris 许可、会话、传输 | `crates/metric-doris` | 完整计划和常量、表漂移、明细保真、取消、结果精度 |
| 模型快照、发布、任务事务 | `crates/metric-catalog` | 工作区、权限、幂等重放、竞争、审计失败回滚、迁移 |
| 路由、并发与脱敏 | `crates/metric-api` | 真实回环、非法请求、超限、断连、超时后的名额释放 |
| 数据库网络 | `crates/metric-db-host` | 回环默认、私网选择、DNS 多地址拒绝、驱动收到的 IP 和端口 |
| 远程传输 | `crates/metric-tls`、`crates/metric-server/src/tls.rs` | 双向校验、明文拒绝、信任库隔离、业务授权和停机 |
| 服务进程与配置 | `crates/metric-server` | 回环、凭据互斥与脱敏、路由组合、历史绑定指纹、信号与停机 |
| 外部目录适配 | `crates/metric-providers` | 只读请求、凭据与信任根、分页、类型映射、错误分类 |
| 语义互操作评估 | `crates/metric-interop` | 规则目录、判定、草稿、差分样本 |
| Rust HTTP SDK | `crates/metric-client` | 依赖隔离、身份、路径、超限、错误分类与脱敏 |
| 客户端命令 | `crates/metric-cli` | 参数、文件、stdin、JSON、退出码及与 HTTP 结果对照 |

`crates/test-support` 是跨 crate 共用的测试代码和数据，用 `#[path]` 引入，不是 workspace 成员。

遵循 [Rust 约定](docs/engineering/rust.md)。保持类型化错误、明确的资源所有权和并发上限。禁止 `unsafe`、`unwrap`、`expect`，避免跨 `await` 持有同步互斥锁。不要放宽验证来消除失败。新增依赖先检查用途、维护状态和影响，更新 `Cargo.lock`。保持 DataFusion、Arrow 和 sqlparser 兼容。

语义改动按[语义测试规范](docs/engineering/semantic-tests.md)准备手算值和独立预期。固定 schema、明细粒度、时区与数据集，分开检验编译器、DataFusion 执行、自动生成的 Doris SQL、真实 CLI 和 HTTP。拒绝用手写 SQL 或只比较 HTTP 200 替代语义断言。新增许可同时加入越界和信息损失拒绝测试。

## 运行验证

```sh
cargo test --workspace --locked --all-features --test catalog -- sigterm_drains_request
cargo test --workspace --locked --all-features --lib -- approved_model_contracts
python3 scripts/check.py
git diff --check
```

`scripts/check.py` 检查 Python harness、规格映射、格式、严格 Clippy、Rust 测试、rustdoc 和三个进程检查（独立进程、双向 TLS、SQL 控制台），日志在 `.artifacts/check.log`。`quality` CI 在推送和 PR 上运行相同入口。独立的 `dependency-security` 工作流使用 `cargo audit --file Cargo.lock --deny unsound`，停维、提示和撤回警告仍逐条打印但不导致失败，不健全（unsound）警告仍导致失败，见 [ADR-006](docs/decisions/006-unmaintained-dependency-exception.md)。用 `cargo deny check advisories` 交叉复核，用 `cargo tree --locked -p metric-server -e normal -i 包名` 查引入路径。记录公告库提交和未修复项，下载失败时单列工具错误。不要添加忽略项或将停维警告数量当作漏洞数量。

以下为独立的本机集成专项。使用非 root 账户，确认 Docker 指向本机并已准备 `apache/doris:all-in-one-4.1.3`。`PATH` 中需要 `initdb`、`pg_ctl`、`psql`、`pg_dump` 和 `pg_restore`。测试会启动临时容器及数据库，串行运行可限制资源占用。只在隔离环境运行，不提供生产凭据。

```sh
cargo test --workspace --locked --all-features \
  --test doris_execution_parity -- --ignored --test-threads=1 --nocapture
cargo test --workspace --locked --all-features --lib -- --ignored --test-threads=1 --nocapture
cargo test --workspace --locked --all-features --test query -- --ignored --test-threads=1 --nocapture
cargo test --workspace --locked --all-features --test catalog -- --include-ignored --test-threads=1 --nocapture
```

### 跨容器数据库专项

使用本机 Docker 的 Unix socket，预先准备上述 Doris 镜像与 `postgres:16-alpine`。准备可在 Doris 镜像内运行的 Linux `metric`、`metric-server` 后运行 `python3.14 scripts/check_database_network.py target/x86_64-unknown-linux-gnu/release`，路径按实际构建目录调整。脚本为每个测试创建内部网络，无宿主端口映射。`DatabaseNetwork` 在服务容器内执行回环 CLI，`RemoteNetwork` 在第三个容器中使用客户端证书访问服务。两组分别核对 PostgreSQL 模型创建和列表版本、无效 Bearer 拒绝、Doris `items` 三个结果值，随后清理网络和容器。

常规门禁在独立进程测试后依次运行 `scripts/check_tls.py` 和 `scripts/check_console.py`。可单独执行 `python3.14 scripts/check_tls.py target/release` 复验交付程序。测试生成临时 CA 和密钥，不使用业务证书。`scripts/check_console.py` 通过伪终端核对 SQL 控制台，只在 Unix 上运行，使用 `target/debug/metric`。

### Compose 受管服务专项

按[容器部署说明](docs/operations.md#docker-compose-部署)准备 Linux amd64 两个程序和 Docker Compose 插件，保留上述两个数据库镜像。构建器需要能获取 `deploy/Dockerfile` 和 `scripts/check_compose.py` 指定摘要的 Debian 13 和 12 基础镜像。运行 `python3.14 scripts/check_compose.py target/x86_64-unknown-linux-gnu/release -v`。仅在本机 Unix socket 和可销毁测试环境运行。镜像里的服务端程序固定取仓库根目录下的 `target/x86_64-unknown-linux-gnu/release/metric-server`，传入的目录只用于客户端二进制 `metric`；该目录下有 `metric-server` 时脚本比对两者摘要，仓库根目录下没有该文件时构建前即失败。

该专项创建随机项目和内部网络，使用临时凭据。它启动外置 PostgreSQL、Doris 和独立 CLI，验证受管镜像权限、拒绝路径、库存发布与审计。先安装 Debian 12 运行时镜像，然后切换到 Debian 13、重建、回退。每轮核实实际镜像 ID 和退出码。结束后清理项目、测试容器及匿名卷、临时镜像标签和网络。构建缓存与基础镜像保留。

### 验证独立交付包

```sh
archive=$(python3 scripts/package_service.py) || exit 1
release_dir=$(mktemp -d) || exit 1
tar -xzf "$archive" -C "$release_dir" || exit 1
(cd "$release_dir" && shasum -a 256 -c SHA256SUMS && bin/metric --version) || exit 1
python3.14 scripts/check_split.py "$release_dir/bin" || exit 1
METRIC_TEST_BIN="$release_dir/bin/metric" METRIC_TEST_SERVER_BIN="$release_dir/bin/metric-server" \
  cargo test --workspace --locked --all-features \
  --test catalog -- --include-ignored --test-threads=1
```

CLI 集成测试可指定 `METRIC_TEST_BIN` 和 `METRIC_TEST_SERVER_BIN` 验收两个程序。默认使用 Cargo 构建的客户端和独立服务端。`METRIC_TEST_041_BIN` 可另外指定 041 二进制进行升级前后启动对照。仅指向可信的本机程序，不要在常规 CI 中设置这些变量。归档不包含数据库、运行凭据或源码。目标平台需额外验收服务管理器、数据库权限、实际负载、备份恢复和告警。

## 隔离恢复演练

仅在可销毁的 Linux 实验容器中执行。使用 `--network none`，不挂载主机目录、数据库卷或 Docker socket。容器内需以 systemd 为 PID 1，安装 Python 3.10+、PostgreSQL 客户端和服务端、MySQL 客户端。准备空白 PostgreSQL 和固定构建 Doris，分别监听回环 5432 和 9030。确认 `postgres` 通过本地套接字管理新库，Doris 临时管理员仅在隔离环境使用。禁止接入真实凭据。按[运维手册](docs/operations.md)预建 `metric` 系统账户，将核验过的 Linux 包解压到 `/opt/metric/current`，将 `scripts/systemd_drill.py` 和 `scripts/managed_load.py` 分别复制到容器的 `/root/drill.py` 与 `/root/managed_load.py`。

核实容器无外部路由、无业务数据且专供本次演练后，在容器内用 root 执行以下操作。

```sh
set -eu
install -d -m 0755 /etc/metric
install -m 0644 /opt/metric/current/metric.service /etc/systemd/system/metric.service
touch /run/metric-disposable
python3 -u /root/drill.py
systemctl show metric.service -p Result -p ActiveState
```

脚本校验归档、unit、进程身份和监听地址，创建随机凭据，用真实查询验证审计写失败、重启阻断和人工核查流程。随后停服，使用 `pg_dump` 和样例明细快照恢复到新库与新表。成功时输出两段耗时、备份后差异和空闲审计状态，正常停止服务。异常时只在隔离环境检查错误，勿公开环境文件和数据库日志。完成后销毁实验容器及临时卷，复测使用新的空白环境。负载复验方法见[运维手册第 7 节](docs/operations.md)。

## 文档与变更记录

文档只写 `main` 已合并的内容。发现手册与代码不符时，以代码为准改手册；规格、计划和验证文档是历史记录，不删除、不改写。

| 位置 | 何时更新 |
|---|---|
| `README.md` | 简介、特性、快速开始、构建与测试、配置、文档索引 |
| `docs/PROJECT.md` | 产品边界或切片状态变化；同时更新页首日期 |
| `docs/guides/` | 控制台、模型目录、模型定义或 Doris 执行的用法变化 |
| `docs/integration.md`、`docs/operations.md` | HTTP、CLI、SDK 合同，部署配置，升级与回退步骤；两份手册随交付包分发 |
| `docs/semantic-interop.md` | 互操作规则、判定或差分资产变化 |
| `docs/engineering/`、`docs/decisions/` | 流程、约束或架构决策变化；ADR 只追加，不改写已有内容 |
| `CHANGELOG.md` | `main` 上已合并、用户可见的变更 |

## 提交前

- 复核 `git status --short` 和 `git diff --cached`，排除 `.artifacts/`、`target/`、`def/`、历史虚拟环境、令牌、行数据和私有配置。
- 保持每个提交可独立说明和回退，沿用 `feat: …（编号）`、`fix: …` 或 `docs: …`。PR 描述关联规格，列出运行证据、风险、升级步骤与回退路径。
- 涉及目录格式时验证旧备份恢复、升级中断、原版本重读及旧程序隔离。涉及服务行为时检查慢请求、取消、重启和不可用状态。
- 合并前核实远端 CI 对应具体 SHA。发布归档、外部写入和生产部署单独授权。
