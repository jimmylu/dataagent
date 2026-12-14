# 022 实施计划

1. 更新来源合同，补充失败测试。将 002 的非递归 WITH 拒绝样例改为成功执行，保留 021 的嵌套 WITH 拒绝。
2. `sql_source.rs` 先检查所有 SELECT 形状，再在请求内按顺序建立 CTE 作用域。复用 `BoundSource` 和子查询投影。每个声明绑定后检查展开预算，阻止超限定义继续参与复制。
3. `lib.rs` 按物理表索引复用单表 provider。验证独立的逻辑别名、右侧补空、扫描次数、Doris 实例名和数据损失。沿用锁定依赖。
4. 用 [014 明细](../014-doris-execution-parity/plan.md) 验证 `eligible` 过滤 `cost >= 0` 后按 bucket 连接自身或 `peers`。后者只保留 `net >= 10`。键 1 两侧各两行，四对匹配使两侧和均为 60。键 2 左值 5，右值在直接复用时为 5，链式复用时为空。NULL 键不匹配。按键升序，NULL 末尾。
5. 对照 Router、CLI、内存计划与 Docker 严格差分。运行 `python3 scripts/check.py`，保留实际结果和未执行路径。
