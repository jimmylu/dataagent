# 044 验收记录

2026-12-15，Darwin x86_64、Rust 1.98.1、Python 3.14。基线 `2080809` 已推送，`gh run view 49544734720 --json status,conclusion,headSha` 对应 043 的 `quality` 成功。044 未提交、未推送，以下均为本地验证。

## 决策修订与失败测试

初版保留兼容程序，另交付 `metric-client`。按评审决定删除该二进制及 `metric serve`，将 `metric-client` 限定为 Rust SDK。首版的离线命令和三程序打包记录不作为修订版验收证据。

`python3.14 scripts/check_split.py target/debug` 在修订前基线通过 4 项。修改合同和测试后，`python3.14 scripts/check_split.py target/debug SplitTests.test_split_dependencies SplitTests.test_http_client` 按预期失败，存在第三个程序，且无效地址下 CLI 仍离线编译成功。`python3.14 scripts/test_harness.py HarnessTests.test_service_package` 复现打包脚本仍索取 `metric-client`。

## H4401、H4402 构建与交付

- `cargo check --offline -p metric-client`、`cargo build --offline --locked -p metric-server`、`cargo build --workspace --bins --offline` 和 `cargo build --release --workspace --bins --locked` 通过。锁文件未增加新第三方包或升级第三方版本。
- `cargo tree --locked -p metric-cli -e normal --depth 1` 只列出 `metric-client`、Clap、serde、serde_json、Tokio。`cargo tree --locked -p metric-client -e normal --depth 1` 只列出 reqwest、serde_json、uuid。黑盒门禁另检查两棵完整正常依赖树和可执行目标。CLI 的开发依赖仅用于测试。
- `python3.14 scripts/package_service.py` 生成 `.artifacts/metric-darwin-x86_64.tar.gz`。补充命令帮助后重新打包，`shasum -a 256` 得 `ca8bf4c83877d746a4df47d0919e375bebf51c53987a76f051bd106911c1ae9b`。`tar -xzf` 解包到 `/tmp/metric-044-final.5sTpuT`，`shasum -a 256 -c SHA256SUMS` 通过 14 项。仅含两个可执行文件，`metric` 为 3,288,720 字节，`metric-server` 为 133,811,816 字节。`BUILD.json` 记录版本 0.1.0 和 `dirty=true`。未签名、未发布。

## H4403、H4404 协议与集成

`python3.14 scripts/check_split.py /tmp/metric-044-final.5sTpuT/bin` 通过 4 项。真实进程验证探活、回环、模式冲突、编译、分文件目录重复字段拒绝和 SIGTERM。临时 HTTP 服务核对鉴权隔离、UUID、幂等键、路径、请求响应大小、错误字段、重定向和异常响应。`python3.14 scripts/benchmark_compile.py --binary /tmp/metric-044-final.5sTpuT/bin/metric --samples 4` 成功，6 个样例共 18 组结果，见 `.artifacts/044-v2-packaged-benchmark.json`。只验证脚本和输出一致性，未推断性能变化。

```sh
METRIC_TEST_BIN="$PWD/target/release/metric" \
METRIC_TEST_SERVER_BIN="$PWD/target/release/metric-server" \
cargo test --workspace --all-features --locked --test query --test catalog -- --include-ignored --test-threads=1
```

使用本机临时 PostgreSQL 和 Docker `apache/doris:all-in-one-4.1.3`，每次检查构建 `doris-4.1.3-rc02-7126cf65d96`。目录专项通过 14 项，含发布、回滚、升级、权限、恢复与停机。查询专项通过 16 项，覆盖原始与分文件输入、独立 HTTP 对照、许可拒绝、业务结果、会话恢复、取消与断连清理。两组均为 0 失败、0 忽略。`docker ps` 确认无残留运行容器。未指定历史 `METRIC_TEST_041_BIN`。专项运行期间仅更新 CLI 帮助文案并重新打包。日志见 `.artifacts/044-v2-real.log`。

## 全仓和依赖

