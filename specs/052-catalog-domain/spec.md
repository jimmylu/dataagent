# 052 统一目录领域模型

状态为 `implemented`，见[验收记录](evidence.md)。落实 [M9](../../docs/plans/2026-12-16-m9-unified-catalog/README.md) 的 [ADR-001](../../docs/decisions/001-catalog-identity.md) 领域规则。首期为 `metric-catalog` 的 Rust 调用方提供可测试的纯领域合同。

## 输入与输出

`metric_catalog::domain` 接收已经按 SQL 语法折叠或经调用方规范化的名称段，不解析 SQL 字符串。名称和 UUID 使用不同的键。`Namespace` 从工作区构造，`resolve` 接受一到三段，返回包含工作区的 `ObjectName`。每段沿用 `valid_name`，上限 63 字节，拒绝大写、点、空段、非法字符及隐式截断。工作区只能由受信调用方提供，名称段不能覆盖它。

`ObjectIndex` 在单批资产中检验名称和 ID 唯一性。`CatalogObject` 固定身份、种类和名称，构造正整数版本，字段按对象版本、角色和从零开始的位置定位。字段位置只表示身份，不推断字段是否存在。错误沿用目录的 `Invalid`、`Conflict`、`NotFound`。

## 验收

- H5201 完整三段不依赖上下文，两段需要当前 Catalog，一段还需要当前 Schema。切换 Catalog 清除 Schema，非法切换保留状态。不同会话互不影响，缺少上下文返回 `Invalid`。
- H5202 所有标识符严格共用既有规则。63 字节、下划线和数字后缀合法。拒绝空、超长、大小写混合、非 ASCII、嵌入点、零段及四段。
- H5203 同工作区同全名跨类型、同工作区同 UUID 换名均返回 `Conflict` 且不污染索引。跨工作区、跨 Schema 同名可用。按完整名称和预期种类解析，未找到或类别不符返回 `NotFound`。
- H5204 拒绝空 UUID 和非正版本。不同工作区、版本、角色或序号的字段身份不同。物理表只接受列，指标模型只接受维度和度量。
- H5205 旧登记查询和临时 SQL 均从服务端身份取得工作区，固定 `local.default`。旧登记请求传限定名返回 `Invalid`，限定 SQL 返回 `InvalidSql`，未引用大写 SQL 标识符仍由编译器折叠。准入在访问存储前拒绝跨工作区复用查询。

## 边界

只做内存校验和旧查询名称适配。索引不提供持久注册、权限判断、退役或并发写入。053 负责数据库约束和迁移，055 负责发现，056 再开放多段 SQL 与会话操作。不改变数据库格式、HTTP、CLI、编译语义或 Doris 执行许可。
