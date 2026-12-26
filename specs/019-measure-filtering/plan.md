# 019 实施计划

1. 更新消费查询合同，新增 CLI 夹具、内存执行、拒绝用例、能力报告和差分测试。记录原有位置检查拒绝合法 HAVING 的失败。
2. `query.rs` 共享 SELECT 和 HAVING 的 MEASURE 名称检查，`sql.rs` 复用谓词与精确字面量绑定，仅替换操作数解析。`sql_source.rs` 保持来源白名单。无新依赖。
3. `lib.rs` 用同一聚合注册表处理输出和谓词。聚合之后、公开投影之前增加 Filter。`backend/requirements` 将 Filter 及其上的投影识别为 PostAggregate，过滤依赖影响所有输出。
4. `backend/emitter` 在聚合子查询外用 WHERE 渲染谓词，参数依次为投影、聚合输入、明细过滤、聚合后过滤。验证数据损失阻断和无扫描。生产执行、原生 HAVING 直通和本地补偿均不开放。
5. 复用 016 内存数据，类别 1、2 的百分比分别为 33.33、71.43，类别 3、4 为 NULL。复用 014 明细与 018 派生定义，类别 1 的利润为 2.006，百分比 39.98，类别 2 和 NULL 的百分比均为 NULL。验证全局空集 COUNT 为 0、SUM 为 NULL，过滤中引用 `too_many` 触发溢出。运行严格 Docker 差分和 `python3 scripts/check.py`。
