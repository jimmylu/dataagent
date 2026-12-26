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

## 2026-12-22 第三方许可随包与镜像分发（H4707）

在 `jimmylu/pkg-optional-sql` 基线上补齐第三方许可清单，随服务包、客户端包和镜像分发；不生成 SBOM，不改版本号。环境为 Darwin x86_64、Rust 1.98.1、Python 3.12.5、Docker Desktop 4.100.0、Engine 29.9.3。

### 许可字段

`Cargo.toml` 的 `[workspace.package]` 加 `license = "Apache-2.0"`，11 个 `crates/*/Cargo.toml` 各加一行 `license.workspace = true`（清单字段，未改 Rust 源码）。只改根清单时，`cargo metadata --locked --offline --no-deps` 里 11 个 crate 的许可仍为空；加继承行后全部为 `Apache-2.0`。`Cargo.lock` 未变，SHA-256 仍为 `0213c4d83dc1769a78aeb2d28e79bf0d2c245bd71b61a579aef58f7e52ba70c3`。

### 工具

`cargo-about` 0.9.3。crates.io API 显示它是最新版本，发布于 2026-10-26；GitHub `EmbarkStudios/cargo-about` 未归档（`archived=false`），最近提交和 `0.9.3` release 都是 2026-10-26。安装到 `/tmp/metric-view-cargo-about`，命令为 `cargo install --locked --root /tmp/metric-view-cargo-about cargo-about --version 0.9.3 --features cli`（不带 `--features cli` 时没有可执行文件）。未写入 `Cargo.toml`。

### 清单

仓库根目录新增 `about.toml`（目标 `x86_64-unknown-linux-gnu`，收录 normal 与 build 依赖，不含 dev 依赖，忽略工作区 crate，`accepted` 把 MIT 排在 Apache-2.0 之前）和模板 `about.md.hbs`。生成命令：

```sh
cargo-about generate --frozen --workspace --fail about.md.hbs --output-file THIRD_PARTY_LICENSES.md
```

退出 0，stderr 为空。`THIRD_PARTY_LICENSES.md` 为 255,127 字节、6,078 行，SHA-256 为 `53997abace8147ea47e6a63bc73796967e037e4be73b9dc0ebcb9109c455380d`。用 `cargo tree --offline --locked -p <包> -e normal,build --target x86_64-unknown-linux-gnu --prefix none` 取三个二进制依赖图的并集（323 个第三方包），与清单表格逐项相同，每个包至少有一段许可全文。149 段全文里，11 个包在包内没有对应许可文件，用的是 SPDX 标准文本。`aws-lc-sys 0.48.0`、`aws-lc-rs 1.20.0`、`arrow-array 59.3.2`、`matchit 0.8.4`、`zstd-sys 2.1.3+zstd.1.5.7` 的复合声明逐字保留。另有 19 个包在清单里写的是旧式 `MIT/Apache-2.0` 或 `Unlicense/MIT`，工具输出为等价的 `MIT OR Apache-2.0`、`Unlicense OR MIT`，不是逐字保留，清单开头已注明。

### H4707 失败测试与实现

`python3 scripts/test_harness.py HarnessTests.test_package_licenses` 在实现前失败：`AssertionError: False is not true : 仓库应包含 THIRD_PARTY_LICENSES.md`，见 `.artifacts/047-licenses-red.log`。`scripts/package_service.py` 增加 `LICENSES`，把 `LICENSE` 与 `THIRD_PARTY_LICENSES.md` 加进服务包和客户端包，`SHA256SUMS` 逻辑不变，四个可选 SQL 未动。实现后 `python3 scripts/test_harness.py` 16 项通过，见 `.artifacts/047-licenses-green.log`。

### 镜像与构建命令变化

发布说明引用这一条：构建上下文从二进制目录改为仓库根目录。

- 旧命令：`docker build --platform linux/amd64 -f deploy/Dockerfile -t "$METRIC_IMAGE" target/x86_64-unknown-linux-gnu/release`
- 新命令：`docker build --platform linux/amd64 -f deploy/Dockerfile -t "$METRIC_IMAGE" .`

原因是两份许可文件在仓库根目录，不在二进制目录里。`deploy/Dockerfile.dockerignore` 仍以 `**` 排除一切，只放行 `target/x86_64-unknown-linux-gnu/release/metric-server`、`LICENSE`、`THIRD_PARTY_LICENSES.md`。`scripts/check_compose.py`、`docs/operations.md` 和 `docs/cli-deployment.md` 两处已同步为新命令；`docs/cli-deployment.md` 的 Linux 分支改为 `cargo build --locked --release --target x86_64-unknown-linux-gnu -p metric-server`，不再用 `SERVER_DIR`。

