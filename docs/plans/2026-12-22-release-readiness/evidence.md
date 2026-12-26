# T5 发布定稿验证记录

环境：macOS 15.7.7，x86_64；Python 3.12.5；rustc 1.98.1、cargo 1.98.1。命令都在工作树 `jimmylu/release-prep` 根目录执行。基线是 `main` `a3423a1`。

## 命令与结果

| 步骤 | 命令 | 结果 |
|---|---|---|
| 同步 | `git rebase main` | 无冲突；`111870c` 在 `a3423a1` 之上 |
| 版本 | 根 `Cargo.toml` 的 `[workspace.package] version = "0.2.0"` | `publish = false` 与 `license = "Apache-2.0"` 未动 |
| 锁文件 | `cargo update --workspace --offline` | `Locking 11 packages to latest compatible versions` |
| 锁文件差异 | `git diff --stat Cargo.lock Cargo.toml` | `Cargo.lock` 11 增 11 删，只有 `version = "0.1.0"` → `version = "0.2.0"`；`Cargo.toml` 1 行 |
| 锁文件一致 | `cargo metadata --locked --offline --format-version 1 --no-deps` | 退出码 0；11 个成员都是 `0.2.0`、`Apache-2.0`、`publish=[]` |
| 工作区编译 | `cargo check --locked --workspace --offline` | 退出码 0 |
| 版本断言（改前） | `cargo test --locked --offline -p metric-cli --test cli version_is_available_without_a_server` | 失败，退出码 101：`crates/metric-cli/tests/cli.rs:7` 断言 `metric 0.1.0` |
| 版本断言（改后） | 同上 | 通过，1 项，退出码 0 |
| 规格检查 | `python3 scripts/check_specs.py` | `规格检查: 69个切片，0个错误`，退出码 0 |
| 脚本测试 | `python3 scripts/test_harness.py` | 17 项通过，0.365 s，退出码 0 |
| CLI 子命令核实 | `target/debug/metric catalog --help`、`target/debug/metric model list --help` | `catalog` 只有 `register`、`dependents`、`sync`、`external`；`model list` 存在 |

## 对任务约束的例外

任务约束是"不改 `crates/` 下的源码"。版本号升到 `0.2.0` 后 `crates/metric-cli/tests/cli.rs:7` 的断言失败，经协调者批准，由 T5 把这一行改为 `starts_with("metric 0.2.0")`：只改版本字符串，断言强度不变，产品代码不动。例外仅限这一个测试文件里的这一行，其他 `crates/` 文件没有改。

## 锁文件与第三方许可清单

`Cargo.lock` 只改了 11 个工作区成员的版本，第三方包的名称与版本集合不变（完整 metadata 仍是 390 个第三方包），所以 `THIRD_PARTY_LICENSES.md` 不需要重新生成。

## 未运行

- `python3 scripts/check.py`（完整门禁），由 T7 验收统一执行。
- `cargo test --workspace --all-features --locked` 全量测试；本轮只跑了上面那一个测试。
- `cargo fmt --all --check`、`cargo clippy`。
- 打包（`scripts/package_service.py`）、镜像构建、`scripts/check_compose.py`、`cargo audit`。
- 远端 CI（分支未推送）。
- 任何外部写操作：`git push`、`git tag`、`gh release`、上传制品、`docker push`。

## 限制

- 发布说明与流程文档里的行号引用只复核了本轮改动涉及的：`docs/operations.md:318,496-506,634-644`、`README.md:14`、`specs/043-doris-service-acceptance/evidence.md:3,98-100,146-151`、`specs/063-catalog-acceptance/evidence.md:92,94,102`。043、063 的 evidence 只在文末追加或原行替换，行号不变。
- `docs/operations.md:318` 的修正只核实了命令是否存在，没有在真实外部目录环境里执行。
- `docs/cli-deployment.md` 两处 `0.1.0` 改为 `0.2.0` 后，没有按该文档重新走一遍部署。
- `specs/061-unity-catalog-integration/` 的 `spec.md` 与 `evidence.md` 里也有 `metric catalog list`，本轮按任务范围只改了 `docs/operations.md`，没有改 061。
- `docs/decisions/006-unmaintained-dependency-exception.md:3` 仍写研究文档"分支 `jimmylu/deps-recheck`，提交 `255c655`，尚未合并"；该文档现已在 `main`。本轮没有改 ADR，043 evidence 末尾已加注记。

## T7 发布前验收（2026-12-22）

环境：macOS 15.7.7（Darwin 24.6.0），x86_64，32 GB；Python 3.12.5；rustc 1.98.1、cargo 1.98.1；Docker 29.9.3；PostgreSQL 14.17（Homebrew）；Doris 镜像 `apache/doris:all-in-one-4.1.3`（容器内 `doris-4.1.3-rc02-7126cf65d96`）。基线是 `main` `cd89963`（版本 0.2.0，未推送），工作树 `jimmylu/release-acceptance`。本节只追加，不改前文。

