# 040 发布、回滚与固定版本查询

在 039 格式 2 的库运行 `crates/metric-catalog/managed.sql`，启动 `metric serve --enable-catalog --enable-managed`。仅允许回环。旧目录启动、离线编译、独立查询保持原合同。调用沿用 038 身份和来源授权。身份可额外配置 `managed` 对象，`publish,rollback,execute,historical` 分别授权，缺省均拒绝。完整治理、状态、主动取消和运维解阻留给 041。

`METRIC_MANAGED_CONFIG` 指定一个工作区 `workspace`、逻辑来源 `source`、`source_version` 与 `bindings` 数组。每项提供正整数 `version` 和 029 的 `reader` 配置，密码独立使用 `METRIC_DORIS_PASSWORD`。最高版本用于新发布。保留旧版本才能回滚或历史执行。固定工作区、来源版本、绑定号、策略和非敏感配置指纹。拒绝同号漂移。数据只从已配置的本机 Doris 读取。

| `/v1/assets` 下的 HTTP | `metric model` 子命令 | JSON |
|---|---|---|
| POST `/models/{name}/publications` | `publish <name> --request … --key …` | `revision,expected_publication,expected_binding_version`，首发期望 0。口径变化另需 `reviewed:true` |
| POST `/models/{name}/rollback` | `rollback <name> --request … --key …` | `publication,expected_publication,reason`，原因用 038 标识符代码，仅可恢复本模型较早成功发布的组合 |
| GET `/models/{name}/publications` | `history <name>` | 按发布号降序最近 100 条 `publications`，需发布或回滚权限 |
| POST `/queries/{id}` | `query --request … [--id …]` | `model,query_name` 和可选正整数 `publication`，规范小写 UUID v4，CLI 缺省生成 |

发布和回滚均先复验版本、上游权限、登记查询、内置完整许可、明细保真、实时构建、会话、表模型和有序列。禁止预检提交业务查询。普通发布按当前发布比较，禁止破坏性变更、空查询和用旧版本绕过回滚。回滚追加新发布，记录目标、原因及失去的查询，撤下的当前发布不能再接受历史请求。在途请求继续用已固定组合。发布成功 201，记录发布号、版本、绑定号、主体、时间和复核信息。相同身份与操作的同键同文重放原发布。指针、键冲突均 409。

执行仅接受已登记名称。准入时确定发布号，历史执行另需 `historical`。成功 200，`query_id,model,query_name,publication,revision,binding_version,schema,rows`，沿用 029 无损编码。登记与终态写入 PostgreSQL，重复 ID 返回 409，无重放。失败无部分行。沿用 038 错误，增加 422 策略/变更拒绝、502 后端失败和 504 超时。读取器行数或字节超限返回 413 `RESOURCE_LIMIT`（H4004），查询成功响应体超过 256 KiB 也返回 413 `RESOURCE_LIMIT`，不属于后端失败；502 仍用于连接、会话和结果校验等真正的后端失败。执行断连触发取消，未核实终止或终态存储失败阻断后续准入。

受管路径保留目录 10 秒总时限和 256 KiB 输入限制，查询成功响应另限 256 KiB。预检并发 2，执行并发 2，控制和终态写入完成前保留执行名额。错误只返回目录 `error.code`。`BINDING_MISMATCH` 表示缺失或漂移，`BREAKING_CHANGE` 拒绝普通发布，`REVIEW_REQUIRED` 需要复核，`POLICY_BLOCKED` 表示计划或物理合同不获许可。权限信息只读部署配置，线上撤权和按查询 ID 读取状态留给 041。

库初始化、配置和命令见[部署示例](../../docs/guides/catalog.md#发布与固定版本查询)。运行证据见[本机验收](evidence.md)。

## 验收

- H4001 受管模式与命令显式启用，拒绝缺配置、越权、未知请求字段和空许可。
- H4002 全部计划先离线核准，再校验物理元数据。未许可日期、明细损失在连接前拒绝。
- H4003 临时 PostgreSQL、Doris、CLI 和 HTTP 运行库存首发、竞争追加、重试、固定查询、回滚、历史拒绝、绑定漂移及物理漂移。失败不改变当前发布。
- H4004 受管路径读取器行数或字节超限返回 413 `RESOURCE_LIMIT`，不再归为 502 `BACKEND_FAILED`；成功响应体超过 256 KiB 同样返回 413 `RESOURCE_LIMIT`。其他错误映射不变，真正的后端失败仍返回 502。独立查询路径的 502 `ROW_LIMIT` / `BYTE_LIMIT`（CLI 退出 1）不变，见 [030](../030-doris-query-api/spec.md)。
