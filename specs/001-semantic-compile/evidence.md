# 001 验证证据

## T1 补充核查（2026-12-12，UTC）

本次只更新了锁文件和文档。T6、T7 的审计结果保留为当时的快照。当前状态及上游链接见[依赖记录](dependencies.md)。

- **基线**。`cargo test --locked --offline --workspace` 通过37个测试。`cargo audit --version` 退出101，本机未安装 cargo-audit，未运行该工具。`cargo deny --frozen check advisories` 使用 cargo-deny 0.20.2 默认配置，在 `35cac1c` 上复现3项 `unmaintained` 和3项 `yanked`，退出1。
- **刷新**。`cargo deny --locked fetch db index` 退出0。`git ls-remote https://github.com/RustSec/advisory-db.git HEAD` 与本地公告库的 `git rev-parse HEAD` 均为 `9af89d8dc6de67777f9d58b78106c8add835ea2b`（2026-12-11）。更新锁文件前运行 `cargo deny --locked check advisories` 仍报相同6项，退出1。
- **上游与依赖树**。用 `curl` 读取 crates.io API 和稀疏索引。GitHub REST API 返回403限流，改用上游仓库的 `commits/HEAD.atom`、维护公告及 RustSec 原文。用 `cargo tree --locked --offline -i <包名> --depth 1` 反查 chrono、chrono-tz、humantime 和 object_store，用 `cargo tree --locked --offline -i chrono-tz -e features` 确认特性来源。反查 arrow 和 sqlparser 各得到一个版本。仅对照 55.3.0 和 56.0.0 的发布元数据，未切换或构建这两个 DataFusion 版本。
- **修复撤回版本**。先运行 `cargo update -p serde --precise 1.0.230 --dry-run`，确认范围后去掉 `--dry-run` 执行。`cargo fetch --locked --target x86_64-apple-darwin` 成功。用 `python3.14` 解析 `git show HEAD:Cargo.lock` 和新锁文件，逐项断言只有 serde、serde_core、serde_derive 的版本和校验和变化。三个包的新旧校验和均匹配 crates.io 索引，1.0.229 均已撤回，1.0.230 均未撤回。
- **独立审计未通过**。新锁文件下 `cargo deny --locked check advisories` 与 `cargo deny --frozen check advisories` 均退出1，撤回警告归零。逐一读取该提交的三份公告，确认 `RUSTSEC-2026-0543`、`RUSTSEC-2026-0555`、`RUSTSEC-2026-0542` 均未撤回、无修复版本，分别对应 chrono、chrono-tz、humantime。未配置忽略项或降低检查级别。
- **序列化回归**。新锁文件下 `cargo test --locked --offline --workspace` 通过37个测试。`cargo build --locked --offline -p metric-cli` 成功。用 `python3.14` 提取本规格首个 JSON 示例，核对定义和 YAML 示例一致。启动 `target/debug/metric serve --bind 127.0.0.1:0`，实测 `127.0.0.1:56332` 的 `/healthz`、`/readyz` 均返回200。将相同字节分别传给 `POST /v1/compile` 和 `target/debug/metric compile --request -`，三组响应解析后逐项相等。成功示例返回200，CLI 退出0，输出依次为可空的 `region:utf8` 和 `revenue:int64`。查询隐藏列返回422与 `UNKNOWN_FIELD`，单字符 `{` 返回400与 `INVALID_REQUEST`，两次 CLI 均退出2。SIGINT 后服务退出0。

- **完整门禁**。`python3 scripts/check.py` 退出0。6个 Python 测试、2个切片的规格映射、fmt、Clippy（`-D warnings`）、37个全特性 Rust 测试及 rustdoc 全部通过。用 `python3.14` 对照 `spec.toml` 与 `.artifacts/check.log`，H101—H111 各有一条对应测试通过记录。`git diff --check` 和 `git diff --cached --check` 均通过。未运行远端 CI、后端验证或发布操作。

## T7 状态收尾（2026-12-12）

以T6提交`fe9ea29`为基线，001由`ready`转为`implemented`。本次仅更新规格、产品边界与验收记录，未修改Rust代码、依赖或对外合同。

