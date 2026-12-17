# 054 Doris 元数据注册

数据维护者通过 `metric catalog register --request <文件或-> --key <键>` 调用 SDK `CatalogRequest::Register`，向受管服务 `POST /v1/catalog/tables` 发送 Bearer、JSON 和 `Idempotency-Key`。键沿用模型写入限制。首次登记用版本 0，刷新用最近返回的版本。

```json
{"name":["local","default","sales"],"connection":"warehouse","path":["internal","readonly_lab","sale_detail"],"expected_version":0}
```

服务端只接受这四项。各段遵守目录小写标识符规则。仅格式 5 加装采集扩展的受管工作区可启用，部署指定一个连接别名和精确物理路径集合，身份显式授予 `managed.register`。不接受地址、凭据或 SQL。注册权限覆盖配置清单，不授予建模、绑定或查询权。统一浏览与详情留给 055。

成功返回 HTTP 200 JSON，含 `object_id`、`version`、`observed_at`、`status`（`unbound`）和 `contract`。合同包含逻辑名、连接、路径、数据库及表 ID、表模型和按原序排列的 `columns`。列保留名称、原生类型、键、可空性、精度和小数位。无法映射的类型标为 `unsupported`。时间不参与版本摘要。

- H5401 CLI 支持请求文件和标准输入，缺失必填参数时报错。
- H5402 保守映射 Doris 类型，保留未知类型，拒绝非法路径。
- H5403 无权限、跨工作区、越界路径在访问 Doris 前拒绝。非法正文 400，未授权 403，跨工作区 404。
- H5404 真实只读账号登记无绑定表。重复请求精确回放，异参、身份漂移、名称和预期版本冲突返回 409。合同相同只追加观测，变更生成新版本，并发只有一个提交新版本。审计失败整笔回滚。
