# 047b 受管语义 SQL 动态执行许可

状态为 `implemented`。接续 [047a](../047a-sql-console/spec.md)，见[验收记录](evidence.md)。用户在控制台看到 `region` 和 `warehouse` 后，可以直接查询二者的组合。

```sql
select region,warehouse from inventory_metrics group by region,warehouse;
```

沿用 `POST /v1/assets/sql/{id}` 和 CLI。由部署者在身份的 `managed` 中设置 `dynamic_sql: true`，缺省关闭。仅当 `execute`、`sql` 和 `dynamic_sql` 同时授权且模型、来源和当前发布均可访问时，才允许动态计划。客户端不能传策略。`/session` 的 `sql` 仍只表示能否提交临时 SQL。旧账号、登记查询、发布预检、独立查询的执行范围不变。

动态许可扩展已发布模型上的单表分组和全局聚合。沿用消费语法，维度用 `GROUP BY`，度量用 `MEASURE`，期末用 `CLOSING_SUM`。允许公开维度过滤、分组、已支持的聚合后过滤、别名排序及 `LIMIT`。检查每个计划操作、来源保真和 Doris 候选。仍拒绝动态多源、未经许可的窗口和未知运算。保留原先已验证的完整计划。不得透传 SQL、近似替代、降级本地或改变模型过滤。数值、日期、NULL、精确去重、行数、字节、超时和取消合同不变。

- H4721 用户的原句在真实三行样例中得到 `(1,10)` 和 `(1,20)`，无排序时按集合核对。模型过滤排除未批准行，空集保留列名。
- H4722 可组合维度与度量，变更日期、别名、排序和行数限制。核对整数、Decimal、精确去重、NULL 和期末语义。
- H4723 旧授权仍按固定计划执行。缺少执行或 SQL 权限返回 403。隐藏列返回 422 `INVALID_QUERY`，客户端指定策略返回 400。受管任务、终态、审计、撤销与 047a 一致。
- H4724 固定计划之外按类型化操作判定，未许可能力、来源缺证或失真不得调用业务 SELECT。拒绝仍为 422 `POLICY_BLOCKED`。原固定计划库和编译器通用结论不变。
- H4725 `emit_doris_for_table` 的直接分组列若逻辑非空，允许 Doris 协议省略非空标记。按绑定位置识别，拒绝实际 NULL、列名或类型不匹配。通用 `emit_doris` 维持原校验。
