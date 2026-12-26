# 053 验收记录

2026-12-17，macOS x86_64，PostgreSQL 14.17。使用临时数据库和单独的服务进程，未连接现有业务库。

| 命令 | 结果 |
|---|---|
| `cargo test --locked -p metric-catalog --lib` | 052 基线通过 12 项 |
| `cargo test --workspace --locked --all-features --test catalog registry_upgrade -- --ignored` | 首次失败于缺少 `catalog_upgrade` 示例入口 |
| `cargo test --workspace --locked --all-features --test catalog registry -- --ignored` | 修复发布检查的歧义列，改用独立来源测试跨类型重名以避开编译器的自引用拒绝。最终 5 项通过 |
| `cargo test --workspace --locked --all-features --test catalog -- --include-ignored --skip managed:: --test-threads=1` | 19 项通过，排除 1 项需要 Docker 和真实 Doris 的测试 |
| `cargo test --workspace --locked --all-features --test catalog -- --ignored upgrade --test-threads=1` | 2 项通过。新增格式 5 的 `pg_dump`、`pg_restore` 实测，在空库恢复后重放创建请求并保存版本 2 |
| `python3 scripts/check.py` | 九阶段通过，59 份规格，Rust 测试 276 项通过、0 失败、27 项默认忽略。H5306 由默认测试覆盖。备份测试在门禁运行期间补充，另行执行上述专项 |
| `cargo fmt --all --check`、`python3.14 scripts/check_specs.py`、`git diff --check` | 最终复核通过 |

H5301、H5305 核对历史快照和校验和逐字不变、配置独有来源、重复运行、字段顺序、声明依赖和跨表绑定拒绝。H5302 用格式行更新前的异常模拟最后一步失败，检查格式 4 保留且新表不存在，随后重试成功。另测服务占锁、未结任务、冲突与校验失败。H5303 撤掉依赖写权限后核对成功事件和正文一起回滚，恢复权限后执行并发保存、重放和第二个来源版本登记。H5304 用临时库构造历史发布和回滚，走 CLI 核对撤销后执行拒绝、读取权限、任务状态及退役。

未运行真实 Doris、容器部署、生产规模迁移、断电恢复或 053 远端 CI。历史表合同只有编译器类型，未采集 Doris 原生类型。迁移工具报告错误类别，不逐条输出冲突清单。仅验证 `local.default` 兼容路径，无多命名空间授权。
