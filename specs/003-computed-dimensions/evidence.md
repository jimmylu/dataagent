# 003 本地验收记录

## 提交前复核（2026-12-13）

- 提交前复跑`python3 scripts/check.py`退出0：6个Python门禁测试、4个切片的规格检查、fmt、Clippy（-D warnings）、61个Rust测试（2+3+3+1+2+6+0+2+3+5+12+22，含003新增8个）与rustdoc全部通过；最终日志`.artifacts/check.log`，与下文记录的61个测试一致。
- 本批003改动已本地提交，未推送远端；003状态为`implemented`。
- 限制不变：未运行远端CI、Spark差分与后端原生执行；未新增依赖，未重跑独立依赖审计，001记录的3项传递依赖停维风险仍在。

本地环境为 Darwin x86_64、Rust 1.98.1、Python 3.14、DataFusion 55.2.0、Arrow 59.3.2、sqlparser 0.62.0，使用仓库锁文件。输入、PG 方言和语义 profile 见[完整请求](../../crates/metric-cli/tests/fixtures/computed_dimension.json)，数据行沿用 [002 验收](../002-sql-source/spec.md#验收)。内存测试通过 `SessionContext::new()` 执行编译器生成的计划。

## 基线与失败复现

- `cargo test --workspace --all-features --locked` 在依赖构建期间读到了新测试，旧实现的 H308 返回 HTTP 422，预期为 200。`target/debug/metric compile --request crates/metric-cli/tests/fixtures/computed_dimension.json` 退出 2，返回 `UNSUPPORTED_SYNTAX/definition`，定位到 `/metric_view/definition/dimensions/0/expr`。
- `target/debug/deps/sql_source-90452c79445a927a computed_dimension` 在旧实现上 7 项失败，均在 CASE 维度处报不支持的语法。逐个运行该次构建的 12 个测试二进制并传入 `--skip computed_dimension`，原有 53 项通过。排队的 `cargo test --workspace --all-features --locked -- --skip computed_dimension` 读到实施中的代码，因路径借用生命周期 E0597 失败，已改为每次绑定单独设置路径。
- `cargo test --workspace --all-features --locked --no-fail-fast computed_dimension` 首次执行新实现时 7 项通过，H306 的深度 65 错报 `SQL_PARSE_ERROR`。补充 token 保护和长串 NOT 回归后重跑，8 项通过。

## 验收结果

| 验收 | 本机观察 |
|---|---|
| H301 | 真实计划按 `amount_band` 聚合并排序，依次为 `["high",30,2]`、`["low",12,2]`、`["unpriced",NULL,1]`。schema 为非空 utf8、可空 int64、非空 int64。 |
| H302 | 表名与单表 SQL 均按首次命中分档。过滤 `band <> 2` 后按别名降序输出 `[[3,2],[1,2]]`，`band = 4` 无行。 |
| H303 | 首个命中结果为 NULL 时不继续匹配。布尔分组 false、true、NULL 的计数分别为 1、2、2。缺 ELSE 和显式 ELSE NULL 均保留 NULL 组。受保护的 net 与 int64 下界组成非空结果。左连接 area 补空的两行合为一组。 |
| H304、H305 | 类型不符、全 NULL、越界、隐藏字段、未使用分支和超范围语法按规格返回 code、stage、path。 |
| H306 | 16 KiB、深度 64、100 个并列分支均通过。多一个字节、深度 65、1024 层括号或 NOT 返回 `RESOURCE_LIMIT/request`。 |
| H307 | 编译与响应生成后两表 `scan_count` 均为 0。测试随后直接请求扫描，两表均拒绝。 |
| H308 | Router 与 CLI 的整请求文件、整请求 stdin、分文件查询和查询 stdin 四条路径均逐项比较 JSON、退出码和输出流。 |

## 真实入口

用 `python3.14` 的 `subprocess` 启动 `target/debug/metric serve --bind 127.0.0.1:0`，本次监听 `127.0.0.1:60893`。`http.client` 请求 `/healthz` 和 `/readyz` 均返回 200，就绪能力为 `compile`。对每个 `POST /v1/compile` 同时执行 `target/debug/metric compile --request -`，逐项比较 JSON。

- 原始夹具为 HTTP 200、CLI 0，stdout 返回 SQL 来源能力和包含 CASE 的计划。
- 将 `'low'` 替换为 `42` 或 `amount` 均为 HTTP 422、CLI 2，stderr 分别返回 `TYPE_ERROR` 和 `UNKNOWN_FIELD`，阶段 `definition`，路径 `/metric_view/definition/dimensions/0/expr`。
- SIGINT 后服务退出 0。

另用 `python3.14` 修改夹具后调用 `target/debug/metric compile --request -`。在来源投影、定义 filter、SUM 参数和消费 SELECT 中使用 CASE，均退出 2 并返回 `UNSUPPORTED_SYNTAX`。前三者定位到定义的 `source`、`filter`、`measures/0/expr`，后者定位到 `query_bind` 的 `/query`。新增 `region = area` 维度并在第二个维度的 ELSE 中引用 `region`，得到 `UNKNOWN_FIELD/definition`，定位到 `/metric_view/definition/dimensions/1/expr`。

## 本地门禁

`python3 scripts/check.py` 退出 0，`.artifacts/check.log` 的六项命令均退出 0。Python 工程测试 6 项通过，规格检查 4 个切片、0 个错误。`cargo fmt --all --check` 和 Clippy 全目标严格检查通过。`cargo test --workspace --all-features --locked` 通过 61 项，含 003 新增的 8 项。`RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` 通过。

## 未验证项

未运行远端 CI、Spark 差分、Doris / Druid / PrestoDB 原生执行、改写、本地补偿或数据损失验证。未新增依赖，未重跑独立依赖审计，[既有 3 项停维风险](../001-semantic-compile/dependencies.md)仍在。