验证用的 Linux 程序由 `cargo zigbuild --locked --offline --release --target x86_64-unknown-linux-gnu.2.35 -p metric-server -p metric-cli -j 6` 构建（cargo-zigbuild 0.25.0、ziglang 0.14.1，装在 `/tmp` 的虚拟环境）。第一次构建在后台 60 分钟时限处被停止，从缓存续编 27 分 08 秒后完成。

```sh
docker build --platform linux/amd64 -f deploy/Dockerfile -t metric-server:license-check .
docker run --rm --pull=never --network none --read-only --cap-drop ALL --entrypoint sh metric-server:license-check -ec 'id; ls -ln /usr/share/licenses/metric/; sha256sum /usr/share/licenses/metric/*'
docker run --rm --pull=never --network none --read-only --cap-drop ALL metric-server:license-check --version
```

首次构建成功，上下文传输 120.59 MB（`metric-server` 为 120,291,888 字节，其余是两份许可文件），但 `COPY --chmod=0444` 把新建的 `/usr/share/licenses` 和 `/usr/share/licenses/metric` 目录也设成 0444，UID 65532 读取时报 `Permission denied`。加 `RUN chmod 0555 /usr/share/licenses /usr/share/licenses/metric` 后重建，镜像 `sha256:724e63f1d32bae32cd0c8e5cdeca2f37f016c6bf01528debaccf98049993e4d9` 为 linux/amd64，用户 `65532:65532`，入口 `/usr/local/bin/metric-server`。以默认用户、只读根文件系统、丢弃全部 capabilities 运行，两份文件可读，摘要与仓库文件一致，镜像内没有 CLI、Cargo 和 `/run/secrets`。见 `.artifacts/047-licenses-docker-build.log`、`.artifacts/047-licenses-docker-inspect.log`。

`python3 scripts/check_compose.py target/x86_64-unknown-linux-gnu/release -v` 通过 2 项，用时 161.326 秒，退出 0；H4702—H4705 在新上下文下重跑通过。见 `.artifacts/047-licenses-compose.log`。测试镜像已删除。

### 基础镜像的 Debian 版权文件

```sh
docker run --rm --platform linux/amd64 --entrypoint sh debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0 -ec 'ls /usr/share/doc; find /usr/share/doc -mindepth 2 -maxdepth 2 -type f -name copyright | wc -l; dpkg-query -W | wc -l'
```

基础镜像（镜像 ID `sha256:cf7c9dcedc058a74762f2e1f01f6254e2376f3752452ddb347c1bb2a17618fd7`）保留 `/usr/share/doc`：78 个 dpkg 包对应 76 个目录和 2 个指向 `gcc-14-base` 的符号链接（`libgcc-s1`、`libstdc++6`），76 个目录各有 1 个 `copyright` 文件，没有空文件，共 1.4 MB。`dpkg-query` 的 `License` 字段为空。构建出的镜像里同样是 78 个条目、76 个 `copyright` 文件。没有手工编造 Debian 组件的许可清单，`THIRD_PARTY_LICENSES.md` 开头写明 Debian 组件不在其中、版权文件随镜像原样分发。见 `.artifacts/047-licenses-base-image-doc.log`。

### 未运行与限制

`python3 scripts/check.py` 未运行，由验收官统一执行。`python3 scripts/package_service.py` 的真实打包未运行，包内容由 harness 用假二进制验证。`cargo fmt`、`clippy`、`test`、`doc` 未运行（未改 Rust 源码）。清单里 `OR` 表达式只收录按优先级选中的一个许可（`MIT OR Apache-2.0` 收录 MIT）。基础镜像含 LGPL 组件（如 glibc），不在 Cargo 依赖图内。

## 评审后修订

评审追加六条意见，逐条处理如下。本节的所有数字都来自实际运行，生成与验证在提交前完成。

### 第 1 条 清单覆盖平台

`about.toml` 的 `targets` 从一个扩为六个：`x86_64-unknown-linux-gnu`、`aarch64-unknown-linux-gnu`、`aarch64-apple-darwin`、`x86_64-apple-darwin`、`x86_64-pc-windows-msvc`、`aarch64-pc-windows-msvc`。前四个是评审要求的最小集合，后两个是同架构的另外两个常见主机平台；`cargo tree` 的并集显示后两个不新增任何包。

