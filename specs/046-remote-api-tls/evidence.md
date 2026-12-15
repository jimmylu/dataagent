# 046 验收记录

2026-12-15，在 Darwin x86_64、Rust 1.98.1、Python 3.14、OpenSSL 4.0.3 和本机 Docker Desktop 上验证。`git ls-remote origin refs/heads/main` 确认基线为 `12b0c35`。`gh run view 49572563886 --json status,conclusion,headSha` 确认 045 的 `quality` 成功。以下 046 结果均为本地验证。

## 基线和失败测试

`python3.14 scripts/check_split.py target/debug` 通过 5 项。实现前执行 `python3.14 scripts/check_tls.py target/debug`，原始 4 项因旧服务拒绝 `--mtls` 失败，见 `.artifacts/046-red.log`。停机和轮换用例在实现后补充。

## H4601–H4604、H4607–H4608 进程与协议

```sh
cargo build --offline -p metric-cli
cargo build --workspace --locked --bins --release
python3.14 scripts/check_split.py target/release
python3.14 scripts/check_tls.py target/release -v
```

两个构建均成功。第一次 Release 验证中，Python 严格验证拒绝缺少 `keyUsage` 的测试 CA，见 `.artifacts/046-release.log`。为 CA 增加 `keyCertSign,cRLSign`，为叶证书增加 `digitalSignature`，保留完整验证。最终回环与进程拆分 5 项、TLS 6 项全部通过，TLS 记录见 `.artifacts/046-tls-final.log`。

| 验收项 | 实测结果 |
|---|---|
| H4601 | 拒绝残留、缺项、不存在、超限、错误 CA 文件和不匹配密钥。退出 1，输出不含临时目录和私钥标记 |
| H4602 | 合法证书可探活、就绪和编译。拒绝匿名、外部 CA、TLS 1.2 和明文。挂起的握手不影响其他调用 |
| H4603 | CLI 拒绝错误服务 CA、SAN 不匹配、凭据缺项、路径和用户信息。配置证书后不会向回环明文地址建连。连接失败仅报告 `SERVICE_UNAVAILABLE` |
| H4604 | POST 查询与 DELETE 取消均要求客户端证书。缺失或错误 Bearer 返回 401，正确令牌访问其他来源返回 403 |
| H4607 | 收到 `100 Continue` 后发送 SIGTERM，确认停止监听，再发送请求体，收到 200 和预期 `total` 列，进程正常退出 |
| H4608 | 用两组临时 CA 和三次服务启动演练轮换。过渡时四种新旧身份组合均可编译。两端移除旧 CA 后新身份成功，旧客户端或仅信任旧服务 CA 的调用失败 |

## H4605–H4606 隔离网络

```sh
export PATH="$PWD/.artifacts/043-tools/bin:$PATH"
cargo zigbuild --locked --offline -p metric-server -p metric-cli --target x86_64-unknown-linux-gnu.2.35 --release -j 6
python3.14 scripts/check_database_network.py target/x86_64-unknown-linux-gnu/release -v
```

Linux x86_64 构建成功。4 项测试通过，用时 160.611 秒，见 `.artifacts/046-linux.log` 和 `.artifacts/046-networks.log`。使用本机 `postgres:16-alpine` 和 `apache/doris:all-in-one-4.1.3`。每项使用独立 Docker `--internal` 网络，无宿主端口映射。回环组在服务容器内运行 CLI，远程组从第三个容器访问 `https://metric-api:8080`。

两组都通过 PostgreSQL 创建和列出 `sales_metrics`，版本为 1，无效 Bearer 返回 `UNAUTHORIZED` 并退出 2。Doris `items` 查询均返回 `[["8.5000","2.006","2"]]`。两个数据库分场景验证，数据库连接仍为明文。

## 依赖

```sh
cargo check --offline -p metric-tls
cargo tree --locked -p metric-client -e normal --depth 2
cargo tree -p metric-server -e normal --locked -i aws-lc-rs
.artifacts/audit-tool/bin/cargo-audit audit --db "$HOME/.cargo/advisory-dbs/advisory-db-3157b0e258782691" --no-fetch --file Cargo.lock --deny warnings --json
```

