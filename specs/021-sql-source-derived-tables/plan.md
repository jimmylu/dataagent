# 021 实施设计

1. 更新 002 来源合同和 013 改写说明。将 002 中已开放的两条拒绝样例转为执行正例，保留相邻非法形式。增加 CLI 请求和跨入口测试。
2. `sql_source.rs` 递归检查各层 SELECT 形状，再从物理表向外绑定。每个输入有独立列作用域。`definition.rs` 仅使用根输出。`lib.rs` 逐层构建 DataFrame，记录实际读取的 catalog 索引，按物理 schema 校验 provider。
3. `backend/emitter.rs` 按已绑定列位置消除纯投影，右输入谓词进入 ON，左输入谓词保留在 WHERE，按 SQL 出现顺序收集参数。复核现有能力报告和零扫描。见[决策](decision.md)。
4. `tests/parity` 复用 [014 items](../014-doris-execution-parity/plan.md) 和 [020 ad_events](../020-business-metric-parity/plan.md)。左侧保留 `cost >= 0`，右侧保留 `channel = 2 AND views >= 100`，按 bucket 与 region 关联。右侧仅余区域 2 的 1000 次展示。按 bucket 排序，LEFT 结果为 `(1,30,NULL) (2,5,1000) (NULL,-5,NULL)`，INNER 仅有第二行，关联后要求右值为空时保留第一和第三行。
5. 运行专项、固定 Docker 差分、`python3 scripts/check.py`，记录证据和未验证路径。沿用锁定依赖。
