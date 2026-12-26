# 设计与验证

先复现旧版重复日截断失败。只在期末校验中遍历连续日截断。固定粒度使用两个独立合法的门店 SUM 制造区域溢出。独立跨区仓库按两种键合并，验证同日多行、逆序与分片。使用 DataFusion 与临时 Doris 自动候选，保留旧用例。

基线 `ec527ca`。运行专项和 `python3 scripts/check.py`，实际结果和限制见 [evidence.md](evidence.md)。
