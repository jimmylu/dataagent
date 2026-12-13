# 002 任务

切片状态为 `draft`。T2 已通过 H201 单表验收，下一步是 T3 双表绑定。H209 的单表对照已通过，双表零扫描验证留待 T4。测试名与验收项见 [spec.toml](spec.toml)。

- [x] 规划。定义输入示例、语法边界、错误和人工预期，核对 001 的兼容点。验证记录见 [evidence.md](evidence.md)。
- [x] T1 单表合同与红灯。在 `crates/metric-compiler/tests/sql_source.rs` 建立 H201 及 H209 的表名对照，固定能力标识与单表 provider 的物理输入合同。表名对照通过，3 个 SQL 来源测试均因 `UNSUPPORTED_SYNTAX` 失败，见[验证证据](evidence.md)。
- [x] T2 单表贯通。接入列投影、别名和 WHERE。H201 与 001 的 H111 正反例均通过，表名来源保留原能力标识，消费查询仍拒绝 JOIN。见[验证证据](evidence.md)。
- [ ] T3 双表绑定。在编译器测试中先写 H205、H206 和多 provider 的失败场景。再实现按全名查表、双表作用域、ON 绑定和 provider 校验。交换 catalog 顺序仍返回相同结果，错误路径使用实际索引。
- [ ] T4 连接语义。为 H202—H204、H209 先写内存执行及零扫描断言。在 `sql_source.rs`、`lib.rs` 和 `source.rs` 构造真实连接计划，核对重复行、空表、NULL、三层过滤与右列可空性。
- [ ] T5 语法与预算。在编译器测试建立 H207、H208 的拒绝矩阵和压线样例，再补齐缺失的 AST 检查与预算。分别验证合法但超范围、解析失败、资源超限和未使用列的绑定错误。
- [ ] T6 跨入口验收。用 `metric-cli/tests/compile.rs` 和共享夹具完成 H210。验证 Router、CLI 各输入形式和真实本机 HTTP 的成功与错误合同，核对生产路径扫描次数。
- [ ] T7 收尾。每项测试落地后删除对应 `pending`。全部映射可执行后转 `ready`，复跑全部门禁和冒烟，补齐证据及 001 替代说明，更新产品边界和 README 后转 `implemented`。