先核实了 cargo-about 0.9.3 能否对非本机目标生成：锁文件里 401 个包在本机 registry 缓存里都有解压后的源文件，`cargo metadata --locked --offline` 成功，`--frozen` 生成退出 0，没有执行 `cargo fetch`，也没有访问网络。六个目标里没有本机（`aarch64-apple-darwin`）以外的构建，生成只读元数据与源文件。

生成命令（仓库根目录）：

```sh
cargo install --locked --root /tmp/metric-view-cargo-about cargo-about --version 0.9.3 --features cli
/tmp/metric-view-cargo-about/bin/cargo-about generate --frozen --workspace --fail about.md.hbs --output-file THIRD_PARTY_LICENSES.md
python3 scripts/label_exception_licenses.py THIRD_PARTY_LICENSES.md
```

两条命令都退出 0，stderr 为空。安装目录在 `/tmp`，没有写进 `Cargo.toml`，本次任务结束时已删除。

### 清单规模前后变化

| | 修订前 | 修订后 |
|---|---|---|
| 目标 | `x86_64-unknown-linux-gnu` | 六个目标 |
| 表格里的包 | 323 | 344 |
| 全文段落 | 149 | 156 |
| 字节 | 255,127 | 266,588 |
| 行数 | 6,078 | 6,296 |
| SHA-256 | `53997abace8147ea47e6a63bc73796967e037e4be73b9dc0ebcb9109c455380d` | `a7fbde174005d4a8602bdcc067f35b149a3ac4f17d5457f52e653ad3e729fa5b` |

用 `cargo tree --offline --locked -p <包> -e normal,build --target <目标> --prefix none` 取三个二进制在每个目标上的依赖图：六个目标依次为 323、323、326、326、323、323 个包，并集 338 个。清单表格包含这 338 个，另外多出 6 个。

### 多出的 6 个包

`schannel 0.1.30`、`windows-core 0.62.2`、`windows-implement 0.60.2`、`windows-interface 0.59.3`、`windows-result 0.4.1`、`windows-strings 0.5.1`。原因是 cargo-about 底层的 krates 0.21.3 对目标相关的依赖边逐条判断，任一目标匹配就收录，不同目标的边因此会互相接通：

- `rustls-native-certs 0.8.5` 只在 `cfg(all(unix, not(android), not(apple), not(wasm32)))` 下被 `rustls-platform-verifier 0.7.1` 依赖，它对 `schannel` 的依赖边是 `cfg(windows)`。两个目标拼在一起，`schannel` 就进了清单。
- `iana-time-zone 0.1.65` 只出现在 Linux 和 macOS 的依赖树里，它对 `windows-core 0.62.2` 的依赖边是 `cfg(target_os = "windows")`，`windows-core` 再带出另外四个。

所以清单是并集的超集，这 6 个包不在任何单一目标的构建里。评审报告说 Windows 客户端链接 `schannel`，与依赖树不符：`cargo tree -p metric-cli --target x86_64-pc-windows-msvc` 是 117 个包，不含 `schannel`，全部在清单内。清单多收这 6 个包不影响"客户端在所列目标上构建时依赖都在清单内"这句话，头部和 `about.toml` 注释都写明了超集这一点。

### 许可声明来自 crate 源文件

用 `tomllib` 读了清单里 344 个包在 registry 源目录下的 `Cargo.toml`，取 `[package].license` 与表格逐项比较。324 个逐字一致；20 个是旧式斜杠写法，工具输出为等价的 `OR` 形式（`MIT/Apache-2.0` 显示为 `MIT OR Apache-2.0`，`Unlicense/MIT` 显示为 `Unlicense OR MIT`），比修订前多 1 个（`winapi 0.3.9`）。没有 `license` 键缺失、只靠 `license-file` 的包。每个包至少出现在一段全文的"适用包"里，没有只有声明没有全文的包。156 段全文里，151 段取自包内许可文件，5 段在包内没有对应文件，用的是 SPDX 标准文本，覆盖 21 个包。

### 第 2 条 ar_archive_writer 的 WITH 例外

采纳首选方案。`ar_archive_writer 0.5.5` 的源目录里有 `LICENSE.txt`，含完整的 "LLVM Exceptions to the Apache 2.0 License"。cargo-about 0.9.3 按基础许可给段落命名，无法用配置改成带例外的标识，所以新增 `scripts/label_exception_licenses.py` 在生成后改标：

