# Rust实现约束

- 公共边界使用明确Result和错误类型；binary入口可聚合错误，library保持可分类错误。
- 业务层独立于HTTP、CLI、数据库。新crate在存在实际职责时创建，不提前生成十几个空模块。
- 热路径借用数据；不可变共享用Arc；锁不跨await。CPU规划与I/O任务分离并有并发预算。
- 动态backend集合可用dyn trait；不要把每行求值变成动态分发。
- 生产输入处理避免unwrap/expect；workspace禁止unsafe。改变规则要写明理由和最小作用域。
- DataFusion、Arrow、sqlparser版本在计算切片统一锁定；不得混合不兼容Arrow类型。
- 可重现缺陷先添加失败测试；性能结论必须有release基准与环境，不能因Rust语言推定更快。
