# 047a 任务

- [x] T1 复盘 047 实际操作，写产品稿、合同与失败场景。运行 `python3.14 scripts/check_specs.py`。
- [x] T2 建立伪终端、SDK 假服务、编译器和受管测试，在旧程序上确认对应缺口。`python3.14 scripts/check_console.py` 和编译器 `single_model_select`。
- [x] T3 完成服务端会话、可见发布和权限矩阵。用 `temporary_sql_access` 验证权限组合，用 Compose 的 `published_access` 验证真实发布。
- [x] T4 实现临时 SQL 目标解析、发布绑定、执行和治理。用 `sql_publication_race` 验证竞态，用 Compose 的 `managed_sql_governance` 验证许可拒绝、终态和撤销。
- [x] T5 接入 SDK、配置与批处理。`cargo test --workspace --all-features --locked`，`python3.14 scripts/check_split.py target/debug -v`。
- [x] T6 完成交互、显示、取消与退出。`python3.14 scripts/check_console.py` 核对真实 PTY 和输出流。
- [x] T7 将独立客户端接入隔离 Compose，按产品稿试用并更新手册。运行 `python3.14 scripts/check_compose.py target/x86_64-unknown-linux-gnu/release -v` 和 `python3 scripts/check.py`，记录结果与限制。
- [x] T8 修复交互输入期间空闲连接关闭导致的查询失败。用 `python3.14 scripts/check_console.py Console.test_idle_disconnect -v` 验证断连和不重放，在本机 mTLS 环境复查。

全部验收映射已指向实际测试。真实库和临时 PostgreSQL 测试单独运行。
