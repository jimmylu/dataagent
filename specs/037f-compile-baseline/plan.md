# 设计与验证

Python 标准库启动回环子进程，使用已构建的 Release 二进制和固定夹具。测试分位数与异常响应处理。分开比较原提交和当前版本，记录噪声和未测范围。Doris 真实负载与慢请求接收预算另行评估。

基线 `ec527ca`。运行专项和 `python3 scripts/check.py`，实际结果和限制见 [evidence.md](evidence.md)。