`python3 scripts/check.py` 七阶段均退出 0。Python harness 14 项、52 个规格、格式、严格 Clippy、Rust 默认测试 262 项通过且 0 失败、rustdoc 和进程黑盒 4 项通过。默认忽略 21 项，其中目录 7 项、查询 10 项在上述专项中通过，未重跑另外 3 项 Doris 库测试和 1 项差分专项。日志见 `.artifacts/check.log` 和 `.artifacts/044-v2-check.log`。

`git diff --check` 通过。用 Python 核对 463 处文档本地链接，以 `bash -n` 检查 66 段命令，解析 3 段 JSON。语法检查未覆盖所有手册命令的实际运行。

系统 PATH 缺少 `cargo audit`，改用 `.artifacts/audit-tool/bin/cargo-audit audit --db "$HOME/.cargo/advisory-dbs/advisory-db-3157b0e258782691" --no-fetch --file Cargo.lock --deny warnings --json`。复用 043 本地公告库，退出 1，0 条已知漏洞，`chrono`、`chrono-tz`、`humantime` 停维警告仍阻塞严格审查，见 `.artifacts/044-v2-audit.json`。未添加豁免。

本轮未在 Linux 重跑新 unit，未构建 OCI 镜像、开放远程访问或验证跨平台分发。未执行生产部署，043 的目标主机、容量、长稳和灾备限制继续适用。

## 2026-12-22 随包分发许可文件

`scripts/package_service.py` 的 `package()` 增加 `LICENSES = ('LICENSE', 'THIRD_PARTY_LICENSES.md')`，服务包和客户端包都写入这两份文件，`SHA256SUMS` 按原有逻辑覆盖它们，四个可选 SQL 未动。仓库根目录的 `THIRD_PARTY_LICENSES.md` 由 `cargo-about generate --frozen --workspace --fail about.md.hbs --output-file THIRD_PARTY_LICENSES.md` 生成（255,127 字节，SHA-256 `53997abace8147ea47e6a63bc73796967e037e4be73b9dc0ebcb9109c455380d`），是 `metric-server`、`metric` 和 `catalog_upgrade` 在 `x86_64-unknown-linux-gnu` 上依赖图的并集，客户端包只用其中一部分。

```sh
python3 scripts/test_harness.py HarnessTests.test_package_licenses
python3 scripts/test_harness.py
```

实现前第一条失败：`AssertionError: False is not true : 仓库应包含 THIRD_PARTY_LICENSES.md`。实现后两条都通过，harness 共 16 项通过、0 项失败。`test_client_package` 和 `test_service_package` 的清单集合与校验和断言已同步包含两份许可文件。真实打包 `python3 scripts/package_service.py` 和 `--client-only` 未运行，本轮没有重新解包核对归档。镜像侧的构建命令变化和 Debian 版权文件核实见 [047 证据](../047-oci-compose/evidence.md)。

## 2026-12-22 客户端包回归修复（`--client-only`）

上一节记的"`--client-only` 未运行"在 T7 发布前验收时暴露为阻断项：命令退出码 1，客户端包无法生成。本节记录修复与复验。

**缺陷来源。** `e43e3bc`（063，即 `v0.1.0` 标签提交）把 `main()` 里 `BUILD.json` 的 `programs` 构造改回 `for name in BINARIES`；`--client-only` 只构建 `metric`，取 `binaries['metric-server']` 时抛 `KeyError: 'metric-server'`。历史：`d86ac2b`（044）引入时就有这个问题，`13bee4c`（047）改成 `binaries.items()` 后 `--client-only` 可用，`e43e3bc` 改回后从 `v0.1.0` 起一直失败。

**为何门禁没覆盖。** `scripts/test_harness.py` 的打包测试直接调用 `package()`，不经过 `main()`；`scripts/check.py` 的九步里没有 `--client-only`。

**失败证据。** T7：`python3 scripts/package_service.py --client-only` 退出码 1，`KeyError: 'metric-server'`（`scripts/package_service.py:78`），没有生成归档，见 [T7 验收记录](../../docs/plans/2026-12-22-release-readiness/evidence.md) 第 2 项。

