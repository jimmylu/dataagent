# 045 验收记录

2026-12-15，Darwin x86_64、Rust 1.98.1、Python 3.14 和本机 Docker Desktop。基线 `d86ac2b` 已推送到 `origin/main`，`gh run view 49563334830 --json status,conclusion,headSha` 确认 044 的 `quality` 成功。045 的结果均为本地工作区验证。

## 基线和失败测试

`python3.14 scripts/check_split.py target/debug` 基线通过 4 项。增加合同用例后，`python3.14 scripts/check_split.py target/debug SplitTests.test_database_configuration` 在旧服务按预期失败，报 `unexpected argument '--allow-private-databases'`。新地址测试在实现前运行 `cargo test --offline -p metric-db-host`，因 `Host`、`Resolver` 和 `unique` 尚不存在编译失败，见 `.artifacts/045-red.log`。

## H4501–H4505 策略、驱动、绑定与凭据

```sh
cargo test --locked --offline -p metric-db-host
cargo test --workspace --locked --all-features --lib --bins address
cargo test --workspace --locked --all-features --bin metric-server reader_identity
cargo build --workspace --bins --locked --release
python3.14 scripts/check_split.py target/release
```

地址专项通过 `address_policy`、`database_address`、`reader_address`，绑定专项 `reader_identity` 通过。覆盖私网边界、禁用时拒绝名称、非法数字与 URL、重复和多地址处理、两个驱动的地址和端口、默认绑定字节以及主机大小写。Doris 取消路径 `control::terminate` 克隆同一 `reader.options`。

Release 构建通过。进程黑盒 5 项通过，含 SDK 和 CLI 无数据库依赖、私网开关未扩大 HTTP 监听、密码来源冲突、文件缺失、空值、非法编码、换行、NUL、超长、脱敏和 PostgreSQL 停滞握手。停滞测试使用本机 TCP 监听器，非法配置不建立连接，合法配置连接后在测试的 8 秒期限内返回目录不可用。

## H4506 真实目录与查询

```sh
METRIC_TEST_BIN="$PWD/target/release/metric" \
METRIC_TEST_SERVER_BIN="$PWD/target/release/metric-server" \
cargo test --workspace --all-features --locked --test catalog --test query -- --include-ignored --test-threads=1
```

目录专项 14 项通过。临时 PostgreSQL 14.17 和 Docker Doris `doris-4.1.3-rc02-7126cf65d96` 上，`managed_inventory` 用 `localhost` 解析目录地址，分别加载 LF 和 CRLF 密码文件，启动后移除文件，再用独立 `closing` 预期核对库存发布与结果。保留绑定号改成 `localhost` 时触发 `BINDING_MISMATCH`，显式改回 `127.0.0.1` 后可重新访问原发布。

查询专项 16 项通过。`queries_local_doris` 使用 `localhost` 和私网开关完成查询，结果和输出列与固定预期一致。其余测试覆盖业务查询、策略拒绝、默认回环、会话恢复、取消和断连回收。两组均未忽略用例，日志见 `.artifacts/045-real.log`。未指定历史 `METRIC_TEST_041_BIN`。

## H4507–H4508 隔离私网

```sh
export PATH="$PWD/.artifacts/043-tools/bin:$PATH"
cargo zigbuild --locked --offline -p metric-server -p metric-cli --target x86_64-unknown-linux-gnu.2.35 --release -j 6
docker pull postgres:16-alpine
python3.14 scripts/check_database_network.py target/x86_64-unknown-linux-gnu/release -v
```

沿用 043 的本机交叉编译环境，Linux x86_64 Release 构建通过。使用本机 `apache/doris:all-in-one-4.1.3` 和 PostgreSQL 测试镜像 `postgres@sha256:38fc304aa5b136f221507ef048367b45c83eb46f171b72bb944de128966a79d6`。每项在独立的 Docker `--internal` 网络中运行，服务与数据库分容器，未映射宿主端口。服务从临时文件读取密码，客户端在服务所在网络命名空间通过 HTTP 回环调用。脚本只使用本地镜像，测试结束后删除容器、匿名卷和网络。

两个专项通过，共 79 秒。`catalog-db` 上受限角色创建 `sales_metrics`，列表返回版本 1。`doris-fe` 上只读身份执行 `items`，结果为 `8.5000`、`2.006`、`2`。见 `.artifacts/045-linux.log` 和 `.artifacts/045-networks.log`。`docker ps` 与 `docker network ls` 确认无运行容器和遗留测试网络。

## 门禁和限制

`python3 scripts/check.py` 七阶段均退出 0。Python harness 14 项通过，53 个规格映射通过，格式、严格 Clippy、rustdoc 和 5 项进程黑盒通过。默认 Rust 测试 266 项通过，0 项失败，21 项忽略。日志见 `.artifacts/check.log` 和 `.artifacts/045-check.log`。

目录和查询专项覆盖默认忽略的 17 项。使用本次门禁构建的测试程序串行补跑另外 4 项，均通过。覆盖取消连接归属、绑定查询、只读执行和 Doris 差分。测试程序名中的哈希随构建变化，以 `.artifacts/check.log` 的 `Running` 行为准。日志见 `.artifacts/045-doris.log` 和 `.artifacts/045-parity.log`。

```sh
(cd crates/metric-doris && ../../target/debug/deps/metric_doris-f97e6deefb8963cb --ignored --test-threads=1)
(cd crates/metric-compiler && ../../target/debug/deps/doris_execution_parity-1f41634c561f525a --ignored --test-threads=1)
```

`git diff --check` 和 `python3.14 scripts/check_specs.py` 通过，53 个切片无映射错误。用 Python 检查更新的七份入口文档中 471 处本地路径，`bash -n` 检查 67 段命令，解析 3 段 JSON。语法检查未实际执行全部运维命令。

锁文件只增加工作区包和依赖边。`.artifacts/audit-tool/bin/cargo-audit audit --db "$HOME/.cargo/advisory-dbs/advisory-db-3157b0e258782691" --no-fetch --file Cargo.lock --deny warnings --json` 使用本地公告库 `e38d1f9528843c0beafa140dfd9f646e74728dec`，退出 1。该快照报告已知漏洞 0 项，`chrono`、`chrono-tz`、`humantime` 停维警告 3 项，未加豁免。详见 `.artifacts/045-audit.json`。

两个跨容器专项分别验证目录与独立查询。受管发布的联合验证使用本机回环。未验证远程 API、数据库 TLS、跨主机网络、动态 DNS 故障切换或多节点 Doris。未构建交付镜像，未部署生产，未运行 045 远端 CI。043 的容量、长稳和灾备限制仍然适用。