初次检查报告 `ring::default_provider` 已弃用，见 `.artifacts/046-deps.log`。改由 rustls 0.23.48 显式使用 aws-lc-rs 1.20.0 和 aws-lc-sys 0.48.0。服务通过 tokio-rustls 0.26.6 接受连接，SDK 将同一套 TLS 策略交给 reqwest 0.13.5，未设置全局提供者。独立客户端依赖检查通过。

**严格审查未通过**。使用本地 RustSec 数据库 `e38d1f9528843c0beafa140dfd9f646e74728dec`，未联网刷新。锁文件未检出已知漏洞，`chrono`、`chrono-tz`、`humantime` 三项既有停维告警导致退出 1。无新增告警，无豁免，见 `.artifacts/046-audit.json`。

## 回环兼容性与真实数据库回归

用 045 的集成测试程序驱动 046 的两个 Release 程序，复核既有回环合同。程序名来自 `.artifacts/045-check.log`。新旧版本的 CLI 测试源码只在启动子进程时清理 TLS 环境变量这一处有差别。

```sh
export METRIC_TEST_BIN="$PWD/target/release/metric"
export METRIC_TEST_SERVER_BIN="$PWD/target/release/metric-server"
(cd crates/metric-cli && ../../target/debug/deps/catalog-5a3ea1a626458358 --include-ignored --test-threads=1)
(cd crates/metric-cli && ../../target/debug/deps/query-67e0e6354ff594b6 --include-ignored --test-threads=1)
```

目录 14 项、查询 16 项全部通过，含默认忽略的 17 项。覆盖受管库存、权限与 DDL、备份升级、业务模型、会话恢复、取消和断连回收。见 `.artifacts/046-compat.log`。

使用本轮门禁的测试程序补跑另外 4 项。程序名可从 `.artifacts/check.log` 的 `Running` 行获取。

```sh
(cd crates/metric-doris && ../../target/debug/deps/metric_doris-f97e6deefb8963cb --ignored --test-threads=1)
(cd crates/metric-compiler && ../../target/debug/deps/doris_execution_parity-1f41634c561f525a --ignored --test-threads=1)
```

取消连接归属、绑定执行、只读查询和 Doris 差分均通过。见 `.artifacts/046-doris.log` 和 `.artifacts/046-parity.log`。`docker ps` 未发现运行中的容器，`docker network ls` 仅列出默认网络。

## 门禁与限制

首次 `python3 scripts/check.py` 前七阶段通过。第八阶段 `test_shutdown` 在 SIGTERM 后探测新连接时收到 `ConnectionResetError`，见 `.artifacts/046-check.log`。修正测试探针，仅在此瞬态错误时继续探测，仍要求最终收到 `ConnectionRefusedError`、在途编译成功且进程退出 0。用 Python `unittest.TestSuite` 分别对 Debug 和 Release 连续执行 `TlsTests('test_shutdown')` 各 30 次，60 次全部通过。

重跑 `python3 scripts/check.py` 的 8 个阶段均退出 0。Python harness 14 项、54 个切片映射、格式、严格 Clippy、rustdoc、进程拆分 5 项及 TLS 6 项通过。默认 Rust 测试通过 266 项，失败 0 项，忽略 21 项。忽略项覆盖方式见回环兼容性与真实数据库回归。日志见 `.artifacts/check.log` 和 `.artifacts/046-check-final.log`。

`git diff --check`、`cargo fmt --all --check` 和 `python3.14 scripts/check_specs.py` 通过。用 Python 检查了七份入口文档的 480 个本地路径，使用 `bash -n` 检查 69 段 Shell，解析 3 段 JSON。未逐条执行手册里的命令。

本轮未运行 046 远端 CI，未交付 OCI 镜像或部署生产。受管发布和查询联合回归使用回环，未在 mTLS 模式下联合验证 PostgreSQL 与 Doris。未验证跨物理主机、生产 PKI 轮换、容量长稳与灾备。客户端 CA 信任范围须由部署方控制，业务身份仍由 Bearer 确定。043 的生产验收限制仍然适用。