- `python3.14 scripts/check_specs.py`在变更前检查2个切片，0个错误。变更后用`python3.14`的`tomllib`读取`spec.toml`并逐项对照本轮`.artifacts/check.log`。H101—H111连续且无重复，11项均无`pending`字段，每个映射的测试均有一条通过记录。
- `python3 scripts/check.py`在固定的Rust 1.98.1下退出0。6个Python测试、2个切片映射、fmt、Clippy（-D warnings）、37个Rust测试（API 8、CLI 7、编译器22）及rustdoc全部通过。H108的取消与许可回收、H109的生产扫描计数、H110的分组排序执行结果由映射外的补充测试一并验证。
- 直接提取`spec.md`首个JSON代码块传给`target/debug/metric compile --request -`。原示例省略了度量，退出2并返回`INVALID_DEFINITION`，路径为`/metric_view/definition/measures`。补全后核对解码的definition与下方YAML逐字一致。CLI退出0，stderr为空，结果符合示例，计划文本非空且无MEASURE残留。
- 使用`target/debug/metric serve --bind 127.0.0.1:0`在本机`127.0.0.1:50413`复跑真实冒烟。Python标准库`http.client`请求`GET /healthz`、`GET /readyz`和`POST /v1/compile`均返回200。就绪能力仅有compile。以修正后的JSON示例作为正文，HTTP与CLI响应解析后完全一致，输出依次为可空的`region:utf8`和`revenue:int64`。SIGINT后服务退出0。
- 验收限于请求内定义和catalog到类型化计划的编译。生产不执行查询，SQL来源、DDL、持久化、目标SQL生成、后端连接与补偿执行均在范围外。T7未运行远端CI、后端验证或依赖审计。T6离线审计的3项停止维护错误和3项撤回版本警告仍由[T1补充核查](tasks.md)跟踪，见[依赖记录](dependencies.md)。未提交、推送或发布。

## 提交前复核（2026-12-12，T6）

- 提交前复跑`python3 scripts/check.py`退出0：6个Python门禁测试、2个切片映射、fmt、Clippy（-D warnings）、37个Rust测试（API 8、CLI 7、编译器22）与rustdoc全部通过；最终日志`.artifacts/check.log`，与下文T6记录的37个测试一致。
- 本批T6改动已本地提交，未推送远端；下文T6一节中的"本次未提交或推送"以本节为准。
- 限制不变：离线依赖审计仍有3项unmaintained错误与3项yanked警告待处理（见dependencies.md）；未运行远端CI、在线公告更新或发布操作。

## T6 集成验收（2026-12-12）

- 首次`python3 scripts/check.py`中断，未计为通过。完整重跑退出0，6个Python测试、2个切片的规格映射、fmt、Clippy（-D warnings）、37个Rust测试（API 8、CLI 7、编译器22）和rustdoc全部通过。日志见`.artifacts/check.log`。独立依赖审计未通过，详见本节末尾。
- H101—H111均已映射，001由draft转为ready，最终状态收尾留给T7。本次未提交或推送。

### H109 自动化验证

- 基线为T5提交`7c9501a`。`cargo test --locked --offline -p metric-cli -p metric-compiler --test compile --test semantic_compile`通过14个测试。CLI测试复用工作区已有的tower调用Router，Cargo.lock仅新增本地metric-cli对tower的依赖关系。未改生产代码。
- `cargo test --offline -p metric-cli -p metric-compiler --test compile --test semantic_compile --no-fail-fast`通过16个测试。新增的两个测试验证T5已有行为，首次运行即通过。
- `api_and_cli_share_compile_contract`向Router和`metric compile --request -`传入相同字节。`crates/metric-cli/tests/fixtures/grouped.json`保存完整PG查询、YAML、catalog和profile。两端均按SELECT顺序输出`orders:int64`非空、`area:utf8`可空、`total:int64`可空，另检查能力、诊断和计划格式。无效JSON、隐藏列amount、列类型decimal分别断言HTTP 400/422/422、CLI退出2与相同的code/stage/path。CLI文件、分文件模式和输出流继续由T5用例覆盖。
- `production_compile_describes_plan_without_scanning`直接调用生产`compile`，从返回计划的TableScan取出实际的`SchemaOnlySource`。编译完成和生成响应后，两次读取扫描计数均为0。随后测试单独调用同一源的`scan`，确认明确报错且计数变为1。该反例没有执行数据查询。
- 断言有效性验证命令为`cargo test --locked --offline -p metric-cli -p metric-compiler --test compile --test semantic_compile --no-fail-fast -- api_and_cli_share_compile_contract production_compile_describes_plan_without_scanning`。在测试中临时将CLI结果orders改为可空，并在首次计数前额外请求一次扫描，两项分别因true与false不符、1与0不符失败，退出101。移除两个临时变异后复跑同一命令，两项通过。

