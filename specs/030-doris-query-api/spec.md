# 030 Doris 查询 API 与执行控制

状态为 `implemented`，见[本机验收记录](evidence.md)和[实际响应](results.jsonl)。

[031](../031-doris-business-e2e/spec.md) 在同一路由下增加可选的业务模型绑定及空闲连接复用。默认 `items` 仍沿用下述三个计划和每次新建连接的行为。

`metric serve` 默认只提供原有编译和探活接口。显式 `--enable-query` 要求回环监听、[029 部署配置](../029-doris-query-cli/spec.md)和独立的 `METRIC_QUERY_TOKEN`（32 至 128 位 ASCII 字母或数字，部署方随机生成）。单个 Bearer 身份仅可访问 `local`，仅可取消该身份在本进程提交的活动任务。配置错误拒绝启动。`/readyz` 继续只证明离线编译可用。

`POST /v1/query/local/{id}` 和同路径 `DELETE` 要求唯一的 `Authorization: Bearer <token>`。每次 POST 由调用方生成新的规范小写 UUID v4，便于请求未返回时取消。POST 采用 `application/json`，正文沿用 [001 编译请求](../001-semantic-compile/spec.md) 和 256 KiB 上限。只执行 [028 许可](../028-doris-execution-policy/spec.md) 的三个计划。成功 200 与 029 共用 `query_id`、`schema`、`rows`。错误只含 `query_id`（身份、来源或标识无效时为 null）和 `error.code/stage`。

身份错误 401，数据源越权 403，标识或输入非法 400，过大 413，媒体类型错误 415，策略或语义拒绝 422。收齐请求后登记，活动标识重复 409，独立的两个执行名额用尽 503。DELETE 对未知或已结束任务返回 404，对活动任务返回 202，表示收到取消请求。核实终止后原 POST 返回 409 `CANCELLED`。连接、结果和预算错误 502，内部错误 500。行数与单元格字节按 027 核算，任何失败均无部分结果。

`timeout_secs` 同时限制 HTTP 收取正文至完成整批编码的时间，超时返回 504 `TIMEOUT`。超时和断连触发后台清理，504 不证明后端已结束。工作线程与控制操作结束前保留名额。仅使用专用只读账号检查和终止本次连接。无法核实取消时报告 `CANCEL_UNCONFIRMED` 并阻止新查询，需运维核查后重启。无多租户、公开网络、持久任务、连接池、任意 SQL 或新计划。

- H3001 默认无路由，拒绝不安全的启动配置、错误身份和未授权来源。输入预算、策略与脱敏错误符合合同。
- H3002 真实 HTTP 覆盖并发、重复标识、取消、断连、总时限、清理期间占位与恢复。
- H3003 独立慢探针在真实 Doris 核实同账号终止、目标消失与旁路连接可用。
- H3004 真实 HTTP 与 CLI 对照三个许可计划、行数和字节超限、失败后恢复。会话的 `sql_select_limit` 或 `default_order_by_limit` 限制行数时，在提交业务查询前拒绝，防止后端静默截断。
