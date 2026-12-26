# 设计与验证

Registry 不依赖 HTTP 传输。使用受控句柄测试取消、重复登记、竞争与异常。工作线程负责完成，锁内只处理状态。保留既有 TCP 生命周期测试和独立控制线程。

基线 `ec527ca`。运行专项和 `python3 scripts/check.py`，实际结果和限制见 [evidence.md](evidence.md)。