### 本机真实HTTP与CLI

- `cargo build --offline --locked -p metric-cli`通过。首次绑定端口被沙箱拒绝，随后在沙箱外用Python标准库`subprocess`启动`target/debug/metric serve --bind 127.0.0.1:0`，用`http.client`连接本机实际分配的`127.0.0.1:62857`。`GET /healthz`返回200与ok，`GET /readyz`返回200与ready，能力仅有compile。
- 以`application/json`将上述分组夹具原文POST到`/v1/compile`，并运行`target/debug/metric compile --request crates/metric-cli/tests/fixtures/grouped.json`。HTTP 200、CLI退出0且stderr为空，两个schema均与上述三列预期一致。
- 将查询改为`SELECT amount FROM sales_metrics`，再用单字符`{`作为另一份非法请求，分别对照真实POST和`target/debug/metric compile --request -`。前者为422与`UNKNOWN_FIELD/query_bind`，路径`/query`。后者为400与`INVALID_REQUEST/request`，根路径为空。CLI均退出2，stdout为空，stderr的错误三元组与HTTP一致。向服务发送SIGINT后正常退出0。

### 依赖审计与边界

- `cargo audit --version`退出101，未安装cargo-audit。改用已安装的cargo-deny 0.20.2。`cargo deny --frozen check advisories`首次无法取得只读目录中的锁，在沙箱外离线重跑退出1。默认配置与本机2026-12-08公告库`35cac1c`报告3个unmaintained错误和3个yanked警告，详见[依赖记录](dependencies.md)。未忽略告警或调整锁定版本。
- 仅验证请求内schema与自动编译的本地计划，未测试远端后端、补偿执行或数据损失路径。未运行远端CI、在线公告更新或发布操作。

## 提交前复核（2026-12-12，T5）

- 提交前复跑`python3 scripts/check.py`退出0：6个Python门禁测试、2个切片映射、fmt、Clippy（-D warnings）、35个Rust测试（API 8、CLI 6、编译器21）与rustdoc全部通过；最终日志`.artifacts/check.log`，与下文T5记录的35个测试一致。
- 本批T5改动已本地提交，未推送远端；下文T5一节中的"未提交、推送或发布"以本节为准。
- 限制不变：未执行依赖审计与远端CI；001仍为draft，仅H109保留pending。

## T5 API与离线CLI（2026-12-12）

### 测试先行与修复

- 基线`cargo test --locked -p metric-api -p metric-cli -p metric-compiler --test health --test cli --test contract --test semantic_compile`退出0，18个测试通过。
- 更新000活动合同后，`cargo test --offline -p metric-api --tests --no-fail-fast`退出101。旧ready返回503，空JSON请求返回404。首次预算测试还触发了格式化宽度上限，改用空格填充正文，先断言状态码再解析响应。
- `cargo test --offline -p metric-api -p metric-cli --test compile --no-fail-fast`退出101。API两个测试收到404，ready收到503。CLI报告未知子命令`compile`，参数帮助缺失，向提前退出的进程写入大请求出现BrokenPipe。
- 接入后`cargo test --offline -p metric-api --no-fail-fast`仍有1项失败。`cargo test --offline -p metric-api --test compile enforces_request_budgets_and_compiler_capacity`定位到合法64层嵌套谓词返回422/RESOURCE_LIMIT。语句解析为parse_statement、parse_query各留一层递归空间，表达式深度仍限制为64，超限即停止遍历。`cargo test --locked --offline -p metric-api`通过。预算测试后改名为`enforces_request_budgets`，并发另有单元测试。
- `cargo test --locked --offline -p metric-cli --no-fail-fast`通过。另用`target/debug/metric compile --request -`复现将metric_view对象改写成位置数组仍成功。`cargo test --offline -p metric-compiler --test contract rejects_positional_arrays_in_place_of_json_objects`退出101。改为严格按对象读取请求、定义、catalog、表和列，保留Serde的重复字段与未知字段检查。`cargo test --offline --locked -p metric-compiler --test contract`及`cargo test --locked --offline -p metric-api -p metric-cli --test compile`通过。

