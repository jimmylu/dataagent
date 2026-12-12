# 001 任务

## 本次定义交付

- [x] 定义请求、输出、语义子集、错误与资源预算，写入spec.md。
- [x] 明确模块归属、测试oracle及DataFusion实施前验证，写入plan.md。
- [x] 登记H101—H110待建测试映射，状态保持draft。
- [x] 为draft待建映射补门禁测试与最小支持；最终验证结果写入evidence.md。

## 实现任务

T1—T4b本地实现与验证完成：依赖前提、合同DTO、受检SUM、YAML定义体与catalog绑定、查询绑定和计划构建已落地，H101—H107、H111及H110的分组/排序核心由编译器测试覆盖，固定Rust 1.98.1下完整门禁通过。H108—H110的API/CLI部分仍待实现，compile入口尚未接入。官方在线维护状态及依赖审计受环境限制，作为下列单独待办保留。

- [x] T1 依赖与合同的本地交付：维护Cargo.toml/Cargo.lock及metric-compiler合同类型；核对缓存版本元数据/MSRV。验证：固定工具链构建、schema-only规划、聚合类型/溢出、合同红绿测试及统一门禁通过。
- [ ] T1补充核查：网络可用后核查官方当前维护状态及依赖审计；限制与已尝试命令见dependencies.md和evidence.md。
- [x] T2 测试先行：在semantic_compile.rs建立H101/H105失败测试，保存红灯输出。验证：两次脚手架编译错误被排除后，失败原因为入口返回NotImplemented。
- [x] T3 最小贯通：实现definition/query/source/sql/lib职责，完成分组SUM与字段隔离。验证：H101/H105通过，测试执行实际生成计划；规格映射已移除这两项的pending。
- [x] T3审查修复：独立只读审查发现6条合同偏差，先以`review_regressions_keep_contract_codes`取得红灯再修复。验证：业务编译测试3个通过，完整门禁退出0；详见evidence.md。
- [x] T4 核心矩阵：实现H102—H107及H110核心检查。验证：NULL/空集/distinct/溢出、双维粒度、名称与错误合同全部断言通过；新增6个测试首次运行即通过（行为已由T3及审查修复实现），以7个临时变异确认断言有效。H110映射保持pending，等待T5的API测试。
- [x] T4a 定义合同对齐Spark（用户2026-12-12确认：定义体用YAML、SQL来源另立切片、表达式保持PG）：更新spec/plan与H111映射；DTO改为metric_view＋catalog；迁移测试夹具并取得红灯。验证：既有H101—H107断言语义不变，失败原因是新合同尚未实现。
- [x] T4b YAML与catalog绑定：实现metric_view.rs读取器、source分类、catalog查表与被引用表校验。验证：H101—H107及H111通过，完整门禁通过。
- [ ] T5 API/CLI：实现compile、统一错误、预算/并发与readiness；同步000活动测试及替代说明。验证：H108—H110、文件/stdin及退出码测试。
- [ ] T6 集成验收：共享fixture验证API/CLI等价，运行真实HTTP/CLI冒烟和python3 scripts/check.py；依赖审计运行情况写入evidence.md。
- [ ] T7 状态收尾：测试建立后清除对应pending，验收通过后标implemented，检查未实现范围仍明确；不提交或发布，除非另有授权。
