# 001 任务

## 本次定义交付

- [x] 定义请求、输出、语义子集、错误与资源预算，写入spec.md。
- [x] 明确模块归属、测试oracle及DataFusion实施前验证，写入plan.md。
- [x] 登记H101—H110待建测试映射，状态保持draft。
- [x] 为draft待建映射补门禁测试与最小支持；最终验证结果写入evidence.md。

## 后续实现任务（尚未执行）

- [ ] T1 依赖与合同：维护Cargo.toml/Cargo.lock及metric-compiler合同类型；核对版本维护状态/MSRV。验证：固定工具链构建、schema-only规划和聚合类型/溢出探针。
- [ ] T2 测试先行：在semantic_compile.rs建立H101/H105失败测试，保存红灯输出。验证：失败源于缺失能力，而非测试语法/环境错误。
- [ ] T3 最小贯通：实现definition/query/lib职责，完成分组SUM与字段隔离。验证：H101/H105通过，测试执行实际生成计划。
- [ ] T4 核心矩阵：实现H102—H107及H110核心检查。验证：NULL/空集/distinct/溢出、双维粒度、名称与错误合同全部断言通过。
- [ ] T5 API/CLI：实现compile、统一错误、预算/并发与readiness；同步000活动测试及替代说明。验证：H108—H110、文件/stdin及退出码测试。
- [ ] T6 集成验收：共享fixture验证API/CLI等价，运行真实HTTP/CLI冒烟和python3 scripts/check.py；依赖审计运行情况写入evidence.md。
- [ ] T7 状态收尾：测试建立后清除对应pending，验收通过后标implemented，检查未实现范围仍明确；不提交或发布，除非另有授权。
