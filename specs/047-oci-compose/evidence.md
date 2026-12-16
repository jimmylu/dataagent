# 047 验收记录

2026-12-15，基线 `ca11b6f`。`git ls-remote origin refs/heads/main` 确认 046 已推送，`gh run view 49581511440 --json status,conclusion` 确认 `quality` 成功。047 使用 Darwin x86_64、Rust 1.98.1、Python 3.14、Docker Desktop 4.100.0、Engine 29.9.3 和 Compose 5.7.1 在本机验证。

## 基线与失败测试

- `python3.14 scripts/check_tls.py target/release` 通过 6 项。
- `python3.14 scripts/check_split.py target/release SplitTests.test_config_files` 在旧服务失败，设置文件路径仍报告缺少目录配置。见 `.artifacts/047-config-red.log`。
- `python3.14 scripts/check_compose.py target/x86_64-unknown-linux-gnu/release -v` 在没有 Dockerfile 时构建失败，见 `.artifacts/047-compose-red.log`。
- `python3.14 scripts/test_harness.py HarnessTests.test_client_package` 在原打包函数不接受 `client_only` 时失败，见 `.artifacts/047-client-red.log`。

## H4701 配置与程序

```sh
export PATH="$PWD/.artifacts/043-tools/bin:$PATH"
cargo zigbuild --locked --offline -p metric-server -p metric-cli --target x86_64-unknown-linux-gnu.2.35 --release -j 6
cargo build --workspace --locked --bins --release
python3.14 scripts/check_split.py target/release -v
python3.14 scripts/check_database_network.py target/x86_64-unknown-linux-gnu/release -v
```

两次构建成功。独立进程 6 项通过。多行目录 JSON 填充到 1 MiB 时成功进入目录连接阶段，超过一字节时拒绝。冲突、缺文件、空内容、非 UTF-8、NUL 和非法 JSON 退出 1，未暴露路径或令牌。旧环境变量与密码文件回归通过。隔离网络 4 项通过，覆盖回环和远程目录、独立 Doris 查询。见 `.artifacts/047-linux.log`、`.artifacts/047-release.log`、`.artifacts/047-split.log` 和 `.artifacts/047-networks.log`。

## H4702–H4705 镜像和受管服务

```sh
docker pull --platform linux/amd64 debian:bookworm-slim
docker pull --platform linux/amd64 debian:trixie-slim
python3.14 scripts/check_compose.py target/x86_64-unknown-linux-gnu/release -v
```

专项通过，用时 159.170 秒。构建时使用 Dockerfile 与专项指定的完整基础镜像摘要。外置数据库为独立的 `postgres:16-alpine` 和 `apache/doris:all-in-one-4.1.3`，第四个容器持有独立 CLI 和临时客户端身份。通过本机 Docker 内部网络访问 `https://metric-api:8443`，没有宿主端口映射。见 `.artifacts/047-compose.log`。

| 验收项 | 观察结果 |
|---|---|
| H4702 | Linux amd64，UID/GID `65532:65532`，入口为服务程序。只读根文件系统、丢弃全部 capabilities、禁止提权和七个只读挂载均符合模板。镜像中无 CLI、Cargo 和运行密钥 |
| H4703 | 缺少任一 Compose 变量时渲染失败。缺失或非法 `managed.json`、直接值与文件冲突时启动失败。模板渲染、容器 inspect 及服务日志未出现测试凭据 |
| H4704 | 独立 CLI 创建 `inventory_metrics` 修订 1，发布 1 绑定 7，`regional` 返回 `[["1","12","12.60"]]`。每轮比对完整响应、查询 UUID 和成功审计事件 |
| H4705 | 依次安装 Debian 12 镜像、升级到 Debian 13、同镜像重建、回退 Debian 12。四个不同容器全部退出 0，原发布历史一致，首次查询状态始终为 `success`，每轮新查询结果一致 |

两版服务使用同一份 047 二进制和外部数据。回退范围为运行时镜像，未验证跨应用版本或目录格式降级。Debian 12 镜像 ID 为 `sha256:f04a51dc2c41e366ffc346260807c6240865caa8ee67eac9cff108f4f23e547e`，Debian 13 镜像 ID 为 `sha256:77637671464706c03d8f0a073bfde8c3abfcb47b74c8f2c722ede62fdb5951c0`。专项结束后 `docker ps` 为空，`docker network ls` 只有默认网络。

### 本地镜像归档

