# 038 验证记录

基线 `4ef3743`，Darwin x86_64，Rust 1.98.1，PostgreSQL 14.17。只在本机临时数据库验收。

## 前置与失败用例

- `cargo test -p metric-compiler --locked --test model` 通过 2 项。037b 的 `validated_model_reuse` 验证两份编译结果的 `SchemaOnlySource` 扫描次数均为零。
- `target/debug/metric model list` 旧二进制拒绝未知命令。`cargo test --workspace --locked --all-features --test catalog catalog_mode` 首次退出 101，帮助缺少 `--enable-catalog`。
- 初次 PostgreSQL 基本用例通过后，增加同一来源版本在重启后更改可空性的反例。`cargo test --workspace --all-features --locked --test catalog -- --ignored --nocapture` 退出 101，预期冲突退出 2，实际为 0。增加事务内来源合同登记与比对，补充父版本权限校验。

## 专项

`cargo test --workspace --all-features --locked --lib --test catalog -- --include-ignored catalog_mode postgres_revisions validates_snapshot restricts_access` 通过 4 项。真实数据库测试需要当前用户能运行 `initdb`、`pg_ctl` 和 `psql`，每次用独立临时目录和回环端口，测试结束停止并清理。无需部署者提供现有数据库。

- H3801 验证无查询、单表 SELECT 和双表 UNION ALL，拒绝多余映射、未知来源版本、非法度量、重复登记名、超预算 SQL 和位置数组。
- H3802 核对无效令牌、重复身份、无来源权限、只读拒绝及跨工作区隐藏。真实进程检查未授权、冲突和存储失败只输出预期错误码。
- H3803 以 037 库存模型创建版本 1，收到 HTTP 201 状态后丢弃正文，用相同键重试。重复创建和同键异文冲突。两个 CLI 并发追加只有一个成功，版本 2 区域查询金额列为 `decimal(22,2)`。重启验证两版内容、列表与游标。来源结构漂移时历史读取不变，新模型写入回滚，列表仍只有原模型。撤销来源授权后读、重试与覆盖均拒绝。撤销 INSERT 后写入失败且 head 仍为 2。篡改正文触发完整性拒绝，移除格式记录后服务拒绝启动。
- H3804 原服务目录路由 404，目录拒绝非回环监听及与旧查询模式共启。

## 依赖

`cargo info tokio-postgres@0.7.19 --offline`、`cargo info reqwest --offline` 和本机 Cargo 索引核对版本与发布记录。`tokio-postgres` 0.7.19 用于 PostgreSQL 异步参数化访问。`reqwest` 0.13.5 禁用默认特性，客户端只连接回环 SocketAddr，禁代理和重定向。`cargo tree --locked -p metric-catalog --depth 1` 核对直接依赖，锁文件已更新。

首次离线元数据及审计缺少其他平台的缓存包。`cargo fetch --locked` 补齐后 `cargo deny --frozen check advisories` 退出 1，仍报告 001 已知的 `chrono`、`chrono-tz`、`humantime` 三项停维，见 `.artifacts/038-deny.log`。未添加豁免，未进行在线公告库刷新。

## 共同门禁与限制

`python3 scripts/check.py` 六阶段退出 0，日志 `.artifacts/check.log`。Python 测试 9 项通过，46 个切片规格零错误，fmt、严格 Clippy、rustdoc 通过。Rust 测试 250 项通过，0 项失败，15 项默认跳过，其中 `postgres_revisions` 已单独显式通过。`git diff --check` 和新增文件行尾检查通过。未运行 Doris 容器、远端 CI、性能压测或跨 PostgreSQL 版本验证。未执行远端写操作。
