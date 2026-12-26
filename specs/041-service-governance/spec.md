# 041 权限、审计与服务治理

按 [M7 D5](../../docs/plans/2026-12-15-m7-asset-governance-design/README.md) 保留单进程、一个受管工作区和来源。其他工作区可使用自己的目录。同一目录库仅允许一个受管进程。离线入口、独立查询和格式 2 的纯目录不变。停服备份后对已初始化 040 的库执行 `crates/metric-catalog/governance.sql` 升至格式 3，旧程序拒绝启动。格式 3 仅允许受管模式。

格式 3 的每个身份须提供 `access` 对象。`models` 是允许的模型名称数组，`discover` 允许列举，`read` 允许读取定义和血缘，默认均为空或关闭。写和变更检查需 read 和 write。权限覆盖重放和依赖。`managed` 增加独立的 `cancel_others,revoke,audit,recover`，原有四项不变。执行无需读取定义。工作区、模型和来源同时匹配才可执行。绑定配置可指定 `quota` 为 1 或 2，默认 2。已知身份的失败只记录动作与类别。

| 相对 `/v1/assets` 的请求 | CLI | 结果 |
|---|---|---|
| GET `/queries/{id}` | `metric model status <id>` | 200 本人查询的固定版本、状态，无行值 |
| DELETE `/queries/{id}` | `metric model cancel <id>` | 202 已接收，终态或离线任务 409。本人需执行权，代取消额外要求 cancel_others |
| POST `/models/{name}/revoke` | `metric model revoke <name> --request …` | `{"publication":1,"reason":"incident"}` 永久停用该发布，202 并通知在途任务。不能再历史执行或回滚至该发布 |
| GET `/audit` | `metric audit list` | 200 按时间倒序最近 100 个本工作区脱敏事件 `events` 和当前容量、阻断与失败计数 |
| POST `/queries/{id}/recover` | `metric model recover <id> --request …` | `{"reason":"verified_stopped"}`，人工核实后仅允许标记本次启动已发现的待核查任务，200 |

原因使用固定代码。UUID 与 040 一致。状态包含 `admitted,running,cancelling,success,failed,cancelled,pending_review,reviewed`。未授权的他人任务与跨工作区任务均返回 404。取消胜出时查询返回 409 `CANCELLED`，未确认时 502，终态写入失败时 503。旧任务不重放，不根据会话号发取消。阻断后必须重启，并由 recover 身份逐项核查，缺少该身份时拒绝带未决任务启动。身份策略更新须重启。

不涉及 DDL 产品命令、共享账号多租户执行、跨引擎或新的 SQL 许可。

## 验收

- H4101 CLI 命令可达，非法 ID 和输入保持脱敏。
- H4102 工作区同名资产隔离，模型、定义、来源和动作按身份过滤，审计失败回滚变更，拒绝记录不含正文。
- H4103 真实库存查询验证状态、代取消、撤销竞争、阻断和人工恢复，禁止自动重放。
- H4104 慢连接、断连、超配额、进程中断及未确认任务不提前归还容量，控制面可响应。
- H4105 非法模型授权配置拒绝启动。未声明的定义读取和治理动作缺省拒绝。