验收目的是找出问题。没有修改产品代码、合同、测试或门禁；发布说明与流程文档也没有改（没有发现明显笔误，出入都涉及状态或范围，列在第 6 项）。

### 1. 完整门禁

| 步骤 | 命令 | 退出码 | 耗时 | 结果 |
|---|---|---|---|---|
| 全部 | `python3 scripts/check.py` | 0 | 405 s（首次完整运行，含编译）；124 s（第二次，全部命中缓存） | 九步全部通过；日志 `.artifacts/check.log` |
| 1 | `python3 scripts/test_harness.py` | 0 | 0.458 s | 17 项通过 |
| 2 | `python3 scripts/check_specs.py` | 0 | 不到 1 s | 69 个切片，0 个错误 |
| 3 | `cargo fmt --all --check` | 0 | 不到 1 s | 无输出 |
| 4 | `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | 0 | 3.35 s（缓存）；首次 6m34s | 无警告 |
| 5 | `cargo test --workspace --all-features --locked` | 0 | 85 s（第二次） | 309 通过、0 失败、51 忽略 |
| 6 | `cargo doc --workspace --no-deps --locked` | 0 | 33.84 s（首次）；2 s（缓存） | `RUSTDOCFLAGS=-D warnings` 下通过 |
| 7 | `python3 scripts/check_split.py` | 0 | 19.798 s | 6 项通过 |
| 8 | `python3 scripts/check_tls.py` | 0 | 5.546 s | 6 项通过 |
| 9 | `python3 scripts/check_console.py` | 0 | 4.000 s | 9 项通过 |

- 首次完整运行在 11:28:41—11:35:26；第二次在 11:35:59—11:38:03，逐步起止时间见 `.artifacts/t7/check-timeline.log`，标准输出见 `.artifacts/t7/check-stdout.log`。逐步耗时除注明"首次"外都取第二次运行。
- 更早一次（10:46 起）在 `cargo test` 编译阶段被机器重启打断，没有结论。
- 测试通过数是 309；063 证据记录的是 308，没有逐项比对差异来源。

### 2. 真实打包

| 步骤 | 命令 | 退出码 | 耗时 | 结果 |
|---|---|---|---|---|
| 工作区 | `git status --porcelain` | 0 | — | 空；HEAD `cd899633ad5337166805fc933a6667d190df42d4` |
| 服务包 | `python3 scripts/package_service.py` | 0 | 2749 s | `.artifacts/metric-darwin-x86_64.tar.gz`，79,419,775 字节，SHA-256 `00f4e5a6b277ee037d6ce8ade931519357fcd1c18a69ccbdde031558bc56defe` |
| 客户端包 | `python3 scripts/package_service.py --client-only` | 1 | 35 s | 失败：`KeyError: 'metric-server'`，没有生成归档 |

服务包核验（解包到新的空目录 `/tmp/t7-verify-service.Ngg7kg`）：

- `shasum -a 256 -c SHA256SUMS`：退出码 0，22 项全部 `OK`。
- `BUILD.json`：`version` 为 `metric 0.2.0`，`base_commit` 为 `cd899633…`（等于 HEAD），`dirty` 为 `false`，`host` 为 `darwin-x86_64`。
- 包内有 `LICENSE`、`THIRD_PARTY_LICENSES.md` 和 `sql/namespaces.sql`、`sql/discovery.sql`、`sql/external.sql`、`sql/external-cleanup.sql`。
- `bin/metric --version` 输出 `metric 0.2.0`，`bin/metric-server --version` 输出 `metric-server 0.2.0`，退出码都是 0。
- `bin/metric compile --request examples/request.json`：
  - 按发布说明原样执行：退出码 1，stderr 为 `{"error":{"code":"SERVICE_UNAVAILABLE"}}`。
  - 启动包内 `bin/metric-server`（监听 127.0.0.1:8080）并设 `METRIC_CATALOG_ADDR=127.0.0.1:8080` 后：退出码 0，`output_schema` 为 `[{"name":"total","nullable":true,"type":"int64"}]`。
  - 直接 `POST /v1/compile` 同一请求文件，结果相同。
  - `METRIC_CATALOG_ADDR=http://127.0.0.1:8080`（带 scheme）仍是 `SERVICE_UNAVAILABLE`：SDK 把地址解析为 `SocketAddr`，只接受 `host:port`。

客户端包缺陷：

