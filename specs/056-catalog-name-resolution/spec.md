# 056 会话命名空间与限定名查询

落实 ADR-001。工作区始终来自 Bearer 身份。旧 `POST /v1/assets/sql/{id}` 只接受单段模型名与原正文。新增 `POST /v2/assets/sql/{id}`，正文为 `{"sql":"SELECT region FROM inventory.metrics","namespace":{"catalog":"local","schema":"default"}}`。`namespace` 必填，内部可省略默认值。`x` 需要两个默认值，`s.x` 需要 Catalog，`c.s.x` 独立解析。缺少上下文或 SQL 非法返回 400，未知、未授权或类型不符返回 404。查询 ID、响应、状态、取消及执行策略沿用旧合同，响应 model 仍是已发布模型的存储名。

格式 5 原对象在 `local.default`。可选安装 `namespaces.sql`，管理员在其他命名空间将业务名映射到已注册 UUID。业务名在同一 Schema 内跨类型唯一。不同 Schema 可挂接不同对象，版本、发布、退役、授权和审计按各自原身份隔离。注册、保存、发布仍用已有存储名和固定来源版本，不开放别名写入 API。格式 4 仅支持默认上下文的短名查询。

`SHOW CATALOGS`、`SHOW SCHEMAS [IN c]`、`SHOW OBJECTS|TABLES|METRIC VIEWS [IN c.s]` 与 `DESCRIBE` 可访问获授权的命名空间。游标绑定命名空间。SDK 和 CLI 初始 `local.default`。`USE CATALOG c` 清空 Schema，`USE SCHEMA s` 使用当前 Catalog。通过对应的可见列表验证，失败不改变状态。每次 SQL 显式传上下文。批处理一次一条，不跨进程保存默认值。执行全名不要求枚举权。`\d` 和 `\run` 保持原范围。

- H5601 编译器从受限 SELECT 的 AST 提取一到三段名称，保留列作用域和字面量，拒绝多语句、JOIN、四段名和非法标识符。旧解析不扩权。
- H5602 临时 PostgreSQL 验证同名模型分属两个 UUID，发现、详情、分页和准入按完整名称隔离，旧授权不可越权。保存固定来源后使用返回快照离线重编译。
- H5603 控制台验证切换、失败保留、重连与批处理隔离、完整请求正文，旧查询状态保持。
- H5604 格式 5 的模型创建、保存和检查支持 `sources` 中的 `{"id":"表 UUID","version":1,"relation":"prod.east.fact"}`。`relation` 是可省略的三段名，默认使用原登记短名。要求 `access.objects` 为该 UUID 显式授予 `reference`，与 `describe` 和 `discover` 独立。禁止引用无权限、版本不符、名称与身份不符、含不支持类型或附带 `upstream` 的表。快照只固化原 YAML、来源引用、编译列合同和登记查询，依赖按 UUID 与版本落库。未绑定表只允许保存，不获得发布或执行权。
