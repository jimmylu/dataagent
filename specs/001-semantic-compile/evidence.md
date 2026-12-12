# 001 验证证据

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
- H101—H110保持pending，当前为手写SQL依赖探针，不是业务编译器。API/CLI行为未改变。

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