```sh
export METRIC_IMAGE=metric-server:047-test-ca11b6f
docker build --platform linux/amd64 -t "$METRIC_IMAGE" -f deploy/Dockerfile target/x86_64-unknown-linux-gnu/release
docker image save -o .artifacts/047-metric-server.tar "$METRIC_IMAGE"
shasum -a 256 .artifacts/047-metric-server.tar
docker image load -i .artifacts/047-metric-server.tar
docker run --rm --pull=never --network none --read-only --cap-drop ALL "$METRIC_IMAGE" --version
```

同一 Docker 引擎导出后重新载入，打印 `metric-server 0.1.0`。归档 SHA-256 为 `04a5fbc29172c2d07ee147062f4455231f47ed9b0fecfaa2311935ea960b08b9`。用 Python `tarfile` 和 `hashlib` 核对 OCI layout 1.0.0、清单、配置和三个层的长度及摘要。初查只看末层得到空列表，按构建历史逐层复查，`COPY` 仅新增 `usr/local/bin/metric-server`，与构建目录程序逐字节相同。末层执行 `--version` 无新增文件。

## H4706 独立客户端

`python3.14 scripts/test_harness.py` 通过 15 项。运行 `python3.14 scripts/package_service.py --client-only` 和 `python3.14 scripts/package_service.py`。两个 Darwin x86_64 归档分别在空目录解包，`shasum -a 256 -c SHA256SUMS` 均成功。独立 CLI 包只有客户端、集成手册、样例、构建信息和校验文件。服务包保留两程序并包含 Compose 模板。两包 `BUILD.json` 均如实标记 `dirty=true`。

将客户端包的 `bin/metric` 和服务包的 `bin/metric-server` 链接到同一个临时目录，分别执行 `python3.14 scripts/check_split.py "$directory" -v` 与 `python3.14 scripts/check_tls.py "$directory" -v`，共 12 项通过。见 `.artifacts/047-packages.log`。

## 门禁与兼容测试

`python3 scripts/check.py` 通过，补齐客户端包测试后重跑，8 个阶段均退出 0。15 项 Python harness、55 个规格映射、格式、严格 Clippy、Rust 测试、rustdoc、6 项独立进程和 6 项 TLS 测试通过。默认 Rust 测试 266 项通过、0 项失败、21 项忽略。见 `.artifacts/047-check-final.log` 和 `.artifacts/check.log`。

用 046 的目录与查询测试程序驱动本次解包的两个 Release 程序。目录 14 项、查询 16 项均通过，含默认忽略的 17 项。用本轮门禁的测试程序补跑剩余 4 项，连接取消、绑定执行、只读执行、Doris 差分均通过。测试程序名取自对应构建的 `Running` 行。见 `.artifacts/047-compat.log`、`.artifacts/047-doris.log` 和 `.artifacts/047-parity.log`。

```sh
export METRIC_TEST_BIN="$PWD/.artifacts/047-cli-3g0Rjv/bin/metric"
export METRIC_TEST_SERVER_BIN="$PWD/.artifacts/047-service-IOlnM2/bin/metric-server"
(cd crates/metric-cli && ../../target/debug/deps/catalog-daa08dedf375ed76 --include-ignored --test-threads=1)
(cd crates/metric-cli && ../../target/debug/deps/query-492bac44e2cc65f9 --include-ignored --test-threads=1)
(cd crates/metric-doris && ../../target/debug/deps/metric_doris-f97e6deefb8963cb --ignored --test-threads=1)
(cd crates/metric-compiler && ../../target/debug/deps/doris_execution_parity-1f41634c561f525a --ignored --test-threads=1)
```

`git diff --check`、`python3.14 scripts/check_specs.py` 通过。Python 核查 7 份入口文档中的 494 个本地路径，`bash -n` 检查 71 段 Shell，解析 3 段 JSON。未逐条执行全部手册命令。

## 依赖与边界

`.artifacts/audit-tool/bin/cargo-audit audit --db "$HOME/.cargo/advisory-dbs/advisory-db-3157b0e258782691" --no-fetch --file Cargo.lock --deny warnings --json` 退出 1。本地 RustSec 公告库 `e38d1f9528843c0beafa140dfd9f646e74728dec` 报告已知漏洞 0 项，仍有 `chrono`、`chrono-tz` 和 `humantime` 停维告警，未豁免。详见 `.artifacts/047-audit.json`。本轮未修改 Cargo 依赖，未刷新公告库或扫描 Debian 软件包。