- `scripts/package_service.py:78` 的 `'programs': {name: output(binaries[name], '--version') for name in BINARIES}` 遍历两个程序，而 `--client-only` 只构建 `metric`。
- 历史：`d86ac2b`（044）引入时就有这个问题；`13bee4c`（047）改成 `binaries.items()` 后 `--client-only` 可用；`e43e3bc`（063，即 `v0.1.0` 标签提交）改回 `BINARIES`，从那时起一直失败。`scripts/test_harness.py` 直接调用 `package()`，不经过 `main()`，门禁不覆盖这条路径。
- 诊断（不是交付物，产物已删除）：用 `.artifacts/t7/diag/build_client_diag.py` 直接调用 `package()`，`BUILD.json` 只含 `metric` 时归档 8 项、校验和全部 `OK`、`bin/metric --version` 输出 `metric 0.2.0`。缺陷范围仅限 `main()` 这一行。

### 3. 063 的五个验收

| 验收 | 命令（仓库根目录，默认特性） | 退出码 | 耗时 | 结果 |
|---|---|---|---|---|
| H6302 真实包模式 | `METRIC_TEST_SERVICE_PACKAGE=<解包目录> cargo test --locked -p metric-cli --test catalog packaged_upgrade_and_restore -- --ignored --nocapture` | 0 | 58 s（测试 20.54 s） | 通过 |
| H6303 目录规模 | `cargo test --locked -p metric-cli --test catalog catalog_scale -- --ignored --nocapture` | 0 | 1445 s（测试 1444.54 s） | 通过，完整数据量 |
| H6304 故障隔离与恢复 | `cargo test --locked -p metric-cli --test catalog fault_isolation -- --ignored --nocapture` | 0 | 34 s（测试 32.21 s） | 通过 |
| H6305 审计与运行观测 | `cargo test --locked -p metric-cli --test catalog audit_and_status -- --ignored --nocapture` | 0 | 34 s（测试 33.67 s） | 通过 |
| H6301 端到端正确性 | `cargo test --locked -p metric-cli --test catalog stock_detail_end_to_end -- --ignored --nocapture` | 0、0、0 | 48 s、50 s、49 s | 连续三次通过 |

- H6302 用的是本节第 2 项生成的服务包解包目录。
- H6303 实测：登记 1 万张表 361.37 s；创建 1001 个模型 118.52 s，单个最慢 210.38 ms；可见性配置 697,105 字节；列表语句数 6/6/6；准入后后端连接数 400；`peak_rss_kib=65344`。
- 测试自建临时 PostgreSQL（`/tmp/metric-<uuid>`、随机端口）和匿名 Doris 容器（`docker run --rm -d -p 127.0.0.1::9030`），与 P1 的 `metric-accept` 项目和更早的 `metric-lab-*` 容器没有共用端口、名称或网络。结束后没有残留容器和临时目录。
- H6306 边界用例在门禁内运行，通过。详见 [063 证据](../../../specs/063-catalog-acceptance/evidence.md)。

### 4. 镜像与 Compose 专项

| 步骤 | 命令 | 退出码 | 耗时 | 结果 |
|---|---|---|---|---|
| 交叉编译服务端 | `PATH="$PWD/.artifacts/t7/tools/bin:$PATH" cargo zigbuild --locked --offline --release --target x86_64-unknown-linux-gnu -p metric-server` | 0 | 768 s | `target/x86_64-unknown-linux-gnu/release/metric-server`，ELF x86-64，120,313,776 字节 |
| 构建镜像 | `docker build --platform linux/amd64 -f deploy/Dockerfile -t metric-server:t7-cd89963 .` | 0 | 5 s | 镜像 `sha256:06bb724da98d0b89d1fbeffc87ce152b93bc0bbfb0117231947ffd11484c833e` |
| 镜像元数据 | `docker image inspect metric-server:t7-cd89963 --format '{{.Id}} {{.Config.User}} {{.Architecture}} {{.Os}}'` | 0 | — | `linux/amd64`，用户 `65532:65532`，入口 `/usr/local/bin/metric-server`，无标签、无健康检查 |
| 默认用户读许可 | `docker run --rm --pull=never --network none --read-only --cap-drop ALL --entrypoint sh metric-server:t7-cd89963 -ec 'id; ls -ln /usr/share/licenses/metric/; sha256sum /usr/share/licenses/metric/*'` | 0 | — | `uid=65532 gid=65532`；两份文件可读，摘要与仓库文件一致（`14f7aed0…`、`a7fbde17…`） |
| 版本输出 | `docker run --rm --pull=never --network none --read-only --cap-drop ALL metric-server:t7-cd89963 --version` | 0 | — | `metric-server 0.2.0` |
| Compose 专项（第一次） | `python3 scripts/check_compose.py target/x86_64-unknown-linux-gnu/release -v` | 1 | 57 s | 失败：`docker cp …/release/metric` 的源文件不存在 |
| 交叉编译客户端 | `… cargo zigbuild --locked --offline --release --target x86_64-unknown-linux-gnu -p metric-cli` | 0 | 23 s | `target/x86_64-unknown-linux-gnu/release/metric`，ELF x86-64 |
| Compose 专项（第二次） | `python3 scripts/check_compose.py target/x86_64-unknown-linux-gnu/release -v` | 0 | 69 s | 2 项通过 |

