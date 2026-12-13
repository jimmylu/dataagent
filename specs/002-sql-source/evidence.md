# 002 验证证据

## 提交前复核（2026-12-13，T1/T2）

- 提交前复跑`python3 scripts/check.py`退出0：6个Python门禁测试、3个切片的规格检查、fmt、Clippy（-D warnings）、43个Rust测试（API 8、CLI 7、编译器28，含新增6个SQL来源测试）与rustdoc全部通过；最终日志`.artifacts/check.log`，与下文T2记录的43个测试一致。
- 本批002 T1/T2改动已本地提交，未推送远端。
- 限制不变：002仍为draft，H202—H210保持pending；双表绑定、SQL来源的CLI文件模式、远端CI与依赖审计均未运行。

## T2 单表贯通（2026-12-13，UTC）

基线 `12c65c5`，沿用 T1 的 7 行 sales 和请求内 catalog。使用 Rust 1.98.1、DataFusion 55.2.0、PG 方言和锁定依赖。原始 SQL、输入类型和断言见 [sql_source.rs](../../crates/metric-compiler/tests/sql_source.rs) 与 [semantic_compile.rs](../../crates/metric-compiler/tests/semantic_compile.rs)。

- `cargo test --locked --offline -p metric-compiler --test sql_source` 在实现前有 2 项通过、4 项失败，见 `.artifacts/002-t2-baseline.log`。迁移 H111 后运行 `cargo test --locked --offline -p metric-compiler --test sql_source --test semantic_compile --no-fail-fast` 退出 101。两个测试文件分别有 4 项和 1 项失败，均因原编译器在 `/metric_view/definition/source` 返回 `UNSUPPORTED_SYNTAX/definition`。见 `.artifacts/002-t2-red.log`。
- 实现后复跑同一双文件命令退出 0，6 个来源测试和 12 个原编译测试全部通过。见 `.artifacts/002-t2-first.log`。以下行值来自测试注入物理内存表后执行编译器生成的 DataFusion 计划。
- **H201**。`SELECT amount AS net FROM sales WHERE posted = TRUE` 的单行、块标量、末尾分号及限定别名写法均通过。定义 filter 为 `net IS NULL OR net >= 0`，结果均为 `(42,5,4)`。按顺序输出 `total`、`orders`、`priced`，均为 int64，仅 total 可空。只注入 net 投影列时得到 `INVALID_REQUEST/request`，路径为 `/catalog/tables/1/columns`，对应 sales 的物理 schema。
- **H209 单表部分**。表名来源合并两个过滤条件后同样得到 `(42,5,4)`。移除 posted 条件后，表名与 SQL 来源均得到 `(142,6,5)`。两种来源的输出 schema 一致，能力标识分别为 `semantic_compile_v1` 和 `semantic_compile_sql_source_v1`。
- **001 H111**。普通及块标量 `SELECT region, amount FROM sales` 与表名来源的分组结果一致，均为 `(NULL,5)`、`('east',30)`、`('west',7)`。多段表名和限定别名通过，括号来源仍被拒绝。另验证了别名遮蔽、同层 WHERE 引用投影别名、未使用的未知列、定义读取隐藏列、类型不匹配和超范围子句的错误定位。
- **本机冒烟**。用 `python3.14` 从 [spec.md](spec.md) 的 JSON 构造 H201 请求，分别执行 `target/debug/metric compile --request -` 和 `target/debug/metric serve --bind 127.0.0.1:0` 下的 `POST /v1/compile`。表名及 4 种 SQL 写法均为 HTTP 200、CLI 退出 0 且 stderr 为空，能力标识、profile、输出 schema 和空诊断符合预期，逻辑计划文本非空。
- 重复投影、定义 filter 读取未投影的 amount、JOIN 和括号查询均为 HTTP 422、CLI 退出 2 且 stdout 为空。两个入口的错误阶段均为 `definition`。重复投影为 `INVALID_DEFINITION`，JOIN 与括号查询为 `UNSUPPORTED_SYNTAX`，均指向 `/metric_view/definition/source`。隐藏列为 `UNKNOWN_FIELD`，指向 `/metric_view/definition/filter`。本机服务收到 SIGINT 后退出 0。
- `python3 scripts/check.py` 退出 0。6 个 Python 测试、3 个切片的规格检查、fmt、Clippy（`-D warnings`）、43 个 Rust 测试和 rustdoc 均通过。见 `.artifacts/002-t2-check.log`。
- 未运行双表成功路径、双表零扫描、SQL 来源的 CLI 文件模式、远端 CI、Spark 差分及后端原生执行、目标 SQL 改写、本地补偿、数据损失验证。H209 保留 `pending`，本轮只完成其单表对照。

## T1 单表合同与红灯（2026-12-12，UTC）

