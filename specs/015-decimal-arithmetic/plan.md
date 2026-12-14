# 015 实施设计

1. 在 `sql_source` 用 `payments` 再现缺失行为，增加 CLI 夹具与 Doris 差分测试。
2. `sql/row` 保留受检整数路径，按操作数绑定行类型。扩为 Decimal256 计算，每步严格回转 Decimal128，复用原有聚合与组合。
3. `backend/requirements/expression.rs` 从有类型的宽运算识别行级加减乘。生成器保留精确参数和逐步范围。测试驱动按十进制文本绑定。
4. `cargo test --workspace --all-features --locked`、显式本机 Doris 差分、`python3 scripts/check.py`。保留实际结果和未验证项。