### 验收与限制

- H108由API的`enforces_request_budgets`、`rejects_json_shape_media_and_unsupported_inputs`覆盖。请求体256 KiB、定义64 KiB、各SQL字段16 KiB、128列、32维度、32度量、64层嵌套与左结合分别验证边界和超限。另验证8000个加号组成的长链被拒绝。超大正文返回413，结构超限返回422，JSON错误400，媒体类型错误415。
- `cancellation_keeps_capacity_until_worker_finishes`持有3个许可，启动第4个阻塞任务后取消等待方，路由仍返回503/COMPILER_BUSY，任务结束后可重新获取许可。`internal_errors_hide_details`验证500不暴露内部路径。未模拟真实网络断连。
- H110由`grouping_ordering_and_compile_readiness_contract`、`grouping_and_ordering_core_contract`与000活动测试覆盖。`metric_api::app()`返回Result，服务绑定端口前实际编译本地COUNT样例，成功才开放仅声明compile的ready路由。
- H109的CLI部分验证两种互斥形式、文件与stdin、输入错误、请求体与组装后预算、退出0/2及输出流。分文件模式采用固定dialect/profile并以紧凑JSON计算总大小。退出1和内部错误脱敏由`internal_failure_uses_stderr_and_exit_one`注入内部错误验证。`cargo fmt --all`后`cargo test --offline --locked -p metric-api -p metric-cli --no-fail-fast`退出0，14个测试通过。
- `python3 scripts/check.py`退出0，6个Python测试、2个切片映射、fmt、Clippy（-D warnings）、35个Rust测试（API 8、CLI 6、编译器21）和rustdoc全部通过，日志`.artifacts/check.log`。`git diff --check`通过。复用已有工作区依赖，Cargo.lock仅更新本地crate依赖关系。
- 001仍为draft，仅H109保留pending。未运行T6共享fixture跨入口等价、生产扫描计数和真实HTTP/CLI联调冒烟，未执行依赖审计、远端CI或后端验证。未提交、推送或发布。

## 提交前复核（2026-12-12，T4/T4a/T4b）

- 提交前复跑`python3 scripts/check.py`退出0：6个Python门禁测试、切片映射检查、fmt、Clippy（-D warnings）、25个Rust测试（3个API骨架＋2个CLI骨架＋2个受检SUM＋2个合同＋5个依赖前提＋11个业务编译）与rustdoc全部通过；最终日志`.artifacts/check.log`，与下文T4b记录的测试数一致。
- 本批T4/T4a/T4b改动已本地提交，未推送远端；下文各节中的"本次改动未commit/push"以本节为准。
- 限制不变：未执行cargo audit，未运行远端CI；H108—H110仍为pending，状态draft。

## T4a/T4b定义合同对齐Spark（2026-12-12，本地验证完成）

