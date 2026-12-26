# 实施计划

1. 以 047b 原许可为基线。在 `metric-doris` 添加独立许可测试，在 CLI 的目录夹具添加失败场景。
2. `metric-catalog` 用工作区内的来源身份、来源版本及绑定号索引，启动时从已校验的 054 记录解析持久来源键。统一发布、回滚、发现、任务和恢复授权，保留数据库外键与原始指纹。
3. `metric-server` 只读取受保护的部署配置。`metric-api` 在部署阶段构建有界 reader 映射，按准入记录选择。`metric-doris` 检查计划和真实身份，复用现有参数绑定、取消通道、会话和结果预算。
4. 先做离线和临时库回归，再串行运行独立 Doris 夹具。输入为 `(bucket,qty)`，分组 `SELECT bucket, MEASURE(units) AS total, MEASURE(entries) AS n FROM sales_metrics GROUP BY bucket`。第一张表 `(1,2),(1,NULL),(1,3),(2,NULL)` 预期 `(1,5,2),(2,NULL,0)`，第二张表 `(1,19)` 预期 `(1,19,1)`。检查原生分组、COUNT、SUM 改写与拒绝路径。
5. 运行 `python3 scripts/check.py`，记录通过、失败与未执行项。运维手册说明审批、轮换和回退。模式演化留给 058。
