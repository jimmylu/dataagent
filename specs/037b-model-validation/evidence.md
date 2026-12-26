# 验证记录

2026-12-15，基线 `ec527ca`。首次编译新增测试时，旧版缺少 `ModelInput` 和 `validate_model`，报 `E0432`。实现后 `cargo test --workspace --all-features --locked --test model --test analysis --test doris_execution_parity --no-fail-fast` 通过 34 项，忽略 1 项。后续在 `validated_model_reuse` 增加实际来源计数断言，随 `python3 scripts/check.py` 执行。见[共同门禁](../037f-compile-baseline/evidence.md)。

- H3721 用 `derived_measures.json` 的前向引用在没有消费查询的输入上绑定。依次编译三列查询、非法查询和单列查询，两次合法计划分别与旧入口比较。响应生成后检查两个计划中的 `SchemaOnlySource`，扫描次数均为零。
- H3722 未被消费的 `SUM(missing)` 在定义阶段拒绝。再引入非法列类型时优先返回 catalog 错误，非法 profile 又先于 catalog。旧入口在空查询下保留相同定义错误路径。

只验证进程内复用。`ValidatedModel` 借用不可变 catalog，未持久化计划、绑定 provider、发布模型或添加 HTTP 路由。
