# 实施与验证

1. 复用 013、014、027 基线、锁定依赖及 [014 明细](../014-doris-execution-parity/plan.md)。在 `metric-doris` 先写离线拒绝与显式容器测试。
2. 绑定时用同一个编译器从内置请求编译三个许可计划。核对请求 catalog 与实际计划，再由 012 追踪过滤、聚合、排序所需列。逻辑表唯一且索引固定为 0。013 只在扫描节点更换标识符，保留引用与参数序号。
3. 元数据读取与执行共用连接。核对 `SHOW FRONTENDS`、`SHOW BACKENDS`、`DESC`、`information_schema.table_options`。只接受 DUP 表，另需部署侧说明上游未聚合、未丢失列值。关闭物化视图改写、去重转 bitmap/HLL 和 Decimal256。数据库元数据无法证明历史装载保真。
4. 实际执行自动改写的加权价格与金额，核对 8.5000、2.006、精确去重 2，分组价格 16.6667、5.0000、NULL，空集 NULL、NULL、0。保留 027 协议与预算校验。显式运行容器、原差分与 `python3 scripts/check.py`。