- 本机是 macOS，没有交叉链接器，`docs/operations.md:501` 的 `cargo build --target x86_64-unknown-linux-gnu` 不能直接执行。按 047 的做法把 `cargo-zigbuild 0.25.0` 与 `ziglang 0.14.1` 装在 `.artifacts/t7/tools`（虚拟环境），用 `cargo zigbuild` 代替 `cargo build`，其余参数与文档一致。目标三元组按文档用 `x86_64-unknown-linux-gnu`（047 用的是 `x86_64-unknown-linux-gnu.2.35`）。
- 基础镜像没有拉取：`debian:trixie-slim@sha256:8aa5a7bf…` 在本机解析为 `sha256:cf7c9dcedc05…`，与 047 记录的基础镜像 ID 相同。
- 第一次 Compose 专项失败的原因：`scripts/check_compose.py` 的 `prepare()` 要把传入目录里的 `metric`（Linux 客户端）复制进客户端容器，而 `docs/operations.md:501` 与 `release-process.md:55` 只构建 `-p metric-server`。补上 `-p metric-cli` 的交叉编译后通过。
- 测试镜像标签 `metric-server:t7-cd89963` 已删除；专项自建的镜像、网络和容器由脚本自行清理，结束后没有残留。详见 [047 证据](../../../specs/047-oci-compose/evidence.md)。

### 5. 依赖审查

| 命令 | 退出码 | 耗时 | 结果 |
|---|---|---|---|
| `cargo audit --file Cargo.lock --deny unsound` | 0 | 12 s（公告库与索引已缓存）；首次 190 s | `warning: 3 allowed warnings found`；0 条漏洞；401 个依赖 |
| `cargo audit --file Cargo.lock --deny warnings` | 1 | 6 s | `error: 3 denied warnings found!` |
| `cargo audit --file Cargo.lock --deny unmaintained` | 1 | 6 s | `error: 3 denied warnings found!` |

- 本机原先没有 cargo-audit。用 `cargo binstall --no-confirm --install-path .artifacts/t7/audit-tools cargo-audit --version 0.22.1` 装到工作区的忽略目录（签名已校验），并用 `CARGO_HOME=.artifacts/t7/audit-home` 隔离公告库；没有改 `~/.cargo`。
- 公告库提交 `068bac9e95e91bee1954a626d600301380d8cbe2`（2026-12-21 15:47:33 UTC），1673 条公告。
- 三条警告是 chrono 0.4.45（RUSTSEC-2026-0543）、chrono-tz 0.10.4（RUSTSEC-2026-0555）、humantime 2.4.0（RUSTSEC-2026-0542），都是 `unmaintained`，公告里 `patched = []`。
- 网络不稳：前九次运行里，crates.io 的撤回（yanked）检查有 341 个包超时，另有一次公告库 `git fetch` 失败（退出码 1）；第十次运行撤回检查全部完成。日志 `.artifacts/t7/audit-unsound-run10.log`。

### 6. 发布说明事实抽查

核对方式：读文档与代码、配置、锁文件比对；数字用命令计数；样本用真实服务包执行。

