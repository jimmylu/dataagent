# 042 目录 DDL 与资产退役

遵循 [M7 D6](../../docs/plans/2026-12-15-m7-asset-governance-design/README.md)。在格式 3 受管库停服备份后执行 `crates/metric-catalog/upgrade-042.sql`，格式 4 仍使用 `--enable-catalog --enable-managed`。格式 2 纯目录保留原接口。禁止向 Doris 透传语句、物理删表、级联、复用退役名称和自动发布。

`POST /v1/assets/ddl` 和 `metric ddl --request <路径或-> [--key …]` 复用 038 回环认证和 256 KiB 预算。JSON 必须含 `statement`，只允许一条语句，可带一个尾分号。关键字忽略 ASCII 大小写，模型名沿用 038 单段小写规则。正文用 `$$` 或 `$tag$` 包裹，tag 使用同样的标识符规则，逐字保存换行和空白。语法错误返回 400 `INVALID_DDL` 和从 0 开始的 `offset` 字节位置，不回显正文。

| 语句 | 其余字段 | 结果 |
|---|---|---|
| `CREATE VIEW sales WITH METRICS LANGUAGE YAML AS $$…$$` | `expected_head:0`、`sources`、`queries` | 201 与 `model create` 相同 |
| `CREATE OR REPLACE VIEW sales WITH METRICS LANGUAGE YAML AS $$…$$` | 正 `expected_head`、`sources`、`queries` | 201 与 `model save` 相同，必须已有该版本 |
| `SHOW CREATE VIEW sales` | 正 `revision` | 200 返回 `statement`、`sources`、`queries`、`revision`、`retired`。取前三项加 `expected_head:0` 可在空目录重建 |
| `DROP VIEW sales` | 正 `expected_head` | 200 返回 `name,revision,retired`，只追加退役与审计记录 |

读写复用既有模型、来源、依赖和动作权限。写操作要求幂等键。退役另需 `managed.retire`，默认拒绝。旧基线、同名或键冲突返回 409。退役在工作区锁内暂停新准入，当前发布未明确撤销、其他未退役模型任一保存版本直接引用目标、任务未结束或未核查均返回 409 `RETIREMENT_BLOCKED`，`error.blockers` 仅列出 `publication,dependency,query` 中命中的类别。失败释放锁，原模型保持可用。退役后隐藏列表项，拒绝新增版本、检查、发布、回滚、执行和新增依赖。历史读取、血缘、审计以及原成功请求的授权重放保留。

## 验收

- H4201 解析与生成保留 UTF-8、换行、分号和美元标签，拒绝物理 SQL、额外语句及不闭合正文。
- H4202 CLI 命令、参数与错误脱敏。
- H4203 临时 PostgreSQL 和双入口验证写入与重建等价、越权、同名、依赖、退役竞争、历史及审计。变更检查排除已退役的下游，历史血缘保留。
- H4204 验证未撤销发布、在途任务保护及退役后的执行拒绝。
- H4205 用格式 3 备份恢复到副本，演练中断、重试、版本隔离与原始快照复验。
