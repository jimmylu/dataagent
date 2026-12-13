# 013 实施计划

1. 在 `metric-compiler/tests/doris_sql_emitter.rs` 用 CLI 请求构造验收，先记录缺失接口的失败。复用 [012 的输入和人工预期](../012-backend-capabilities/plan.md)。
2. 编译完成后保留 catalog 全名。`backend` 先调用 012。按绑定列索引处理来源、别名、JOIN 和过滤。仅允许已识别的计划形状。值通过类型化参数传递，LIMIT 使用已检查的整数。
3. `backend/emitter` 先投影组键和聚合输入，再按内部列聚合，最后投影公开名称、排序和截断。复用 012 类型化表达式识别，拒绝无映射分支。
4. 核对参数顺序、生成文本、报告、零扫描与原入口。运行专项、`python3 scripts/check.py`，保留实际命令和局限。014 再对同一组数据执行差分。