| 发布说明里的说法 | 核对结果 |
|---|---|
| 344 个包、156 段许可全文 | 符合。清单表格 344 行（327 个不同包名，多版本分行），`###` 许可全文 156 段 |
| 11 个模型、52 个计划（`README.md:14`） | 符合。`crates/metric-doris/src/models/expected.txt` 52 行、11 个模型；`Model` 枚举 11 个变体；`README.md:14` 引用位置正确 |
| 3 项停维依赖及版本、引入路径 | 符合。`cargo tree -i`：chrono ← arrow-arith 59.3.2 ← arrow ← datafusion 55.2.0；chrono-tz ← arrow-array 59.3.2 ← arrow ← datafusion；humantime ← object_store 0.13.2 |
| cargo-audit 0.22.1 三种模式的退出码、0 条漏洞 | 符合，见第 5 项。`--deny notice` 被 0.22.1 拒绝，与"没有单独的 notice 项"一致 |
| 镜像构建命令（`docs/operations.md:496-506`） | 符合。501 行是 `cargo build …`，505 行是 `sha256sum …`；`deploy/Dockerfile.dockerignore` 只放行三个文件 |
| 0.2.0 版本输出 | 符合，见第 2、4 项 |
| `v0.1.0` 是 2026-12-19 的内部标签 `e43e3bc` | 标签与提交符合；"没有 GitHub Release"没有核对（需要访问私有仓库） |
| 043 未生产放行、四项前置、DataFusion 56 探针 5 项失败 | 符合 `specs/043-doris-service-acceptance/evidence.md:3,98-100,146-151` |
| 063 的三条限制（`:92`、`:94`、`:102`） | 符合 |
| 多出 6 个包、OR 只收录一个全文、基础镜像组件不在清单 | 符合 `specs/047-oci-compose/evidence.md:205-206` 与清单开头 |
| 057 `draft`、058—063 `implemented` | 符合 |
| 容器以 65532:65532 运行、只读根、丢弃 capabilities、无宿主端口、七个密钥 | 符合 `deploy/compose.yaml` |
| 镜像没有 OCI 标签和健康检查 | 符合 `deploy/Dockerfile` 与 `deploy/compose.yaml` |
| 审计接口只给最近 100 条 | 符合 `crates/metric-catalog/src/store/managed/governance.rs:387` |
| 256 KiB 请求上限、1 MiB 密钥文件上限 | 符合 `crates/metric-client/src/lib.rs:13`、`crates/metric-server/src/secret.rs:30` |
| 互操作规则文案 | 符合 `crates/metric-interop/src/rules.rs:103` |
| Gravitino 2.0.0 两份 Ossie 样本都被判 `rejected` | 符合。用服务包实测四个文件（两份模型各 YAML 与 JSON），verdict 都是 `rejected`，无草稿；日志 `.artifacts/t7/assess-gravitino-samples.log` |
| 独立查询路径超限返回 502 `ROW_LIMIT` / `BYTE_LIMIT`、CLI 退出 1 | 行为符合（`crates/metric-api/src/query.rs:58-67`、`crates/metric-cli/tests/query/http.rs:300-301`）；引用出处不精确，见下 |
| 镜像回退只验证到运行时镜像层 | 符合 `specs/047-oci-compose/evidence.md:41` |
| 仓库内没有 SBOM | 符合 |

与事实不符或表述不精确的地方（都没有自行修改）：

1. **客户端包命令失败（阻断）。** `release-notes.md:121` 与 `release-process.md:44` 写的 `python3 scripts/package_service.py --client-only` 退出码 1。详见第 2 项。
2. **发布说明的编译校验步骤照抄不能通过。** `release-notes.md:115` 的 `bin/metric compile --request examples/request.json` 在刚解包、既没有启动服务也没有设 `METRIC_CATALOG_ADDR` 时返回 `SERVICE_UNAVAILABLE`、退出码 1。044 拆分之后 `metric compile` 走服务端，`~/.config/metric/client.json` 只被 SQL 控制台读取。步骤需要补"启动 `bin/metric-server`"和"设 `METRIC_CATALOG_ADDR=127.0.0.1:8080`"。
3. **`release-process.md:19` 的 0.1 行写"未合入、未推送"。** 发布定稿已合入本地 `main`（`cd89963`），只是未推送。属于状态过期。
4. **`release-notes.md:87` 的引用不精确。** `specs/030-doris-query-api/spec.md` 只写"连接、结果和预算错误 502"，没有 `ROW_LIMIT` / `BYTE_LIMIT` 和退出码 1；准确的出处是 `crates/metric-api/src/query.rs` 与 `crates/metric-cli/tests/query/http.rs`。
5. **`release-process.md:46` 写"`BUILD.json` 的 `version` 为 `0.2.0`"。** 实际值是 `metric 0.2.0`（`metric --version` 的完整输出）。
6. **`release-notes.md:57` 写 cargo-audit / rustsec 自身的公告"当前上游没有"。** 公告库里有 `rustsec` 的 RUSTSEC-2020-0051（notice，`unaffected = [">= 0.19.0"]`），没有 `cargo-audit` 的公告；本次扫描的锁文件不含这两个包，所以没有触发。
7. **`release-process.md:55` 与 `docs/operations.md:501` 只构建 `-p metric-server`。** `scripts/check_compose.py` 还需要同目录下的 Linux 客户端 `metric`，按文档命令构建后专项会失败。详见第 4 项。

另外 `docs/decisions/006-unmaintained-dependency-exception.md:3` 仍写 `jimmylu/deps-recheck`"尚未合并"（上文 T5 的"限制"已记录，不在本次允许修改范围）。

### 未运行

- 远端 CI（分支未推送）。
- 24 小时长稳、生产放行、远端部署。
- 任何外部写操作：`git push`、`git tag`、`gh release`、`docker push`。
- `v0.1.0` 的 GitHub Release 是否存在。
- cargo-audit 对自身依赖图的自检。
- 客户端包（命令失败，见第 2 项）。

### 结论

- 第 1、3、4、5 项通过；第 2 项服务包通过、客户端包失败；第 6 项没有发现数字或结论错误，发现 1 个阻断问题和几处文档出入。
- **不建议现在进入发布动作。** 阻断项是客户端包命令失败（`scripts/package_service.py:78`）。修它要改 `scripts/` 下的打包脚本，不在本次允许的改动范围内，需 owner 批准后由负责的 worker 修改，并重跑 `--client-only`、解包核验和 `scripts/test_harness.py`。
- 进入发布动作前建议一并处理第 6 项的 2、3、4、5、7 条；是否修改由 owner 决定。
- 远端 `quality` 与 `dependency-security` 仍未运行（分支未推送）。