- 依据：用户2026-12-12确认定义体用YAML、source写SQL另立切片、表达式方言保持PG。请求合同改为`metric_view{name, definition}`＋`catalog{tables[{name, columns}]}`；`definition`是Spark metric view 0.1结构的YAML文本，物理表元数据只来自catalog。旧的内联JSON定义形状已移除，不保留兼容入口。
- 先改规格再改代码：spec.md（输入合同、错误表、校验顺序、预算、CLI两种形式、H111）、plan.md、spec.toml、tasks.md、dependencies.md（yaml-rust2 0.13.2，`default-features = false`，Cargo.lock新增arraydeque、hashlink、yaml-rust2）。
- 红灯：DTO改为新形状、`definition::bind`以内部错误占位后，`cargo test -p metric-compiler --offline`退出101；`semantic_compile`的10个测试全部失败，原因均为占位返回`(InternalError, Internal, "")`，其余11个测试（受检SUM、合同形状、依赖前提）通过。日志`.artifacts/t4a-red.log`。既有H101—H107测试只改了夹具渲染（测试模型→YAML定义体＋catalog）和错误路径（`/definition/...`→`/metric_view/definition/...`、`/metric_view/name`、`/catalog/tables/0/columns/...`），断言的语义不变；源列重名、列名非法、表无列三项的期望由`(INVALID_DEFINITION, definition)`改为`(INVALID_CATALOG, catalog)`，与新错误表一致。
- 实现：新增`metric_view.rs`（按字段结构消费yaml-rust2事件流，不建通用YAML树，不随嵌套深度递归）；`sql.rs`新增`parse_table_reference`（先按多段标识符、再按SQL语句分类，与Spark `Source.apply`顺序一致）；`definition.rs`新增`bind_source`（按全名逐段匹配恰好一张表，只校验被引用表）；`lib.rs`新增`INVALID_CATALOG`与stage `catalog`。同一命令退出0，21个测试通过（日志`.artifacts/t4b-green.log`）。
- 断言有效性：19个临时变异逐个应用、运行`semantic_compile`、恢复并核对文件哈希，全部被发现（日志`.artifacts/t4b-mutation.log`记录前18个，第19个“不校验表名各段”单独运行）。覆盖：语法预扫描、重复键、锚点、tag、`~`为null、多文档、version、路径转义、定义体预算、维度/度量上限、同名表、视图名与表名冲突、source折叠、表名后多余内容、SQL来源分类、表名段数与各段合法性、未引用表不校验、列重名。变异只覆盖这19处。
- 独立只读审查（未运行代码，结论由我逐条写成测试复核）：未发现panic、事件流错位或无界资源路径；5条成立并已修复，均先红后绿（`.artifacts/t4b-review-red.log`为首个红灯，`.artifacts/t4b-review-steps.log`记录每修一条后失败点前移）：
  1. 定义体含NUL字符时，其后的内容被读取器当作流结束而静默丢弃，文档仍被接受→改为`(INVALID_DEFINITION, definition, /metric_view/definition)`。
  2. `source: "'sales'"`被当作表名接受（sqlparser把单引号字符串也当标识符）→表名各段只允许未引用或双引号，现为SQL_PARSE_ERROR。
  3. 流首BOM被并入第一个键，报出含不可见字符的“未知字段”路径→忽略流首BOM。
  4. 视图名称先于定义体尺寸校验→尺寸预算提前到请求阶段。
  5. “measures至少一个”晚于source和catalog→归入定义体结构校验。
  回归测试`metric_view_review_regressions_keep_contract`另固定了审查指出的测试缺口：恰好128列、source恰好16 KiB、键上的锚点/tag/复杂键、不同引号写法的重复键、容器上的锚点和tag、plain null与带引号`"null"`的区别、视图名与多段表名末段相同应允许；`tests/contract.rs`补充嵌套层级必填字段与`definition`传对象的拒绝。该测试不映射H编号。
- 规格随修复补充的条文：null写法的适用范围、BOM与NUL、表名段的引号规则、完整校验顺序。
- 完整门禁：`python3 scripts/check.py`退出0（日志`.artifacts/t4b-check.log`）：6个Python门禁测试、切片映射检查、fmt、Clippy（-D warnings）、25个Rust测试（3个API骨架＋2个CLI骨架＋2个受检SUM＋2个合同＋5个依赖前提＋11个业务编译）及rustdoc全部通过。H111移除pending；H108—H110仍pending，状态draft。
- 已知偏差与限制：
  - 未加引号的保留字（如`source: select`、`source: table`）被当作普通标识符：catalog无此表时报UNKNOWN_RELATION，有则可编译。sqlparser不按PG保留字表拒绝，本次未自建保留字表。
  - `%YAML`指令和未知指令后接`---`时被读取器接受；别名分支实际不可达（引用已定义的锚点时锚点先被拒绝，引用未定义的锚点由读取器报语法错误）。
  - flow嵌套超过读取器的256层上限按YAML语法错误报告，不是RESOURCE_LIMIT。
  - filter、expr、query各自的16 KiB边界仍只有T3/T4的既有覆盖，HTTP层预算属于H108（T5）。
  - CLI的`--name/--metric-view/--catalog/--query`形式只写入了规格，T5实现；API/CLI骨架尚未接入compile。
  - SQL来源切片尚未建立规格目录。
  - 未执行cargo audit和远端CI；本次改动未commit/push。

## T4核心矩阵（2026-12-12，本地验证完成）

