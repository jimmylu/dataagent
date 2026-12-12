# 001 验证证据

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
