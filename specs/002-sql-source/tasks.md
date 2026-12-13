# 002 任务

切片状态为 `draft`。H201—H209 已通过。下一步是 T6 跨入口验收，仅 H210 待验收。测试名与验收项见 [spec.toml](spec.toml)。

- [x] 规划。定义输入示例、语法边界、错误和人工预期，核对 001 的兼容点。验证记录见 [evidence.md](evidence.md)。
- [x] T1 单表合同与红灯。在 `crates/metric-compiler/tests/sql_source.rs` 建立 H201 及 H209 的表名对照，固定能力标识与单表 provider 的物理输入合同。表名对照通过，3 个 SQL 来源测试均因 `UNSUPPORTED_SYNTAX` 失败，见[验证证据](evidence.md)。
- [x] T2 单表贯通。接入列投影、别名和 WHERE。H201 与 001 的 H111 正反例均通过，表名来源保留原能力标识，消费查询仍拒绝 JOIN。见[验证证据](evidence.md)。
- [x] T3 双表绑定。H205、H206 覆盖全名查表、双表作用域、ON 绑定和 provider 校验。交换 catalog 顺序执行同一内连接，结果一致，错误路径使用实际索引。见[验证证据](evidence.md)。
- [x] T4 连接语义。H202—H204、H209 验证了实际连接计划中的重复行、空表、NULL、三层过滤和右列可空性。生产计划中的两个独立源表在生成响应后扫描计数均为零，显式扫描均失败。见[验证证据](evidence.md)。
- [x] T5 语法与预算。H207、H208 区分解析失败、白名单拒绝、未使用列的绑定错误和资源超限。来源字节数、谓词深度、投影项与逐表列数均验证了压线和超限行为。见[验证证据](evidence.md)。
- [ ] T6 跨入口验收。用 `metric-cli/tests/compile.rs` 和共享夹具完成 H210。验证 Router、CLI 各输入形式和真实本机 HTTP 的成功与错误合同，核对生产路径扫描次数。
- [ ] T7 收尾。每项测试落地后删除对应 `pending`。全部映射可执行后转 `ready`，复跑全部门禁和冒烟，补齐证据及 001 替代说明，更新产品边界和 README 后转 `implemented`。
