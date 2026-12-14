# 实施与验证

1. 复跑 029 基线。先用真实 `metric serve` 子进程和 TCP 测试合同。以暂停握手的本机监听器控制任务时序，分离 HTTP 生命周期和真实 Doris 慢探针。
2. `metric-cli` 复用部署配置。`metric-api` 增加独立路由、鉴权、限时和活动表。阻塞线程拥有登记项，HTTP 未来被丢弃时触发取消。原编译预算和探活保持独立。
3. `metric-doris` 共用 `BoundReader`、错误分类、无损响应。一次独占连接绑定一次取消控制，同账号控制连接检查进程身份、执行 `KILL CONNECTION` 并复查 `SHOW PROCESSLIST`。禁止调用者传入后端 ID。控制失败时关闭查询准入。
4. 复用锁定的 UUID、Serde、Tokio 和 SHA-256。对照 [028 固定明细与自动 SQL](../028-doris-execution-policy/results.txt)，保留原改写和精确类型，无本地补偿或放宽数据损失。运行 Docker 专项与 `python3 scripts/check.py`。