- 段落标题改为 `Apache-2.0 WITH LLVM-exception：Apache License 2.0（含 LLVM-exception 例外条款）`。
- 段落全文 12,263 字节，与 crate 源里的 `LICENSE.txt` 逐字节相同。
- 该包只出现在这一段，不再出现在 `Apache-2.0` 段。

失败测试先行：`python3 scripts/test_harness.py HarnessTests.test_label_exception_licenses` 在实现前因 `ModuleNotFoundError: No module named 'label_exception_licenses'` 失败，见 `.artifacts/047-licenses-red-label-exception.log`。实现后同一测试通过。脚本对混合段落、来源不是包内许可文件的段落、找不到段落三种情况抛 `RuntimeError`，重复运行不改动文件。

### 第 3—6 条

- 第 3 条：`scripts/check_compose.py` 的 `build()` 在构建前断言仓库根目录下 `target/x86_64-unknown-linux-gnu/release/metric-server` 存在，传入目录里有同名文件时比对 SHA-256。`CONTRIBUTING.md` 写明镜像固定取仓库根目录下的这个文件，传入目录只用于客户端二进制 `metric`。
- 第 4 条：`docker run sh -ec` 的检查里加了 `test -r` 两条断言。`spec.toml` 里每个 ID 只映射一个测试，所以没有扩大 H4707 的范围，而是新增 H4708「镜像内 `/usr/share/licenses/metric/` 下的 `LICENSE` 与 `THIRD_PARTY_LICENSES.md` 对 UID 65532 可读」，映射到 `scripts/check_compose.py` 的 `build`；H4707 仍映射 `scripts/test_harness.py` 的 `test_package_licenses`。这是对"扩到镜像侧"的一种实现，三处一致指 H4707 的文字、spec.toml 的映射和 check_compose 的断言。
- 第 5 条：`README.md` 第 59 行、`docs/operations.md` 第 49 行和第 508 行的包内容描述都补了"含 `LICENSE` 与 `THIRD_PARTY_LICENSES.md`"。
- 第 6 条：清单头部和 `about.toml` 注释都写明生成时的 cargo-about 版本是 0.9.3。

### 生成后的验证

| 命令 | 结果 | 日志 |
|---|---|---|
| `python3 scripts/test_harness.py` | 17 项通过 | `.artifacts/047-licenses-t10-harness.log` |
| `python3 scripts/check_specs.py` | 69 个切片，0 个错误 | `.artifacts/047-licenses-t10-check-specs.log` |
| `python3 scripts/check_compose.py target/x86_64-unknown-linux-gnu/release -v` | 2 项通过，118.874 秒 | `.artifacts/047-licenses-t10-compose.log` |
| `docker build --platform linux/amd64 --pull=false -f deploy/Dockerfile -t metric-licenses-t10:verify .` | 退出 0 | `.artifacts/047-licenses-t10-docker-build.log` |
| 以默认用户 65532 运行镜像并读两份许可文件 | 可读，摘要 `a7fbde17…` 与仓库文件一致，表格 344 行 | `.artifacts/047-licenses-t10-docker-licenses.log` |

测试镜像已删除。

### 变基后复验

提交后执行 `git rebase main`（本地 `main` 为 `6f20a04`，含 T4 合并与 T9 的 040 H4004），两个提交都无冲突。`main` 在 `efa422c` 之后改过 `crates/metric-api/src/catalog/managed.rs`、`crates/metric-interop/src/rules.rs`、两处验收测试、`docs/operations.md` 和 `scripts/test_harness.py`，没有改 `deploy/`、`scripts/check_compose.py`、`scripts/package_service.py`。变基后在新的树上重跑：

| 命令 | 结果 | 日志 |
|---|---|---|
| `python3 scripts/test_harness.py` | 17 项通过 | `.artifacts/047-licenses-t10-harness-rebase.log` |
| `python3 scripts/check_specs.py` | 69 个切片，0 个错误 | `.artifacts/047-licenses-t10-check-specs-rebase.log` |
| `python3 scripts/check_compose.py target/x86_64-unknown-linux-gnu/release -v` | 2 项通过，148.516 秒 | `.artifacts/047-licenses-t10-compose-rebase.log` |

变基后没有重新生成清单（`Cargo.lock` 与 `crates/*/Cargo.toml` 未变），也没有重跑单独的 `docker build`。

### 仍然存在的限制