- 基线：T2/T3及审查修复已在提交f867831中；本次只新增测试和文档，未改动`crates/metric-compiler/src`。
- 在`semantic_compile.rs`新增6个测试：`global_grain_and_filters_preserve_semantics`（H102）、`multiple_dimensions_and_identifier_scopes`（H103）、`null_empty_distinct_and_overflow_contracts`（H104）、`distinguishes_parse_errors_from_unsupported_syntax`（H106）、`validates_all_definitions_and_types`（H107）、`grouping_and_ordering_core_contract`（H110的编译器核心部分）。成功用例执行编译器生成的实际计划，结果按物理类型严格读取、不做类型转换；拒绝用例逐条断言code/stage/path。
- 没有取得红灯：`cargo test -p metric-compiler --offline --test semantic_compile`首次运行即退出0，9个测试通过（日志`.artifacts/t4-red.log`）。这些行为已由T3实现和审查修复覆盖，新测试没有发现生产缺陷。
- 因首次即通过，改用临时变异确认断言有效（脚本逐个修改`src`、运行同一命令、再从备份恢复，恢复后文件哈希一致；日志`.artifacts/t4-mutation.log`）。7个变异全部被发现：丢弃消费WHERE→H102失败；表别名不生效→H103失败；SUM改回原生int64累加→H104失败；多语句只取第一条→H106失败；SUM接受utf8列→H107失败；NULL排序默认值取反→H110核心失败；不折叠未加引号标识符→9个测试全部失败。变异只覆盖这7处，不等于全部断言都经过反向验证。
- 规格映射：H102、H103、H104、H106、H107移除pending。H110保持pending，其映射指向尚未建立的`crates/metric-api/tests/compile.rs`，ready能力标记属于T5；H108、H109同样待T5/T6。
- 规格未逐条规定、由测试固定下来的错误码选择：多条语句和非SELECT语句报UNSUPPORTED_SYNTAX/query_bind；GROUP BY序号、ALL、ROLLUP报UNSUPPORTED_SYNTAX，GROUP BY输出别名报UNKNOWN_FIELD；ORDER BY非输出名称报INVALID_QUERY；查询直接调用SUM/COUNT报UNSUPPORTED_SYNTAX；LIMIT超过10000报RESOURCE_LIMIT/request。
- 完整门禁：`python3 scripts/check.py`退出0（日志`.artifacts/t4-check.log`）：6个Python门禁测试、切片映射检查、fmt、Clippy（-D warnings）、23个Rust测试（3个API骨架＋2个CLI骨架＋2个受检SUM＋2个合同＋5个依赖前提＋9个业务编译）及rustdoc全部通过。
- 限制：T4未做独立审查；未执行cargo audit和远端CI；本次改动未commit/push。切片状态仍为draft。

## 提交前复核（2026-12-12）

- 提交前复跑`python3 scripts/check.py`退出0：6个Python门禁测试、切片映射、fmt、Clippy（-D warnings）、17个Rust测试（3个API骨架＋2个CLI骨架＋2个受检SUM＋2个合同＋5个依赖前提＋3个业务编译）与rustdoc全部通过；最终日志`.artifacts/check.log`。
- 本批T2/T3改动已本地提交，未推送远端；上文各节中的"未commit/push"以本节为准。
- 限制不变：未执行cargo audit，未运行远端CI；H102—H104、H106—H110仍为pending，状态draft。

## T3独立审查与修复（2026-12-12，本地验证完成）

- 独立只读审查T3实现，返回6条缺陷，逐条核对后均成立：
  1. 三段限定名`MEASURE(sales_metrics.t.revenue)`落入`(INTERNAL_ERROR, plan)`，应为`(INVALID_MEASURE, query_bind)`；INTERNAL_ERROR的stage应为`internal`。
  2. AST深度64可被左结合AND长链绕过；解析器`RecursionLimitExceeded`被报为SQL_PARSE_ERROR，应为`(RESOURCE_LIMIT, request)`。
  3. 裸boolean列或字面量作谓词被接受，应为UNSUPPORTED_SYNTAX。
  4. `amount >= -9223372036854775808`（i64::MIN）误报TYPE_ERROR。
  5. `(MEASURE(revenue))`误报INVALID_MEASURE，应为UNSUPPORTED_SYNTAX。
  6. 定义filter中的限定引用`sales.amount`报UNKNOWN_RELATION，应为UNSUPPORTED_SYNTAX。
