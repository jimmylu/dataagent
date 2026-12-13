# 002 验证证据

## 提交前复核（2026-12-13，T7）

- 提交前复跑`python3 scripts/check.py`退出0：6个Python门禁测试、3个切片的规格检查、fmt、Clippy（-D warnings）、53个Rust测试与rustdoc全部通过；最终日志`.artifacts/check.log`，与下文T7记录的53个测试一致。本批未改动任何crates目录。
- 本批002 T7改动已本地提交，未推送远端；002状态为`implemented`。
- 限制不变：未运行远端CI、独立依赖审计、Spark差分与后端原生执行；001记录的3项传递依赖停维风险仍独立跟踪。

## T7 切片收尾（2026-12-13，UTC）

基线 `90337d9`，本机 Rust 1.98.1、Python 3.14.8。T7 只更新规格、产品边界、使用示例和验证记录。`git diff --name-only 12c65c5 HEAD -- Cargo.lock Cargo.toml 'crates/*/Cargo.toml'` 无输出，002 沿用 001 收尾时的锁文件和依赖配置。

- **完整门禁**。在 `ready` 和 `implemented` 状态分别运行 `python3 scripts/check.py`，两次均退出 0。6 个 Python 测试、3 个切片的规格检查、fmt、Clippy（`-D warnings`）、53 个 Rust 测试和 rustdoc 全部通过，见 `.artifacts/002-t7-check.log` 和 `.artifacts/002-t7-final.log`。其中 15 个 SQL 来源测试复核了实际计划的内存执行、重复键与 NULL 行、过滤顺序、来源预算和生产零扫描。H209 在生成响应后检查两张表的扫描计数均为 0。
- **验收映射**。用 `python3.14` 的 `tomllib` 读取 001 和 002 的 `spec.toml`，核对连续编号、测试函数声明及门禁日志。H101—H111 和 H201—H210 共 21 个验收项均无 `pending`，每项在指定文件中有对应测试，日志中各有一条通过记录。
- **真实入口**。用 `python3.14` 从 001 和 002 规格提取 JSON，核对 002 与 [sql_source.json](../../crates/metric-cli/tests/fixtures/sql_source.json) 一致。用 `subprocess` 启动 `target/debug/metric serve --bind 127.0.0.1:0`，在 `127.0.0.1:56550` 用 `http.client` 访问 `/healthz` 和 `/readyz`，均返回 200，就绪能力仅为 `compile`。8 组 `POST /v1/compile` 各与 `target/debug/metric compile` 的 `--request -`、`--request request.json`、分文件 `--query query.sql` 和分文件 `--query -` 对照。32 次 JSON 均相等。README 的 `curl` 示例改用实测端口后结果相同。服务收到 SIGINT 后退出 0。见 `.artifacts/002-t7-smoke.log`。
- **成功合同**。4 组均返回 HTTP 200，CLI 退出 0 且 stderr 为空。双表示例返回左连接计划，可空列为 `region:utf8`、`total:int64`，非空列为 `orders:int64`、`priced:int64`。001 表名示例、等价单行 SELECT 和块标量 SELECT 均输出可空的 `region:utf8` 和 `revenue:int64`。表名来源能力为 `semantic_compile_v1`，三组 SQL 来源能力均为 `semantic_compile_sql_source_v1`，语义 profile 相同，诊断均为空。
- **拒绝合同**。4 组均返回 HTTP 422，CLI 退出 2 且 stdout 为空。缺少右表、重复投影、外层括号包裹的来源查询分别报 `UNKNOWN_RELATION`、`INVALID_DEFINITION`、`UNSUPPORTED_SYNTAX`，均定位到 `definition` 和 `/metric_view/definition/source`。消费查询 JOIN 仍报 `UNSUPPORTED_SYNTAX`，定位到 `query_bind` 和 `/query`。这些结果与 [001 替代说明](../001-semantic-compile/spec.md#目标与边界) 一致。
- **使用示例**。从 `crates/metric-cli/tests/fixtures` 分别读取 `request.json` 和 `sql_source.json`，以 `target/debug/metric compile --request <文件>` 编译，能力标识均符合 README。用同目录的 `metrics.yaml`、`catalog.json` 和 `query.sql` 执行 `compile --name sales_metrics --metric-view metrics.yaml --catalog catalog.json --query - < query.sql`，响应与 `request.json` 一致。
- **结论与限制**。002 从 `ready` 转为 `implemented`。生产入口只验证编译，行值由内存表测试验证。本轮未运行远端 CI、独立依赖审计、Spark 差分、后端原生执行、目标 SQL 改写、本地补偿或数据损失验证。001 记录的 [3 项传递依赖停维风险](../001-semantic-compile/dependencies.md) 仍独立跟踪。

## 提交前复核（2026-12-13，T6）

- 提交前复跑`python3 scripts/check.py`退出0：6个Python门禁测试、3个切片的规格检查、fmt、Clippy（-D warnings）、53个Rust测试（含metric-cli 5个、sql_source 15个）与rustdoc全部通过；最终日志`.artifacts/check.log`，与下文T6记录的53个测试一致。本批未改动任何src目录。
- 本批002 T6改动已本地提交，未推送远端；切片状态为`ready`，T7收尾仍未执行。
- 限制不变：未运行远端CI、独立依赖审计、Spark差分与后端原生执行。

## T6 跨入口验收（2026-12-13，UTC）

基线 `48ab2df`。本机 Rust 1.98.1、DataFusion 55.2.0、Arrow 59.3.2、sqlparser 0.62.0。用 `python3.14` 解析[规格示例](spec.md)和[共享请求](../../crates/metric-cli/tests/fixtures/sql_source.json)，两份 JSON 相等。沿用 PG 方言和 001 语义 profile。本轮补充验收，未修改生产代码、公开合同或依赖。

- **基线与零扫描**。`cargo test --workspace --all-features --locked` 退出 0，原有 52 项测试通过，见 `.artifacts/002-t6-baseline.log`。其中 H209 的 `production_sources_never_scan_and_asset_contract_is_preserved` 检查生产计划中的两个独立 `SchemaOnlySource`。编译后和生成响应后 sales、customers 的扫描计数均为 `(0,0)`，逐个显式扫描均失败，计数依次为 `(1,0)`、`(1,1)`。HTTP 和 CLI 使用同一编译路径，响应不暴露扫描计数。
- **H210 自动化**。[api_and_cli_share_sql_source_contract](../../crates/metric-cli/tests/compile.rs) 对同一请求调用 Router 和四种 CLI 输入，包括 `--request -`、`--request request.json`、分文件 `--query query.sql` 和分文件 `--query -`。各模式逐项比较解析后的 JSON，独立断言输出列顺序、类型、可空性、能力、profile、诊断、计划格式及两表左连接。删去 customers 或重复投影 `s.amount AS net` 后复测所有入口。
- **变异验证**。`cargo test --workspace --all-features --locked api_and_cli_share_sql_source_contract` 首次退出 0。仅将测试生成的分文件 YAML 从 LEFT JOIN 改为 INNER JOIN，复跑退出 101，检测到连接类型改变和 region 从可空变为非空。恢复后同一命令退出 0。见 `.artifacts/002-t6-first.log`、`.artifacts/002-t6-mutation.log` 和 `.artifacts/002-t6-restored.log`。
- **本机 HTTP 与 CLI**。用 `python3.14` 的 `subprocess` 启动 `target/debug/metric serve --bind 127.0.0.1:0`，通过 `http.client` 访问实际地址 `127.0.0.1:50784`。`GET /healthz` 和 `GET /readyz` 均为 200，就绪能力仅有 `compile`。三次 `POST /v1/compile` 各与 `target/debug/metric compile` 的四种输入对照，12 次 JSON 均相等。服务收到 SIGINT 后退出 0。见 `.artifacts/002-t6-smoke.log`。
- **实测结果**。成功返回 HTTP 200，CLI 退出 0，stderr 为空。能力为 `semantic_compile_sql_source_v1`，诊断为空，计划包含 sales 和 customers 的左连接。按序输出可空的 `region:utf8`、`total:int64` 和非空的 `orders:int64`、`priced:int64`。缺少 customers 返回 `UNKNOWN_RELATION`，重复投影返回 `INVALID_DEFINITION`，均为 HTTP 422，阶段为 `definition`，路径为 `/metric_view/definition/source`。CLI 均退出 2，错误 JSON 写入 stderr，stdout 为空。

- **完整门禁**。`python3 scripts/check.py` 退出 0，6 个 Python 测试、3 个切片的规格检查、fmt、Clippy（`-D warnings`）、53 个 Rust 测试及 rustdoc 全部通过，见 `.artifacts/002-t6-check.log`。用 `python3.14` 的 `tomllib` 逐项对照 [spec.toml](spec.toml) 和 `.artifacts/check.log`，H201—H210 均有通过记录，无 `pending`。切片转为 `ready`，最终收尾留给 T7。
- 本轮真实入口只验证编译。内存执行由门禁中的编译器测试覆盖。未运行远端 CI、独立依赖审计、Spark 差分、后端原生执行、目标 SQL 改写、本地补偿或数据损失验证。

## 提交前复核（2026-12-13，T5）

- 提交前复跑`python3 scripts/check.py`退出0：6个Python门禁测试、3个切片的规格检查、fmt、Clippy（-D warnings）、52个Rust测试（含sql_source 15个）与rustdoc全部通过；最终日志`.artifacts/check.log`，与下文T5记录的52个测试一致。
- 本批002 T5改动已本地提交，未推送远端。
- 限制不变：002仍为draft，仅H210（跨入口）待验收；未运行远端CI、Spark差分与后端原生执行。

## T5 语法与预算（2026-12-13，UTC）

基线 `f6d3912`。本机 Rust 1.98.1、DataFusion 55.2.0、Arrow 59.3.2、sqlparser 0.62.0，沿用锁定依赖和 PG 方言。验收用例见 [sql_source.rs](../../crates/metric-compiler/tests/sql_source.rs)。

- **失败先行**。`cargo test --locked --offline -p metric-compiler --test sql_source -- --skip rejects_invalid_and_unsupported_source_syntax --skip enforces_source_and_projection_budgets` 退出 101，11 项通过，2 项过滤，2 项新增回归失败。`cargo test --locked --offline -p metric-compiler --test sql_source` 退出 101，12 项通过，3 项失败。原实现接受了 `END garbage` 与 `LIMIT ALL`，对缺表且 WHERE 使用 `IN` 的来源先报 `UNKNOWN_RELATION`。见 `.artifacts/002-t5-baseline.log`、`.artifacts/002-t5-red.log`。
- **H207**。完整输入解析失败报 `SQL_PARSE_ERROR`，消费查询的未消费尾部定位到 `query_parse` 和 `/query`。来源白名单拒绝报 `UNSUPPORTED_SYNTAX`，覆盖不支持的投影、JOIN、ON、子查询、CTE、集合操作、排序分页、DDL、DML 和多语句等。额外分号、带注释的 `LIMIT ALL` 和单引号复合列引用均被拒绝。注释、字符串和双引号标识符中的文本不触发误判。来源 WHERE 形状和同侧 ON 在查表前检查，未使用的未知投影仍报 `UNKNOWN_FIELD`。来源错误均核对 `definition` 和 `/metric_view/definition/source`。
- **深度回归**。首轮修复后两个编译器测试文件共 27 项通过，见 `.artifacts/002-t5-first.log`。用 `python3.14` 驱动旧版 `target/debug/metric compile --request -` 另测深层谓词，发现 63 个 `NOT` 加比较被误报为解析失败，63 组 `NOT (` 嵌套在 2 秒内未返回。补充测试后 `cargo test --locked --offline -p metric-compiler --test sql_source enforces_source_and_projection_budgets` 退出 101，复现 `SQL_PARSE_ERROR`，见 `.artifacts/002-t5-depth-red.log`。在解析前按词法单元检查嵌套，保留解析器递归限制并给边界多留一层，由 AST 校验实际深度。
- **H208**。16 KiB 来源含 UTF-8 汉字，增加 1 字节即拒绝。括号、左结合 AND、NOT 和混合嵌套均验证压线与超限，深度按叶节点为 1 计算。4096 层括号、900 个 AND 和 4000 个 NOT 均返回 `RESOURCE_LIMIT/request`。128 项投影成功，129 项在查表前拒绝。单表 128 列、双表各 128 列且只投影两列均成功。任一表增至 129 列时错误定位到实际 `/catalog/tables/{索引}/columns`，其余预算错误定位到来源。
- `cargo test --locked --offline -p metric-compiler --test sql_source --test semantic_compile --no-fail-fast` 复跑退出 0，15 项 SQL 来源测试与 12 项语义编译测试全部通过，见 `.artifacts/002-t5-compiler.log`。
- **带符号字面量**。首轮 `python3 scripts/check.py` 退出 0，21 个 CLI 样例通过，见 `.artifacts/002-t5-check.log`、`.artifacts/002-t5-cli.log`。追加 `NOT` 链与 `amount = -1` 的对照后，63 个 `NOT` 时 CLI 误报 `SQL_PARSE_ERROR`。`cargo test --locked --offline --workspace --all-features --test sql_source enforces_source_and_projection_budgets` 退出 101，修复前缀深度在列引用和比较符处丢失的问题后，同一命令退出 0。61 个 `NOT` 加负数比较通过，62、63 个均按资源超限拒绝。见 `.artifacts/002-t5-signed-red.log`、`.artifacts/002-t5-signed.log`。
- **最终门禁**。复跑 `python3 scripts/check.py` 退出 0，6 个 Python 测试、3 个切片的规格检查、fmt、Clippy（`-D warnings`）、52 个 Rust 测试和 rustdoc 全部通过，见 `.artifacts/002-t5-check-final.log`。
- **CLI 复测**。用 `python3.14` 从 [spec.md](spec.md) 提取请求，替换来源、定义和消费查询，逐条运行 `target/debug/metric compile --request -`。33 个样例全部通过，包括正负号、`IS NOT NULL`、1100 个 AND、1000 组 `NOT (` 嵌套和尺寸、投影边界。成功退出 0，stderr 为空，能力标识与 SQL 来源合同一致。失败退出 2，stdout 为空，stderr 中 `code/stage/path` 均符合预期。见 `.artifacts/002-t5-cli-final.log`。
- 002 保持 `draft`，仅 H210 待验收。本轮未运行 H210 的双表 Router、真实 HTTP 和 CLI 文件输入对照，未运行远端 CI、Spark 差分、后端原生执行、目标 SQL 改写、本地补偿和数据损失验证。

## 提交前复核（2026-12-13，T4）

- 提交前复跑`python3 scripts/check.py`退出0：6个Python门禁测试、3个切片的规格检查、fmt、Clippy（-D warnings）、49个Rust测试（含sql_source 12个）与rustdoc全部通过；最终日志`.artifacts/check.log`，与下文T4记录的49个测试一致。本批未改动`crates/metric-compiler/src`。
- 本批002 T4改动已本地提交，未推送远端。
- 限制不变：002仍为draft，H207、H208、H210保持pending；未运行远端CI、Spark差分与后端原生执行。

## T4 连接语义与生产零扫描（2026-12-13，UTC）

基线 `f210840`。本机 Rust 1.98.1、DataFusion 55.2.0、Arrow 59.3.2、sqlparser 0.62.0，沿用锁定依赖、PG 方言和 001 语义 profile。新增验收见 [sql_source.rs](../../crates/metric-compiler/tests/sql_source.rs)。使用[规格示例](spec.md)的 SQL 和数据，catalog 中 customers 位于索引 0、sales 位于索引 1。测试将两张物理内存表分别注入 `compile_with_sources`，用 DataFusion 执行返回的逻辑计划，按输出顺序比较实际行值和 NULL，并对照生产 `compile` 的结果 schema。

- **H202**。`LEFT JOIN` 和 `LEFT OUTER JOIN` 按序得到 `('east',10,1,1)`、`('west',20,2,1)`、`(NULL,12,2,2)`。`INNER JOIN` 和 `JOIN` 只返回前两组。四种写法分别交换 ON 两端，结果均不变。NULL 键不匹配，无 ghost 组。region 为 utf8，仅左连接可空。三个度量均为 int64，仅 total 可空。
- **H203**。追加第二个 `(1,'east')` 后 east 为 `(20,2,2)`，其他组不变。清空右表后左连接只得 `(NULL,42,5,4)`，内连接分组无行、全局为 `(NULL,0,0)`。再清空左表后左连接分组无行，内连接全局仍为 `(NULL,0,0)`。
- **H204**。保留来源 `s.posted = TRUE` 和定义 `net IS NULL OR net >= 0`。分别添加消费 `WHERE region IS NULL` 或来源 `AND c.region IS NULL`，均只得 `(NULL,12,2,2)`。消费 `WHERE region IS NOT NULL` 只返回 east、west，region 声明仍可空。定义 filter 访问 amount 报 `UNKNOWN_FIELD/definition`，路径 `/metric_view/definition/filter`。消费访问 net 或直接 FROM sales 分别报 `UNKNOWN_FIELD`、`UNKNOWN_RELATION`，阶段均为 `query_bind`，路径 `/query`。
- **H209**。遍历生产计划确认一个单键左连接和两个不同的 `SchemaOnlySource`。按 sales、customers 顺序，编译后和生成响应后计数均为 `(0,0)`。逐一显式扫描均被拒绝，计数依次为 `(1,0)`、`(1,1)`。等价表名和单表 SELECT 来源的 schema 一致，均得到 `(42,5,4)`，能力分别为 `semantic_compile_v1` 和 `semantic_compile_sql_source_v1`。
- `cargo test --locked --offline -p metric-compiler --test sql_source -- --skip joins_preserve --skip source_definition_and_consumer --skip production_sources_never` 退出 0，原有 8 项通过。新增四项后运行 `cargo test --locked --offline -p metric-compiler --test sql_source` 退出 0，12 项全部通过。见 `.artifacts/002-t4-baseline.log`、`.artifacts/002-t4-first.log`。
- **变异验证**。T3 实现首次运行即满足新增断言。临时将左键 customer_id 改为 amount，并把扫描计数初值改为 1。运行 `cargo test --locked --offline -p metric-compiler --test sql_source -- joins_preserve source_definition_and_consumer production_sources_never` 退出 101。三个行值测试均检测到错误分组，H209 检测到初始计数 `(1,1)`。恢复后复跑同一命令退出 0，4 项全部通过。`git diff --exit-code -- crates/metric-compiler/src` 退出 0。见 `.artifacts/002-t4-mutation.log`、`.artifacts/002-t4-restored.log`。

- `python3 scripts/check.py` 退出 0。6 个 Python 测试、3 个切片的规格检查、fmt、Clippy（`-D warnings`）、49 个 Rust 测试和 rustdoc 全部通过。见 `.artifacts/002-t4-check.log`。
- 本轮未运行 H207、H208 的完整语法与预算矩阵、H210 的双表 HTTP 和 CLI 跨入口对照、远端 CI、Spark 差分及后端原生执行、目标 SQL 改写、本地补偿、数据损失验证。切片保持 `draft`。

## 提交前复核（2026-12-13，T3）

- 提交前复跑`python3 scripts/check.py`退出0：6个Python门禁测试、3个切片的规格检查、fmt、Clippy（-D warnings）、45个Rust测试（含sql_source 8个）与rustdoc全部通过；最终日志`.artifacts/check.log`，与下文T3记录的45个测试一致。
- 本批002 T3改动已本地提交，未推送远端。
- 限制不变：002仍为draft，H202—H204、H207—H210保持pending；双表完整连接语义与生产双表零扫描留待T4。

## T3 双表绑定（2026-12-13，UTC）

基线 `fe7f2c8`，本机 Rust 1.98.1、DataFusion 55.2.0、sqlparser 0.62.0，继续使用锁定依赖、PG 方言和 001 语义 profile。验收用例见 [sql_source.rs](../../crates/metric-compiler/tests/sql_source.rs)。

- **失败先行**。用 `python3.14` 从 [spec.md](spec.md) 提取 JSON，通过 `target/debug/metric compile --request -` 提交双表示例。原 CLI 退出 2，报告 `UNSUPPORTED_SYNTAX/definition`，路径为 `/metric_view/definition/source`。`cargo test --offline --locked -p metric-compiler --test sql_source` 退出 101，原有 6 项通过，新增 H205、H206 均因拒绝 JOIN 失败。增加多 provider 调用后复跑同一命令，退出 101，报 `E0432`，缺少 `compile_with_sources`。两次日志分别为 `.artifacts/002-t3-baseline.log`、`.artifacts/002-t3-api-red.log`。
- **H205**。多段全名、别名遮蔽、大小写折叠、双引号精确匹配、无歧义的非限定列和交换 ON 两端均按合同绑定。投影和 WHERE 中的歧义、重复限定名或输出列、错误限定名、未使用的未知列和同层别名引用均验证了 `code/stage/path`。同侧键、未限定键、非等值或额外 ON 条件、自连接、RIGHT JOIN 均被拒绝。
- **H206**。缺右表、重复右表、右表重复列和未投影列类型不支持均定位到规定路径。类型不同的连接键返回 `TYPE_ERROR/definition`。未引用的空列坏表不影响编译。按 SQL 中出现顺序检查实际 catalog 索引，分别缺失左右表 provider 时定位到该表，错配时定位到其 `/columns`。仅向 `compile_with_source` 提供 sales 时报告缺少 customers。
- **执行对照**。分别注入规格的 7 行 sales 和 3 行 customers，执行实际编译计划。`SELECT s.amount AS net FROM sales s JOIN customers c ON s.customer_id = c.customer_id WHERE s.posted = TRUE` 配合 `net IS NULL OR net >= 0`，按 `SUM(net)`、`COUNT(*)`、`COUNT(net)` 得到 `(30,3,2)`。catalog 交换位置后结果一致，输出 schema 与生产编译一致。将右键改名为 id，使用 `ON c.id = s.customer_id WHERE c.region = 'west'` 得到 `(20,2,1)`。这项对照要求 T3 接通实际连接计划，完整的连接语义矩阵留在 T4。
- `cargo test --offline --locked -p metric-compiler --test sql_source --test semantic_compile --no-fail-fast` 在实现后及追加异名连接键对照后均退出 0，8 个来源测试、12 个原编译测试全部通过。见 `.artifacts/002-t3-first.log`、`.artifacts/002-t3-review.log`。
- **CLI 冒烟**。用 `python3.14` 组装规格示例及变体，执行 `target/debug/metric compile --request -`。原始左连接、交换 catalog、改为内连接均退出 0，计划含 sales、customers 及 JOIN，能力为 `semantic_compile_sql_source_v1`，诊断为空。region 在左连接中可空、内连接中非空。缺右表、重复右表、歧义列、键类型不一致、未使用右列类型不支持均退出 2，stdout 为空，stderr 的错误三元组符合合同。重复表定位到 `/catalog/tables/2/name`，调换顺序后未使用右列的错误定位到 `/catalog/tables/0/columns/2/type`。
- `python3 scripts/check.py` 退出 0。6 个 Python 测试、3 个切片的规格检查、fmt、Clippy（`-D warnings`）、45 个 Rust 测试及 rustdoc 全部通过。见 `.artifacts/002-t3-check.log`。
- 未运行双表完整分组结果、重复键和空表矩阵、生产双表零扫描、双表真实 HTTP 与 CLI 文件模式、远端 CI、Spark 差分及后端原生执行、目标 SQL 改写、本地补偿、数据损失验证。H202—H204、H207—H210 保留 `pending`。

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
