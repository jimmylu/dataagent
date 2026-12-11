# 001 定义阶段证据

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