基线为 `12c65c5`。新增 `crates/metric-compiler/tests/sql_source.rs`，未修改生产代码。H201 已映射到实际测试，当前未通过。H209 已有单表对照，双表零扫描留在 T4 验收。

- `cargo test --locked --offline -p metric-compiler --test semantic_compile` 退出 0，原有 12 个测试通过，含 001 的 SQL 来源拒绝断言。日志见 `.artifacts/002-t1-baseline.log`。
- `cargo test --locked --offline -p metric-compiler --test sql_source` 退出 101，1 个通过、3 个失败。测试目标编译成功。原始输出见 `.artifacts/002-t1-red.log`。三处失败都来自定义绑定返回的 `UNSUPPORTED_SYNTAX/definition`，路径为 `/metric_view/definition/source`。
- **表名对照**。以规格中的 7 行 sales 构造物理内存表。将两个条件合并为定义 filter `posted = TRUE AND (amount IS NULL OR amount >= 0)`，生产入口和内存入口均返回 `semantic_compile_v1`，输出为可空的 total 和非空的 orders、priced，均为 int64。执行实际编译计划得到 `(42,5,4)`。
- **H201**。用 `SELECT amount AS net FROM sales WHERE posted = TRUE` 投影，定义 filter 只保留 `net IS NULL OR net >= 0`。测试预期 `semantic_compile_sql_source_v1` 和同样的 `(42,5,4)`。当前在首个单行来源处失败，尚未生成 SQL 来源计划。未用手写 SQL 代替编译器执行。
- **物理输入**。catalog 中 customers 在前，sales 位于索引 1。向 `compile_with_source` 仅注入可空的 `net:int64`，应报 `INVALID_REQUEST/request`，路径为 `/catalog/tables/1/columns`。当前在校验 provider 前即拒绝 SQL 来源。
- **H209 单表部分**。去掉 posted 条件后表名来源实际得到 `(142,6,5)`。等价的 `SELECT amount AS net FROM sales` 在来源绑定时失败，尚未完成结果对照。
- 用 `python3.14` 从规格 JSON 组装单表请求，分别传给 `target/debug/metric compile --request -`。表名请求退出 0，schema 和能力标识符合预期。单行、YAML 块标量及带末尾分号的来源分别退出 2，stdout 均为空，stderr 均为上述来源错误。三个变体都到达了 SQL 来源拒绝分支。
- `python3 scripts/check.py` 退出 101。6 个 Python 测试、3 个切片的规格检查、fmt 和 Clippy（`-D warnings`）均通过。工作区全特性测试共 38 个通过（既有 37 个及新增表名对照），仅上述 3 个 SQL 来源测试失败。日志见 `.artifacts/002-t1-check.log`。门禁止于测试阶段，单独运行 `RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps --locked` 退出 0。
- 未运行 SQL 来源成功路径的 HTTP 验收、双表测试、远端 CI、Spark 差分或后端验证。T2 需实现单表来源并迁移 001 对应断言，随后重跑完整门禁。

## 草案基线（2026-12-12，UTC）

基线提交 `12c65c5`。本轮只新增规格文件。H201—H210 均为 `pending`，未建立 Rust 验收测试，未实现 SQL 来源。

- 新增草案前运行 `python3.14 scripts/check_specs.py`，2 个切片，0 个错误。
- 用 `python3.14` 提取 [spec.md](spec.md) 的 JSON，解析并传给 `target/debug/metric compile --request -`。现有 001 程序退出 2，stdout 为空，stderr 为 `UNSUPPORTED_SYNTAX/definition`，路径 `/metric_view/definition/source`。这记录了当前限制。T1 仍需建立自动化失败测试。
- 用 `python3.14` 标准库 `sqlite3` 和 SQLite 3.54.0 的内存库按示例建表，提取来源 SQL，手写外层 `SELECT area, SUM(net), COUNT(*), COUNT(net) FROM (...) WHERE (net IS NULL OR net >= 0) GROUP BY area ORDER BY area ASC NULLS LAST`。全局查询去掉 area、分组及排序。对照 H201—H204 的手算值共 11 次断言通过，含单表、左连接、两种内连接写法、交换键、两层不同位置的 NULL 条件、重复键和空右表。该检查只复核样例行值，未验证 PG 绑定、DataFusion 计划、类型或可空性。
- `python3 scripts/check.py` 退出 0。6 个 Python 测试、3 个切片的规格检查、fmt、Clippy（`-D warnings`）、既有 37 个 Rust 测试和 rustdoc 均通过。复跑 `python3.14 scripts/check_specs.py` 得到 3 个切片、0 个错误。另用 `python3.14` 对照规格验收表和 TOML，确认 10 个编号连续、测试名唯一、全部待建，本地文档链接有效。
- 002 的自动编译、生产零扫描、真实 HTTP 与 CLI 成功对照、Spark 差分及所有远端路径均未运行。未运行远端 CI，未重新审计依赖。
