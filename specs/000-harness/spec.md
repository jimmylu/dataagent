# 000 工程harness

范围：Rust workspace、API/CLI传输骨架、规格/测试映射、CI与项目agent指引。非目标：查询编译、YAML、模型管理、UI、数据库执行。

- H001：GET /healthz返回200与JSON status=ok。
- H002：未配置计算引擎时GET /readyz返回503。
- H003：未实现POST /v1/compile返回404，不能伪造编译成功。
- H004：CLI --version不依赖服务，返回metric版本。
- H005：CLI serve的非法绑定地址退出2。
- H006：单命令检查覆盖fmt/clippy/test/doc及规格映射，失败非零退出；CI调用同一入口。

约束：只API/CLI；不写全局权限配置；不推送、不发布；参考源码不纳入工程。
