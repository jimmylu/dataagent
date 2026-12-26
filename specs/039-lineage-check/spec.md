# 039 血缘与变更检查

在 [038 目录](../038-model-catalog/spec.md) 上提供只读影响分析。沿用认证、工作区、输入预算及错误合同。040 发布前以最新保存版本为基线。无发布、跨模型计算、物理探测或执行。

`create`、`save`、`check` 允许每个来源额外提供 `"upstream":{"model":"sales","revision":1,"query":"daily"}`。上游必须在本工作区，输出与受信来源按位置逐列同名、同类型、同可空性。声明只表示外部合同。未声明时共享表不产生依赖。悬空、合同不符、自环、固定版本路径或各模型最新版成环拒绝。读取版本及重放也检查传递来源权限。

| HTTP 路径相对 `/v1/assets/models` | CLI 置于 `metric model` 后 | 200 结果 |
|---|---|---|
| GET `/{name}/revisions/{revision}/lineage` | `lineage <name> <revision>` | `name,revision,graph,upstream`，图含字段合同、关系实例及直接依赖，声明含来源与固定目标 |
| POST `/{name}/check` | `check <name> --request <文件或->` | 与 save 相同的正文，无需幂等键。返回基线、判定、变更、查询影响、下游依赖边和 `external_sql: "unknown"` |

检查要求写权限，`expected_head` 过期返回 409。字段或登记查询新增为 compatible。来源、过滤、表达式或 SQL 文本变化为 review。删除、改名、字段类别或合同变化、旧 SQL 或候选 SQL 编译失败为 breaking。下游按实际固定版本模拟升级，列合同不符为 breaking，其他下游影响保守列出。返回最高严重程度。无效模型仍返回 422，保存拒绝任何无效登记 SQL。读写均不自动迁移下游。无权查看完整路径返回 403，无部分报告。超预算返回 413，检查未完成。

`graph.tables` 按关系路径标识表，`graph.fields` 保存公开字段合同，`graph.dependencies` 的键指向直接输入集合。沿 `query/名称` 到 `output/别名`、`measure/名称`、`source/column/列名` 和 `table/表名/column/列名` 追踪值。`rows` 表示行集。JOIN 与 UNION 输入以 `left` 和 `right` 分开。`upstream` 每项包含来源 `id,version`、有序 `table` 和目标 `upstream`。下一跳取目标版本的 `query/查询名/output/同名列`。

`baseline` 是检查事务快照内的版本号。`changes` 按节点报告原因和严重程度。`affected_queries` 对每个受影响的原查询给出 `name,old_sql_valid,path`，路径为一条最短示例。`downstream` 保守列出所有直接引用该模型任意历史版本的声明及其传递消费者。`contract_matches` 对第一跳使用候选查询合同，其后使用原固定合同，不推断下游逻辑的业务等价性。单次跨版本遍历最多 128 条边、16 层，结果限 256 KiB。CLI 对完成的检查退出 0，包括 `breaking`，调用方须读取判定。

## 验收

- H3901 绑定来源区分重复 CTE、JOIN 键、过滤和 UNION 列位置，保留行集依赖。
- H3902 保留派生直接边、查询输出、分组、过滤、分析键和排序依赖。
- H3903 校验兼容新增、口径复核、精度和可空性、删除和旧 SQL 重编译，拒绝不合法声明。
- H3904 PostgreSQL 与 CLI/HTTP 验证只读报告、下游升级、并发环、权限、悬空引用、历史快照及重启。