## T7b 阻断项修复与复验（2026-12-22）

本节只追加。协调者批准修复 T7 的阻断项并逐条修正 T7 第 6 项的文档出入，全部在 `jimmylu/release-acceptance` 分支上追加提交。没有改 `crates/`、合同与门禁，没有执行 `git push`、`git tag`、`gh release`、`docker push`。分支先 rebase 到 `main`（`14a55fb`），随后 `main` 前进到 `3ef447b`（P1 的三个文件，与本轮无重叠），又 rebase 一次，两次都没有冲突。

### 1. 阻断项：`--client-only` 客户端包

| 步骤 | 命令 | 退出码 | 结果 |
|---|---|---|---|
| 失败测试（未改实现） | `python3 scripts/test_harness.py HarnessTests.test_build_info_lists_only_present_programs` | 1 | `AttributeError: module 'package_service' has no attribute 'build_info'` |
| 失败测试（提取 `build_info`、逻辑未改） | 同上 | 1 | `KeyError: 'metric-server'`，复现缺陷 |
| 修复后 | 同上 | 0 | 1 项通过 |
| harness | `python3 scripts/test_harness.py` | 0 | 18 项通过（修复前 17 项），1.795 s |
| 规格检查 | `python3 scripts/check_specs.py` | 0 | 69 个切片，0 个错误 |
| 真实客户端包 | `python3 scripts/package_service.py --client-only` | 0 | 4 s；`.artifacts/metric-cli-darwin-x86_64.tar.gz`，3,249,308 字节，SHA-256 `20e7078a2f738ab9fdb228fda2d4dcfcf7a5eaa290784f26cb1f28572edeb2af` |
| 完整门禁 | `python3 scripts/check.py` | 0 | 80 s（13:40:29—13:41:50）；`cargo test` 309 通过、0 失败、51 忽略 |

- 修复：`scripts/package_service.py` 把 `main()` 构造 `BUILD.json` 的那段提取为 `build_info(binaries, host)`，`programs` 只列 `binaries` 里实际存在的程序；其余字段不变，服务包的 `BUILD.json` 不变。既有断言未动。
- 解包核验（新的空目录 `/tmp/t7b-verify-client.uvn2kI`，用完已删除）：`shasum -a 256 -c SHA256SUMS` 8 项 `OK`；`BUILD.json` 的 `version` 为 `metric 0.2.0`、`programs` 只含 `metric`、`base_commit` 等于当时的 HEAD、`dirty` 为 `false`；`bin/metric --version` 输出 `metric 0.2.0`；包内 `LICENSE` 与 `THIRD_PARTY_LICENSES.md` 的摘要与仓库文件一致。
- 缺陷来源、门禁未覆盖的原因与逐步日志见 [044 验收记录](../../../specs/044-server-client-split/evidence.md) 的"客户端包回归修复"一节。日志在 `.artifacts/t7b/`。
- 限制：服务包没有重新真实打包，`build_info` 对服务包的行为由单元测试覆盖。真实重跑与门禁在提交 `2683346` 上执行，rebase 后修复提交为 `77b74b5`，内容未变。

### 2. 文档出入

只改与事实不符的地方，不改判断。

| T7 第 6 项 | 位置 | 改动 |
|---|---|---|
| 2 | `release-notes.md:115` | 第 5 步补上先启动包内 `bin/metric-server`（监听 127.0.0.1:8080）并设 `METRIC_CATALOG_ADDR=127.0.0.1:8080`（不带 scheme），再执行 `bin/metric compile`；注明服务未启动或地址未设时返回 `SERVICE_UNAVAILABLE`、退出码 1 |
| 3 | `release-process.md:19` | 0.1 行改为"已合入本地 `main`（合并提交 `fbb62f1`），未推送" |
| 4 | `release-notes.md:87` | 502 `ROW_LIMIT` / `BYTE_LIMIT` 与退出码 1 的出处改为 `crates/metric-api/src/query.rs` 与 `crates/metric-cli/tests/query/http.rs` |
| 5 | `release-process.md:46`、`release-notes.md:113` | `BUILD.json` 的 `version` 由 `0.2.0` 改为实际值 `metric 0.2.0` |
| 6 | `release-notes.md:57` | 改为核实结果：公告库里有 `rustsec` 的 RUSTSEC-2020-0051（notice，`unaffected >= 0.19.0`），没有 `cargo-audit` 的公告，本仓库的锁文件不含这两个包 |
| 7 | `release-process.md:55`、`docs/operations.md:496,501` | 交叉构建命令补 `-p metric-cli`，并注明同一目录下的 Linux 客户端 `metric` 供 `scripts/check_compose.py` 使用 |
| 7（核实中发现） | `release-process.md:66` | `python3 scripts/check_compose.py` 补上必需的目录参数：`python3 scripts/check_compose.py target/x86_64-unknown-linux-gnu/release -v`。不带参数时脚本在 `sys.argv.pop(1)` 处抛 `IndexError`、退出码 1（`.artifacts/t7b/check-compose-noarg.log`） |
| 另外 | `docs/decisions/006-unmaintained-dependency-exception.md:3` | `jimmylu/deps-recheck` 的 `255c655` 由"尚未合并"改为"已合入 `main`"（`git merge-base --is-ancestor 255c655 main` 退出码 0） |