- `python3 scripts/check.py` 未运行，由验收官统一执行；`cargo fmt`、`clippy`、`test`、`doc` 未运行（未改 Rust 源码）。
- `python3 scripts/package_service.py` 的真实打包未运行，包内容由 harness 用假二进制验证。
- 镜像检查用的 Linux 程序是基于分支基点 `efa422c` 编译的，没有在 rebase 后重编。
- `OR` 表达式只收录按优先级选中的一个许可（`MIT OR Apache-2.0` 收录 MIT）。
- 20 个包的声明是等价的 `OR` 形式，不是源清单里的斜杠写法。
- 基础镜像的 Debian 组件不在 Cargo 依赖图里，清单不包含它们。
- 在六个目标之外的平台构建的客户端包可能链接清单之外的依赖。
- 清单是三个二进制依赖图并集的超集，多出上面 6 个包。

## 发布前验收（2026-12-22，T7）

发布前验收在 `main` `cd89963`（版本 0.2.0）上重做镜像构建与 Compose 专项。环境：macOS 15.7.7，x86_64；Docker 29.9.3；cargo-zigbuild 0.25.0、ziglang 0.14.1（装在 `.artifacts/t7/tools` 虚拟环境）。

| 步骤 | 命令 | 退出码 | 耗时 | 结果 |
|---|---|---|---|---|
| 交叉编译服务端 | `PATH="$PWD/.artifacts/t7/tools/bin:$PATH" cargo zigbuild --locked --offline --release --target x86_64-unknown-linux-gnu -p metric-server` | 0 | 768 s | `target/x86_64-unknown-linux-gnu/release/metric-server`，ELF x86-64，120,313,776 字节 |
| 构建镜像 | `docker build --platform linux/amd64 -f deploy/Dockerfile -t metric-server:t7-cd89963 .` | 0 | 5 s | 镜像 `sha256:06bb724da98d0b89d1fbeffc87ce152b93bc0bbfb0117231947ffd11484c833e` |
| 镜像元数据 | `docker image inspect metric-server:t7-cd89963 --format '{{.Id}} {{.Config.User}} {{.Architecture}} {{.Os}}'` | 0 | — | `linux/amd64`，用户 `65532:65532`，入口 `/usr/local/bin/metric-server`，无标签、无健康检查 |
| 默认用户读许可 | `docker run --rm --pull=never --network none --read-only --cap-drop ALL --entrypoint sh metric-server:t7-cd89963 -ec 'id; ls -ln /usr/share/licenses/metric/; sha256sum /usr/share/licenses/metric/*'` | 0 | — | `uid=65532 gid=65532`；两份文件可读，摘要 `14f7aed0…`、`a7fbde17…` 与仓库文件一致 |
| 版本输出 | `docker run --rm --pull=never --network none --read-only --cap-drop ALL metric-server:t7-cd89963 --version` | 0 | — | `metric-server 0.2.0` |
| Compose 专项（第一次） | `python3 scripts/check_compose.py target/x86_64-unknown-linux-gnu/release -v` | 1 | 57 s | 失败：`docker cp …/release/metric` 的源文件不存在 |
| 交叉编译客户端 | `… cargo zigbuild --locked --offline --release --target x86_64-unknown-linux-gnu -p metric-cli` | 0 | 23 s | `target/x86_64-unknown-linux-gnu/release/metric`，ELF x86-64 |
| Compose 专项（第二次） | `python3 scripts/check_compose.py target/x86_64-unknown-linux-gnu/release -v` | 0 | 69 s | 2 项通过 |

- 本机是 macOS，没有交叉链接器，`docs/operations.md:501` 的 `cargo build --target x86_64-unknown-linux-gnu` 不能直接执行；用 `cargo zigbuild` 代替 `cargo build`，其余参数与文档一致。目标三元组按文档用 `x86_64-unknown-linux-gnu`（本文件此前用 `x86_64-unknown-linux-gnu.2.35`）。
- 基础镜像没有拉取：`debian:trixie-slim@sha256:8aa5a7bf…` 在本机解析为 `sha256:cf7c9dcedc05…`，与本文件记录的镜像 ID 相同。
- 第一次 Compose 专项失败的原因：`scripts/check_compose.py` 的 `prepare()` 要把传入目录里的 `metric`（Linux 客户端）复制进客户端容器，而 `docs/operations.md:501` 与 `release-process.md:55` 只构建 `-p metric-server`。按文档命令构建后专项会在 `docker cp` 处失败；补上 `-p metric-cli` 的交叉编译后通过。文档是否补 `-p metric-cli` 由 owner 决定，本次没有改文档。
- 测试镜像标签 `metric-server:t7-cd89963` 已删除；专项自建的镜像、网络和容器由脚本自行清理，结束后没有残留。
