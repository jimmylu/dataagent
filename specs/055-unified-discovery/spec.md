# 055 统一目录发现

受管格式 5 上开放只读目录。所有端点按 Bearer 身份限制在部署工作区和 `local.default`。不扫描 Doris，不授予引用、执行或定义读取权，不改变 `\d`、发布和业务 SQL。关联 [ADR-003](../../docs/decisions/003-catalog-access.md)。

## 授权

`access.objects` 默认空数组。每项包含规范小写 `id`（对象 UUID），以及默认关闭的 `discover`、`describe`、`history`。前两项分别控制枚举和精确描述，可独立授予。`history` 扩大可见版本到草稿和历史，不单独授予任何动作。原 `access.models`、`sources`、`managed.register` 均不隐含新权限。

表默认可见最新登记版本。模型默认只见当前未撤销且部署绑定匹配的发布，禁止回退到旧发布。历史授权默认显示最新保存版本，允许显式选版本。退役对象不可见。描述仅含公开字段元数据，不含定义、查询、依赖、凭据和物理路径。

## 接口

| HTTP GET | 输出 |
|---|---|
| `/v1/catalog/catalogs`、`/v1/catalog/schemas?catalog=local` | `catalogs` 或 `schemas` 字符串数组，仅显示存在可枚举对象的范围 |
| `/v1/catalog/objects` | `objects` 数组与 `next_cursor`，末页为 null。可选 `catalog`、`schema`、`kind`（`TABLE` 或 `METRIC_VIEW`）、`name`（精确本地名）、`limit`（1 到 100，默认 100）、`cursor` |
| `/v1/catalog/objects/{target}` | `target` 为 UUID、短名或三段全名，可选正整数 `version`。直接查找，无需枚举 |

摘要含 `object_id`、`name`（全名）、`kind`、`version`、`status`（`registered`、`published`、`draft` 或 `historical`）。详情增加 `fields`，按角色和位置返回 `role`、`ordinal`、`name`、`type` 和 `nullable`。200 返回 JSON。参数或游标错误 400，无枚举权 403，不可见对象、版本、工作区及未启用格式 404。禁止总数和隐藏对象提示。

SDK 和 CLI 共享接口。控制台和 `-c/-f` 接受 `SHOW CATALOGS`、`SHOW SCHEMAS [IN local]`、`SHOW OBJECTS|TABLES|METRIC VIEWS [IN local.default] [LIMIT n] [AFTER 游标]`、`DESCRIBE 目标 [VERSION n]`。不生成查询编号，不覆盖上次查询状态。

## 验收

- H5501 拒绝非法、重复授权，历史权限不能单独生效。
- H5502 真实 PostgreSQL 跨类型分页，防止游标篡改、跨身份与跨过滤复用。精确描述独立授权，未授权、撤权和跨工作区不泄露。
- H5503 有效发布、草稿、固定历史版本与撤销可见性符合合同，旧发现权限不变。
- H5504 伪终端与批处理读取同一目录 API，命令不进入业务 SQL，表格安全转义。
