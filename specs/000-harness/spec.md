# 000 工程harness

范围：Rust workspace、API/CLI传输骨架、规格/测试映射、CI与项目agent指引。非目标：查询编译、YAML、模型管理、UI、数据库执行。

- H001：GET /healthz返回200与JSON status=ok。
- H002：001 T5接入后，GET /readyz在本地编译器初始化成功后返回200，仅声明compile能力。原未配置时的503见历史证据。
- H003：001 T5接入后，POST /v1/compile对无效JSON返回400与结构化错误。原未实现时的404见历史证据。
- H004：CLI --version不依赖服务，返回metric版本。
- H005：CLI serve的非法绑定地址退出2。
- H006：单命令检查覆盖fmt/clippy/test/doc及规格映射，失败非零退出；CI调用同一入口。
- H007 在 GitHub Actions 的共享门禁内关闭 Cargo 增量编译及 dev/test 调试信息，保留本地配置和全部检查。日志记录工作区剩余磁盘，失败时保留原始退出码。

约束：只API/CLI；不写全局权限配置；不推送、不发布；参考源码不纳入工程。