第 3 条的合并提交：T7 第 6 项写的是当时的 `main` 头 `cd89963`；`jimmylu/release-prep` 合入 `main` 的提交是 `fbb62f1`（"merge: T5 发布定稿"），文档里写的是后者。

### 3. 核对后没有改的地方

- `docs/decisions/006-unmaintained-dependency-exception.md:37` 与 `specs/043-doris-service-acceptance/evidence.md` 没有 T7 第 6 项第 6 条那句不准确的表述（全文检索"cargo-audit 自身 / rustsec 自身 / 自检公告"），不需要改。
- `docs/cli-deployment.md` 第 2 节不缺客户端程序：该文档不运行 `scripts/check_compose.py`，Intel Mac 与 Linux 两段的 `-p metric-server` 只用于容器里的服务端，宿主客户端由同节第一条命令构建。
- `specs/043-doris-service-acceptance/evidence.md:155` 也写 `jimmylu/deps-recheck`"尚未合并"，与 ADR-006 第 3 行是同一句过期状态；不在本轮批准的修改范围内，没有改。
- `inventory.md:337` 的 `python3 scripts/check_compose.py` 同样缺目录参数；不在本轮批准的修改范围内，没有改。
- `release-process.md` 第 5 节第 4 步的 `bin/metric compile` 与 `release-notes.md` 原第 5 步是同一句，没有启动服务与设地址；不在本轮批准的修改范围内，没有改。
- `release-notes.md` 没有加受管并发配额上限的已知限制（由协调者补）。

### 4. 复验

文档与验收记录改完后，在提交前的最终工作树上重跑：

| 命令 | 退出码 | 结果 | 日志 |
|---|---|---|---|
| `python3 scripts/check.py` | 0 | 63 s（13:46:07—13:47:10）；harness 18 项；规格检查 69 个切片、0 个错误；`cargo test` 309 通过、0 失败、51 忽略；check_split 6 项、check_tls 6 项、check_console 9 项 | `.artifacts/t7b/check-stdout-final.log`、`.artifacts/t7b/check-wrapper-final.log` |

没有重新打包：第 1 项的客户端包归档与解包核验在修复提交上完成，本节只改文档与验收记录。

## 发布执行记录（2026-12-22）

owner 于 2026-12-22 授权"按照建议顺序全部实施"。本节记录发布流程第 1—9 步的实际命令、结果与限制；第 10 步的文档更新在本次提交里。

### 推送与远端 CI

| 提交 | 内容 | 远端 `quality` |
|---|---|---|
| `c2c691e` | 发布说明补配额已知限制，发布流程更新验收状态 | 运行 50987822613，成功（6 分 42 秒） |
| `4da34ee` | 记录远端 CI 结论与 `main` 已推送的状态；**`v0.2.0` 标签指向这个提交** | 运行 50990580221，成功（11 分 54 秒） |

`dependency-security` 手动触发一次：运行 50987883972，成功（扫描 401 个依赖，3 条停维警告，0 条漏洞）。

### 构建制品

本机是 macOS，服务包与 Linux 客户端包在 Linux amd64 容器里构建（`rust:1.98-slim-*` 加 git、python3 的临时镜像，rustc 1.98.1 与 `rust-toolchain.toml` 一致；挂载本机 registry 缓存，`CARGO_NET_OFFLINE=true`）。

| 构建环境 | 结果 |
|---|---|
| `rust:1.98-slim-trixie`（glibc 2.38） | 编译成功（10 分 08 秒），但产物在 Debian 12 运行时上不可用，见下 |
| `rust:1.98-slim-bookworm`（glibc 2.36） | 编译成功（10 分 17 秒），**发布用的是这一批** |

第一次构建的产物需要 `GLIBC_2.38`。`scripts/check_compose.py` 的回退路径用 `debian:bookworm-slim` 作为运行时镜像，构建在 `RUN ["/usr/local/bin/metric-server", "--version"]` 失败：

