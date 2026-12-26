# 028 Doris 数据源绑定与执行许可

状态为 `implemented`。见[验收记录](evidence.md)与[实际查询结果](results.txt)。

[031](../031-doris-business-e2e/spec.md) 增加 `LocalReader::bind(Model, ItemsBinding)`，沿用下述绑定与逐次核验规则。`bind_items` 等价于选择 `Model::Items`。

在 [027](../027-doris-readonly-execution/spec.md) 的本机只读连接上增加执行许可。部署侧用 `LocalReader::bind_items(ItemsBinding)` 固定 `internal.readonly_lab` 下的物理表、明细粒度和逐列保真依据。`Some(true)` 表示保真，`Some(false)` 表示已损失，缺失表示未知。查询方只能调用 `BoundReader::execute(&CompileRequest)`，不能传入目标、SQL、许可或连接信息。旧快照执行入口只编译进测试。

只许可 [items 请求](../../crates/metric-doris/src/items.json) 在 027 实测的全局、追加 `WHERE category > 100` 和按 category 升序分组的加权价格计划。按绑定后的完整计划、输出和有序 catalog 核对，包含常量。`CompiledQuery::emit_doris_for_table` 对单个指定逻辑表在生成阶段绑定物理表。原 `emit_doris` 和 012 的 `Unverified` 合同不变。

每次执行在同一连接校验单节点 FE/BE 实际构建、存活、UTC、查询时限、表模型及完整物理 schema。失败不提交业务 SELECT，不返回部分数据或服务端原文。禁止回退。CLI、HTTP、其他模型、并发 DDL 与远程部署均不在本次范围。

- H2801 只允许单段物理名、唯一逻辑表与固定列合同。禁止用请求改表或更改列类型、顺序及可空性。
- H2802 三个已验证计划通过。相同输出的其他计算、常量或排序被拒。缺失和损失的明细或必需列分别拒绝，不要求未使用列的保真声明。
- H2803 构建不符、节点缺失或失活、错误会话、表模型及列漂移均在业务查询前拒绝。
- H2804 本机表级只读身份查询与逻辑表异名的明细，核对全局、空集和分组。表权限撤销、同名表结构变化及非明细存储均拒绝。
