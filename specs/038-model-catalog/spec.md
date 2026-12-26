# 038 模型目录与不可变版本

状态为 `implemented`，见[本机验收记录](evidence.md)和[配置示例](../../docs/guides/catalog.md#模型目录与受管发布)。

按 [M7 设计](../../docs/plans/2026-12-15-m7-asset-governance-design/README.md) 交付工作区级模型目录。保存整个视图和逻辑来源快照，支持无查询校验及登记查询的离线重编译。无发布、物理绑定、DDL、依赖图或执行授权。现有离线接口、就绪检查与 Doris 模式保持原合同。

## 部署与调用

显式在独立的本机 PostgreSQL 库运行 `crates/metric-catalog/schema.sql`。服务身份只需要表 SELECT、INSERT 和 schema USAGE。`metric serve --enable-catalog` 仅允许回环，不与 `--enable-query` 共用。`METRIC_CATALOG_CONFIG` 为部署 JSON，`METRIC_CATALOG_PASSWORD` 独立提供本机数据库密码。服务固定连接 127.0.0.1，启动检查格式版本和数据库可用性，不自动初始化或修改旧库。

`database` 指定 `port,user,dbname`。`sources` 每项指定 `workspace,id,version,table`，table 沿用 001 单表合同。同一工作区同一来源版本只能对应一份表结构，部署更新需增加版本。`identities` 每项指定 `workspace,actor,token,write,sources`。token 唯一，32—128 位随机 ASCII 字母数字，sources 是可用来源 ID 数组。工作区内所有身份可发现模型名称，读取正文须有全部来源权限，写入另需 write。禁止用户提供工作区、作者、物理表绑定、凭据或表结构。

HTTP 前缀 `/v1/assets`，唯一 `Authorization: Bearer <token>`。CLI `metric model` 仅用 `METRIC_CATALOG_ADDR`（回环 SocketAddr）和 `METRIC_CATALOG_TOKEN` 调用同一服务。写请求 JSON 由 `--request <路径|->` 提供，`--key` 映射到 `Idempotency-Key`（1—64 位 ASCII 字母数字、下划线或连字符）。

| HTTP | CLI 子命令 | 合同 |
|---|---|---|
| POST /models | `create --request … --key …` | `expected_head` 必须为 0，首次成功产生版本 1 |
| POST /models/{name}/revisions | `save <name> --request … --key …` | 正整数 `expected_head` 必须等于当前版本，名称须一致 |
| GET /models/{name}/revisions/{revision} | `show <name> <revision>` | 按版本读取，校验完整性并离线重编译 |
| GET /models?after={name} | `list [--after <name>]` | 按名称升序，排除游标本身，最多 100 项 `models`（name、head_revision），用最后一项继续 |

写请求示例，允许 `queries` 为空数组。

```json
{
  "name": "sales_metrics",
  "expected_head": 0,
  "definition": "version: 0.1\nsource: sales\nmeasures: [{name: revenue, expr: SUM(amount)}]\n",
  "sources": [{"id": "sales", "version": 1}],
  "queries": [{"name":"total","sql":"SELECT MEASURE(revenue) AS total FROM sales_metrics"}]
}
```

请求与重建的每个编译输入各限 256 KiB，定义 64 KiB，单条 SQL 16 KiB，最多 16 条登记查询和 16 个来源，名称使用 001 单段标识符。所有来源必须恰好覆盖绑定的底表，同表多次引用只登记一次。禁止未知字段、重复名称与未授权来源。

写成功 201，读取 200。版本返回 `revision,created_at,snapshot`，快照包含格式及编译器标识、工作区、作者、方言、profile、视图、来源版本、有序 catalog、登记 SQL 与输出合同。父版本由 `revision - 1` 确定，首版无父。相同主体、工作区、操作与幂等键的相同请求重放返回原成功版本，不同内容返回 409。重复创建、并发旧基线写入也为 409。失败无部分写入。

追加前还须有父版本的全部来源权限。来源首次使用时与模型版本一起登记有序表合同，跨重启复用同一来源版本但改变表结构时新写入返回 409。历史读取使用持久快照，权限按当前身份复核。完整版本快照另限 256 KiB。

错误仅返回 `error.code`。400 输入、401 身份、403 无权、404 不可见或不存在、409 冲突、413 超大、415 媒体类型、422 模型或登记查询无效、503 存储异常或忙、504 超时。CLI 成功 stdout 单行 JSON，失败 stderr 单行 JSON，调用方错误退出 2，系统错误退出 1。

## 验收

- H3801 无查询保存、SQL 来源、空缺或多余绑定、登记查询与预算，复用零扫描编译器。
- H3802 身份、只读和来源权限，错误脱敏，非法配置拒绝启动。
- H3803 真实 CLI、HTTP、独立 PostgreSQL 覆盖创建、并发追加、重试、重启、工作区隔离、损坏与事务失败。
- H3804 默认服务无目录路由，目录拒绝非回环和旧查询模式混用。