- 红灯：新增`review_regressions_keep_contract_codes`（8处断言）；`cargo test -p metric-compiler --offline --test semantic_compile review_regressions`退出101，首个断言得到`(InternalError, Plan, "/query")`而非`(InvalidMeasure, QueryBind, "/query")`，此时H101/H105仍通过。日志`.artifacts/t3-review-red.log`。
- 修复：`sql.rs`在解析成功后按Visitor核对表达式嵌套深度，并把递归超限映射为RESOURCE_LIMIT/request；定义作用域的限定引用、裸boolean列与字面量改为UNSUPPORTED_SYNTAX；负号字面量按i128解析再转i64。`query.rs`的MEASURE参数只接受一段或两段标识符，括号包裹的MEASURE交由通用白名单拒绝，`internal()`的stage改为`internal`。`lib.rs`的`CompileError::internal`同步改为`internal`。spec.md未改动：六条均按既有语义子集和错误表修正实现。
- 修复过程中的两次失败均未放宽断言：`matches!`在同一模式中混用绑定分支导致编译错误；括号计数把未加括号的MEASURE重复计入，使3个测试全部失败。修正后同一命令退出0，3个测试通过（日志`.artifacts/t3-review-green.log`）。
- 首次完整门禁退出1，原因仅为`cargo fmt --all --check`对本次新增代码的格式要求；执行`cargo fmt --all`后重跑`python3 scripts/check.py`退出0：6个Python门禁测试、切片映射检查、fmt、Clippy（-D warnings）、17个Rust测试（5个骨架＋5个依赖前提＋2个合同＋2个受检SUM＋3个业务编译）及rustdoc全部通过。日志`.artifacts/t3-review-check.log`保存最终一次运行。
- 限制：回归测试未映射到H编号，spec.toml不变；H102—H104、H106—H110仍为pending，状态draft；未执行cargo audit，未commit/push。

## T3最小贯通（2026-12-12，本地验证完成）

- 实现`definition.rs`（名称/类型/预算/filter/维度/度量全量校验）、`query.rs`（AST白名单、公开作用域、MEASURE形状与位置、展开）、`sql.rs`（PG解析、标识符折叠、谓词子集）、`source.rs`（scan即失败的schema-only提供器）和`lib.rs`（两层过滤→分组聚合→投影→排序→LIMIT）。新增直接依赖`async-trait`（TableProvider实现所需），Cargo.lock已更新。
- 绿灯：`cargo test -p metric-compiler --offline --test semantic_compile`退出0，H101/H105通过（日志`.artifacts/t3-green.log`）。H101执行的是编译器生成的实际计划；计划形状为Filter→Aggregate→Projection，无MEASURE残留。
- 实现过程中的失败均已修复，未放宽断言：`count_all`导出路径错误；`DataFusionError`到内部错误的映射；`col()`将内部大写列名折叠为小写导致找不到列（改用不折叠的列引用）；内部聚合列名含`measure`触发“计划残留MEASURE”断言（改名`METRIC_AGG_*`，测试断言保持原样）。
- 输出合同在`output_columns`中与定义逐列核对（名称、类型、nullable），不一致返回INTERNAL_ERROR，不把计划实际值直接当作合同。
- 完整门禁：`python3 scripts/check.py`退出0（日志`.artifacts/t3-final-check.log`）：6个Python门禁测试、2个切片映射、16个Rust测试（3个API骨架＋2个CLI骨架＋2个受检SUM＋2个合同＋5个依赖前提＋2个业务编译）、fmt、Clippy（-D warnings）、rustdoc全部通过。
- 规格映射：H101/H105已移除pending，测试文件和测试名真实存在；H102—H104、H106—H110保持pending，切片状态仍为draft。

## T2业务编译红灯（2026-12-12）

- 新增`crates/metric-compiler/tests/semantic_compile.rs`：H101执行被测编译器生成的实际计划，H105逐条断言隐藏字段与MEASURE误用的code/stage/path。没有使用手写等价SQL。
- 两次无效尝试均未计入红灯：第一次因`Column`缺少`Clone`在编译阶段失败；修复后第二次因`CompileError`未实现`std::error::Error`再次在编译阶段失败。两者都是测试脚手架错误。
- 有效红灯：`cargo test -p metric-compiler --locked --offline --test semantic_compile`退出101，2个测试均失败，原因是入口返回`NotImplemented`（H101直接报该错误；H105得到`(NotImplemented, Internal, "")`而非预期业务错误）。日志`.artifacts/t2-red.log`。
- 同一命令还验证了多语句、错误位置、修饰符等测试SQL都能被PostgreSQL方言解析，不会在解析阶段提前失败。

## T1依赖前提验证（2026-12-12，本地验证完成）

