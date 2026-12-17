# 验证记录

在独立的 Doris 4.1.3 容器上用只有目标表 SELECT_PRIV 的 `metric_reader` 验证 `information_schema.metadata_name_ids` 可读取库和表 ID。`SHOW TABLETS` 和 `SHOW PROC` 权限不足，采集路径不依赖这些命令。

- `cargo test --locked -p metric-doris metadata_contract` 通过 1 项。覆盖保守类型映射和物理名校验。
- `cargo test --workspace --locked --all-features --test catalog register_ -- --include-ignored --test-threads=1` 通过 3 项。临时 PostgreSQL 从格式 4 升级后安装观测表，使用真实 CLI、HTTP 服务和独立 Doris 实例。核对无权请求、原生字段、事务回滚、重复观测、同版本并发、删表后回放和同名重建。多份任务并行时曾出现启动超时和请求超时，完成的一次运行用时 603.52 秒。该时间包含构建锁等待，不能作为性能数据。
- 未运行生产部署、容量测试或新表业务查询。注册表仍无执行绑定。未验证其他 Doris 版本、跨集群复制或外部 Catalog。
- `python3 scripts/check.py` 完整运行退出 0，九阶段通过。工作区 Rust 测试 278 通过、0 失败、29 默认跳过。进程分离、TLS、控制台检查分别通过 6、6、7 项。`git diff --check` 通过。

## 本地测试事故

重复启动多组验收和门禁造成构建锁争用。多个临时 Doris 同时运行期间，原实验容器 `metric-lab-doris` 因内存不足退出，Docker 显示 `OOMKilled=true`。终止重复任务并清理临时容器后，用 `docker start` 恢复原容器。复查容器为 `healthy`，`SHOW BACKENDS` 返回 `Alive=true`。没有验证中断时的业务请求和数据完整性。后续同一 Docker 主机一次只运行一组 Doris 验收。
