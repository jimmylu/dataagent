# 设计与验证

从定义绑定中移除查询输入，已校验模型保存绑定结果及不可变 catalog 引用。所有规划入口复用校验和来源构造。测试无查询校验、前向引用、未选错误、catalog 漂移及重复调用。

基线 `ec527ca`。运行专项和 `python3 scripts/check.py`，实际结果和限制见 [evidence.md](evidence.md)。