- 修改前`python3 scripts/check.py`通过：6个门禁测试、5个Rust测试及fmt/Clippy/rustdoc。
- 引入metric-compiler依赖验证crate，DataFusion固定55.2.0；锁文件解析Arrow 59.3.2、sqlparser 0.62.0。依赖用途、来源和在线核查限制见[dependencies.md](dependencies.md)。
- `cargo check -p metric-compiler --offline`退出0，固定rustc 1.98.1，用时2m32s；日志`.artifacts/compiler-build.log`。
- `cargo test -p metric-compiler --offline --test datafusion_prerequisites -- --nocapture`退出101，4通过/1失败：原生SUM(MAX,1)返回-9223372036854775808，违反H104溢出合同。日志`.artifacts/compiler-prerequisites.log`保留原始红灯，用时6m11s包含首次依赖测试构建。
- 新增checked_int64_sum宽精度累加和受检结果转换；原测试保留“溢出必须报错”，进一步核对错误原因为cast overflow/out of range。补强解析递归错误、已知列MEASURE错误及NULL结果断言。
- `cargo test -p metric-compiler --locked --offline --test datafusion_prerequisites -- --nocapture`退出0，5测试通过。
- 新增空集/全NULL/int64边界/抵消及分组负溢出回归。第一轮统一检查任务已取消；第二轮在运行中加入DTO时因Cargo已读取旧依赖清单报unresolved import serde，退出101（`.artifacts/compiler-final-check.log`）。这次是构建时文件变动，不计作预期红灯；须在文件稳定后重跑统一入口。
- 合同红灯：`cargo test -p metric-compiler --offline --test contract`退出101，1通过/1失败；根对象未知字段未被拒绝。随后为所有请求DTO添加serde deny_unknown_fields，保留必填字段和类型标签的分层校验。
- `cargo test -p metric-compiler --locked --offline --test checked_sum`退出0，2个测试通过，覆盖空集、全NULL、int64正负边界、抵消及分组负溢出。
- 文件稳定后再次执行`python3 scripts/check.py`退出0：6个Python门禁测试、2个切片映射、fmt、Clippy、14个Rust测试（5个已有骨架＋9个新增）及rustdoc全部通过。最终完整日志`.artifacts/check.log`。没有忽略测试或放宽溢出断言。
- 独立静态复核确认此前断言漏洞已修正，未发现SUM适配规则的明显阻塞问题；不替代以上运行结果。
- `cargo audit --version`退出101，工具未安装；审计未执行。
- 该阶段H101—H110均未实现；后续T2/T3完成H101/H105，见上文。API/CLI行为在该阶段未改变。

## 历史：定义阶段

日期：2026-12-12。此次工作定义规格并修复draft测试映射的工程支持；未实现语义编译器。

## 已执行

- 阅读当前产品边界、SDD、Rust实现约束、语义测试规则和Rust设计相关合同，形成首切片及H101—H110映射。
- 门禁红灯：`python3.14 scripts/test_harness.py`退出1，5个测试中`test_draft_allows_explicit_pending_mapping`失败，证明旧门禁拒绝draft待建测试。
- 门禁最小修改：只允许draft显式pending=true；ready/implemented拒绝待建映射，已有映射仍检查文件及测试名，所有状态均检查路径边界。
- 首次统一检查仍退出1：macOS临时目录的/tmp与/private/tmp路径别名导致合法目标被判越界。修复为目标与ROOT均resolve后比较；保留draft越界反例，并使用真实存在的测试文件验证ready/implemented仍拒绝pending。
- 最终`python3 scripts/check.py`退出0：6个Python门禁测试、2个切片的规格映射、5个现有Rust骨架测试、fmt、Clippy（-D warnings）、rustdoc全部通过。日志位于本地`.artifacts/check.log`。
- 独立静态只读审查未发现阻碍实现的重要合同问题；该审查未执行测试，不作为业务验收证据。

## 未执行与限制

- H101—H110全部待实现，spec.toml保持draft且每项pending=true。规格映射检查通过不代表任何业务验收已通过。
- 未新增DataFusion/Arrow依赖；未建立compiler crate；未实现compile API/CLI或修改现有readiness行为。
- 依赖版本兼容性、Rust编译器行为、内存语义oracle、真实compile HTTP/CLI及后端验证均未执行。
- 本次未运行远端CI或依赖审计；未commit/push。
