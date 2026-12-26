# 001 任务

## 本次定义交付

- [x] 定义请求、输出、语义子集、错误与资源预算，写入spec.md。
- [x] 明确模块归属、测试oracle及DataFusion实施前验证，写入plan.md。
- [x] 登记H101—H110待建测试映射，状态保持draft。
- [x] 为draft待建映射补门禁测试与最小支持；最终验证结果写入evidence.md。

## 实现任务

T1—T7的语义编译交付已完成，状态为`implemented`。H101—H111均已通过本地验收。独立依赖审计仍有3项传递依赖停维错误。

- [x] T1 依赖与合同的本地交付：维护Cargo.toml/Cargo.lock及metric-compiler合同类型；核对缓存版本元数据/MSRV。验证：固定工具链构建、schema-only规划、聚合类型/溢出、合同红绿测试及统一门禁通过。
- [x] T1补充核查已完成。已核实上游维护活动，更新公告库并复核T6的6项报告。Serde 三个包升级至 1.0.230 后清除全部撤回警告。详见[依赖记录](dependencies.md)与[验证证据](evidence.md)。
- [ ] 上游跟踪。待 DataFusion、Arrow、object_store 移除相关依赖或 RustSec 更新公告后，复查 `chrono`、`chrono-tz`、`humantime` 的引入路径，重跑 `cargo deny --locked check advisories` 和 `python3 scripts/check.py`。
- [x] T2 测试先行：在semantic_compile.rs建立H101/H105失败测试，保存红灯输出。验证：两次脚手架编译错误被排除后，失败原因为入口返回NotImplemented。
- [x] T3 最小贯通：实现definition/query/source/sql/lib职责，完成分组SUM与字段隔离。验证：H101/H105通过，测试执行实际生成计划；规格映射已移除这两项的pending。
- [x] T3审查修复：独立只读审查发现6条合同偏差，先以`review_regressions_keep_contract_codes`取得红灯再修复。验证：业务编译测试3个通过，完整门禁退出0；详见evidence.md。
- [x] T4 核心矩阵：实现H102—H107及H110核心检查。验证：NULL/空集/distinct/溢出、双维粒度、名称与错误合同全部断言通过；新增6个测试首次运行即通过（行为已由T3及审查修复实现），以7个临时变异确认断言有效。H110映射保持pending，等待T5的API测试。
- [x] T4a 定义合同对齐Spark（用户2026-12-12确认：定义体用YAML、SQL来源另立切片、表达式保持PG）：更新spec/plan与H111映射；DTO改为metric_view＋catalog；迁移测试夹具并取得红灯。验证：既有H101—H107断言语义不变，失败原因是新合同尚未实现。
- [x] T4b YAML与catalog绑定：实现metric_view.rs读取器、source分类、catalog查表与被引用表校验。验证：H101—H107及H111通过，完整门禁通过。
- [x] T5 API/CLI：接入compile、统一错误、预算/并发与readiness；同步000活动测试及替代说明。验证：H108、H110及H109的CLI文件/stdin、退出码与输出流测试。
- [x] T6 集成验收：共享fixture验证API/CLI等价，生产计划扫描计数为0，真实HTTP/CLI冒烟和`python3 scripts/check.py`通过。独立依赖审计结果已写入evidence.md。
- [x] T7 状态收尾。核对H101—H111的测试映射、完整门禁和真实冒烟记录，确认无pending后将切片标为`implemented`。同步产品边界、实现说明与[验收证据](evidence.md)。提交或发布仍需单独授权。
