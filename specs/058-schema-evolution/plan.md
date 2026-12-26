# 实施计划

1. `metric-catalog` 新增 `store/managed/evolution.rs`。纯函数比较两版合同并从快照血缘追溯列，`Session::dependents` 在可重复读只读事务内解析表、核对摘要、读取 `metric.dependencies` 与发布，再在规划并发预算内重编译。复用 `Snapshot::compare`、`Session::read` 和 `verify_links`，读取失败为 `Forbidden` 或 `NotFound` 的模型按不可见处理。
2. `metric-api` 增加 GET 路由和参数校验，沿用目录读取的并发槽、10 秒超时和失败审计。`metric-client` 增加 `CatalogRequest::Dependents`，`metric-cli` 增加子命令。
3. 先写 H5801 单元测试和 H5804 入口测试并观察失败，再实现。H5802 用配置来源的两个版本和直接写入的发布记录，不依赖 Doris。H5803 串行使用临时 Doris 容器，表 `(bucket,qty,buyer)`，数据 `(1,2,10),(1,3,10),(2,NULL,11)`。删列前 `sales_metrics.regional` 预期 `(1,5,2),(2,NULL,0)`，删 `buyer` 后新发布结果相同，`buyer_metrics` 判为 `breaking`。
4. 风险：重编译占用规划并发，单次上限 32 且整体受 10 秒超时约束。隐藏依赖不提示可能误导低权限身份，手册写明。Doris 删列为异步作业，夹具轮询列数后再刷新。
5. 运行 `python3 scripts/check.py`，记录通过、失败与未执行项。更新运维手册的表结构变化步骤、集成手册的接口说明和项目边界。