**失败测试先行。** `scripts/test_harness.py` 新增 `HarnessTests.test_build_info_lists_only_present_programs`（既有断言未动）：用三个临时可执行文件构造 `binaries`，断言只有 `metric` 时 `programs` 只含 `metric` 且不抛 `KeyError`；三个程序都在时 `programs` 仍是 `metric` 与 `metric-server`；两种情况下字段集合、`base_commit`、`dirty`、`rustc` 的断言相同。

| 步骤 | 命令 | 结果 | 日志 |
|---|---|---|---|
| 1 写测试（未改实现） | `python3 scripts/test_harness.py HarnessTests.test_build_info_lists_only_present_programs` | 失败：`AttributeError: module 'package_service' has no attribute 'build_info'` | `.artifacts/t7b/step1-test-fails.log` |
| 2 提取 `build_info`、逻辑未改 | 同上 | 失败：`KeyError: 'metric-server'`（复现缺陷） | `.artifacts/t7b/step2-extracted-still-fails.log` |
| 3 修复 | 同上 | 通过，1 项 | `.artifacts/t7b/step3-fixed.log` |
| 4 全部 harness | `python3 scripts/test_harness.py` | 18 项通过、0 失败，1.795 s | `.artifacts/t7b/harness-after-fix.log` |

**修复。** `scripts/package_service.py` 把 `main()` 构造 `BUILD.json` 的那段提取为 `build_info(binaries, host)`；`programs` 改为 `{name: output(binaries[name], '--version') for name in BINARIES if name in binaries}`，只列实际构建出的程序。`version`、`host`、`base_commit`、`dirty`、`rustc` 与 `package()` 均未改；服务包的 `BUILD.json` 不变（仍含 `metric` 与 `metric-server`）。`crates/` 未动，合同与门禁未动。`CHANGELOG.md` 的 `[0.2.0]` 段记了这条修复，版本号不变。

**真实重跑与解包核验。** 工作区干净（`git status --porcelain` 为空）时执行：

```sh
python3 scripts/package_service.py --client-only
```

退出码 0，4 s，得到 `.artifacts/metric-cli-darwin-x86_64.tar.gz`，3,249,308 字节，SHA-256 `20e7078a2f738ab9fdb228fda2d4dcfcf7a5eaa290784f26cb1f28572edeb2af`（日志 `.artifacts/t7b/package-client-fixed.log`）。解包到新的空目录 `/tmp/t7b-verify-client.uvn2kI`（用完已删除）：

- `shasum -a 256 -c SHA256SUMS`：退出码 0，8 项全部 `OK`；包内共 9 个文件。
- `BUILD.json`：`version` 为 `metric 0.2.0`；`programs` 为 `{"metric": "metric 0.2.0"}`；`base_commit` 为 `2683346e68675216cf27359f16f8f7b8c0420b84`（等于当时的 HEAD）；`dirty` 为 `false`；`host` 为 `darwin-x86_64`。
- `bin/metric --version` 输出 `metric 0.2.0`，退出码 0。
- 包内 `LICENSE` 与 `THIRD_PARTY_LICENSES.md` 的 SHA-256 分别为 `14f7aed0…` 与 `a7fbde17…`，与仓库根目录的两份文件一致。

**门禁。** `python3 scripts/check_specs.py` 退出码 0（69 个切片，0 个错误）；`python3 scripts/check.py` 退出码 0，80 s（13:40:29—13:41:50；harness 18 项；`cargo test` 309 通过、0 失败、51 忽略；check_split 6 项、check_tls 6 项、check_console 9 项）。日志 `.artifacts/t7b/check-specs.log`、`.artifacts/t7b/check-wrapper.log`、`.artifacts/t7b/check-timeline.log`、`.artifacts/t7b/check-stdout.log`。

**限制。** 服务包的真实打包没有重跑，`build_info` 对服务包的行为由单元测试覆盖（T7 的服务包在修复前生成，`BUILD.json` 与修复后一致）。上述重跑与门禁都在提交 `2683346` 上执行；该提交随后 rebase 到当时的 `main`，内容未变，修复提交现为 `77b74b5`。归档的 `base_commit` 因此是 rebase 前的提交号，正式发布时在合并提交上重新打包即可。