```text
/usr/local/bin/metric-server: /lib/x86_64-linux-gnu/libc.so.6: version `GLIBC_2.38' not found
```

这是构建环境选择错误，不是产品缺陷。改用 bookworm 环境重新构建后通过。发布流程第 3 节已补上"构建环境的 glibc 须兼容 bookworm 运行时"的要求。

### 制品核验（bookworm 产物）

| 项 | 结果 |
|---|---|
| 服务包 `metric-linux-x86_64.tar.gz` | 84,540,944 字节；解包后 `shasum -a 256 -c SHA256SUMS` 22 项 `OK`；`BUILD.json`：`metric 0.2.0`、`linux-x86_64`、`base_commit` `4da34ee…`、`dirty` `false`；`sql/` 含四个可选 SQL；含 `LICENSE` 与 `THIRD_PARTY_LICENSES.md` |
| 服务包在 `debian:bookworm-slim` 容器内 | `metric --version` → `metric 0.2.0`；`metric-server --version` → `metric-server 0.2.0`；启动服务后 `METRIC_CATALOG_ADDR=127.0.0.1:8080 bin/metric compile --request examples/request.json` 退出码 0，`output_schema` 只有可空 `int64` 列 `total` |
| 客户端包 `metric-cli-linux-x86_64.tar.gz` | 3,347,126 字节；8 项 `OK`；`programs` 只含 `metric`；容器内 `metric --version` → `metric 0.2.0` |
| 客户端包 `metric-cli-darwin-x86_64.tar.gz`（本机） | 3,249,310 字节；8 项 `OK`；`dirty` `false`；`metric --version` → `metric 0.2.0` |
| `scripts/check_compose.py target/x86_64-unknown-linux-gnu/release -v` | 2 项通过，98.6 秒（bookworm 产物） |

### 镜像

`docker build --platform linux/amd64 --pull=false -f deploy/Dockerfile -t metric-server:4da34ee .` 退出码 0。镜像 ID `sha256:cbed15add28b424aaf36a2caee313200c1ca106bcf47c4cf14db7ba37ce6bb81`，`linux/amd64`，用户 `65532:65532`。`--version` → `metric-server 0.2.0`；以默认用户、只读根文件系统、`--cap-drop ALL` 运行时 `/usr/share/licenses/metric/` 下两份许可可读，摘要与仓库一致（`14f7aed0…`、`a7fbde17…`）。`docker image save` 归档 250,598,400 字节。

### 摘要清单（`SHA256SUMS.txt`，已随 Release 上传）

```text
ec9a2d6cb2f802597901b35e51954f74cb7524e29b90c9106d5039baa35a4691  metric-linux-x86_64.tar.gz
92e8da81eaa5855127eca8afe11d75f60da73101f8c00779574fbff1e314a636  metric-cli-linux-x86_64.tar.gz
96e767bb1ef0b01f0d37019ee48728b0ff178613292680f6e015f7278d704f6d  metric-cli-darwin-x86_64.tar.gz
dfdcd72dfc5053628dc7e00f335b5d8e8be1aa43149c502e1b479891dbf45ab3  metric-server.tar
6cb2c4c7bacc8a405cd357e604f8dc516f88fdc96543ef4c4d15008d5406b5d5  compose.yaml
```

### 标签、Release 与上传

| 步骤 | 命令 | 结果 |
|---|---|---|
| 标签 | `git tag -a v0.2.0 -m "metric_view v0.2.0（内部使用）" 4da34ee` | 标签对象 `8ad7f826`，指向 `4da34ee`；`v0.1.0` 未动 |
| 推送标签 | `git push origin v0.2.0` | `refs/tags/v0.2.0` → `4da34ee` |
| Release 草稿 | `gh release create v0.2.0 --draft --title "metric_view v0.2.0（内部使用）" --notes-file <去状态行的 release-notes.md> --target 4da34ee` | 草稿已建；标题、目标提交、正文（173 行）核对一致 |
| 上传 | `gh release upload v0.2.0 <6 个文件>` | 6 个资产，状态 `uploaded` |
| 下载核验 | `gh release download v0.2.0 -D <空目录>` 后 `shasum -a 256 -c SHA256SUMS.txt` | 5 项全部 `OK` |
| 发布 | `gh release edit v0.2.0 --draft=false` | 发布于 2026-12-22 07:59:37 UTC |

### 未做与限制

- 发布执行阶段没有重跑 `python3 scripts/check.py`（远端 `quality` 在 `4da34ee` 上通过），也没有重跑 063 的五个验收（T7 阶段基于 `cd89963` 的服务包跑过）。
- 服务包与镜像由容器环境构建，没有在实体 Linux amd64 构建机上验证；构建机与交付机器的分离复验没有做。
- 没有 SBOM；镜像没有推注册表；制品没有签名。
- 24 小时长稳、生产放行、目标主机部署没有做。
- 临时构建镜像 `metric-release-builder:local` 与 `metric-release-builder:bookworm` 已删除；`/tmp/m10-release` 下的构建目录与下载核验目录已清理。