本机测试镜像 `metric-server:047-test-ca11b6f` 和归档来自未提交工作区，未发布。未运行 047 远端 CI、跨物理主机验收、多架构交付或生产部署。默认 Compose 没有宿主端口映射。外置数据库连接仍未加密。生产主机权限映射、业务容量、长稳和灾备需继续验收。

## 2026-12-16 单机 CLI 操作手册复验

在 Intel Mac 的 047 工作区执行 [单机操作手册](../../docs/cli-deployment.md)。用 Python 正则提取 Markdown 中的 Bash 代码块，逐段交给 Bash 执行，按平台跳过 Linux 原生编译分支。服务用 `deploy/compose.yaml` 加本机覆盖文件，未改默认模板。主要命令如下。

```bash
cargo build --locked --release -p metric-cli
rustup target add x86_64-unknown-linux-gnu
python3.14 -m venv .artifacts/lab-tools
.artifacts/lab-tools/bin/python -m pip install cargo-zigbuild==0.25.0 ziglang==0.14.1
PATH="$PWD/.artifacts/lab-tools/bin:$PATH" cargo zigbuild --locked --release \
  --target x86_64-unknown-linux-gnu.2.35 -p metric-server -j 6
docker build --platform linux/amd64 -t metric-server:local-lab \
  -f deploy/Dockerfile target/x86_64-unknown-linux-gnu/release
docker image save -o "$HOME/metric-lab/metric-server.tar" metric-server:local-lab
docker run --rm --network none metric-server:local-lab --version
```

两程序均为 `0.1.0`。镜像 ID `sha256:bb157be803b705d8801a277fd918b81e07800b1f9f766809161f8c9ddd5d5b40`。`docker inspect` 核实服务只映射 `127.0.0.1:18443`，两库无宿主端口，`docker network inspect metric-lab-db` 的 `Internal` 为 `true`。

- 第 4 至 7 节在空 PostgreSQL 16 和 Doris 4.1.3 容器中执行。导入四份 SQL 后 `metric.format` 返回 4。库存明细三行，两张证书均通过 `openssl verify`。宿主 `metric model list` 返回空列表，`metric compile` 首列为 `total`。
- 第 8 至 9 节使用 `metric model create`、`publish`、`history`、`query`、`status` 和 `metric audit list`。首次查询 `31b93f2d-0625-440b-b103-e7c7d941cb97` 的定义、发布、绑定为 1、1、7，返回 `[["1","12","12.60"]]`，状态 `success`，审计为 `complete/success`。管理员补入第四行后同一发布返回 `[["1","14","14.80"]]`。单次替换为随机错误令牌后 `metric model list` 返回 `UNAUTHORIZED`，退出 2。
- 预演时 `docker exec -i` 读走后续脚本输入，给就绪探测加了 `</dev/null`。另一次刚重启时读状态得到 `CATALOG_UNAVAILABLE`，改用 `lab_wait_api` 等待 CLI 可读目录。按第 10 节执行 `lab_api stop`、`docker stop`、`docker start`、`lab_ready`、`lab_api up -d` 和 `lab_wait_api`，原查询仍成功，新查询仍为 14 件。保留 `~/metric-lab` 及三个运行容器供本机测试。
- 另用上次构建的 047 程序、独立的 `metric-trial` 资源和回环端口 18444 演练第 11 节换证、重建、查询及清空。结果为 14 件。预演的容器、数据卷、网络、本机标签和临时文件已清理。

```bash
COPYFILE_DISABLE=1 tar -czf .artifacts/metric-lab-source.tar.gz Cargo.toml Cargo.lock rust-toolchain.toml \
  crates deploy/Dockerfile deploy/Dockerfile.dockerignore deploy/compose.yaml docs/cli-deployment.md
shasum -a 256 .artifacts/metric-lab-source.tar.gz
python3 scripts/check.py >.artifacts/047-manual-check.log 2>&1
git diff --check
```

源码包 SHA-256 为 `4158280369b88273face957ca0fcf993f512f81be621507dc2e2c1386fdee355`。核对 187 个文件与工作区逐字节一致，临时目录解压后 `cargo metadata --locked --offline --no-deps --format-version 1` 成功。32 段 Bash 通过 `/bin/bash -n`。项目检查 8 个阶段退出 0，Rust 测试通过 266、失败 0、忽略 21。`git diff --check` 通过。

复用了本机已安装的工具和数据库镜像。没有从空操作系统安装工具、重新下载全部依赖、在解压目录再编译一遍、在 Linux 原生主机或 ARM 机器执行，也未验证生产数据恢复或跨主机访问。工作区源码包仅供本机交接，未发布。
