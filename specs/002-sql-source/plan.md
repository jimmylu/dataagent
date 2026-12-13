# 002 实施计划

按[来源 SQL 子集](spec.md)先用单表验证投影边界，再接入一次关联。这样可以独立定位名称绑定、行数变化和外连接可空性问题。限定两表让每个来源都有明确的请求内 schema 和可计数的生产 provider，不要求先提供远端连接、目录服务或查询执行接口。

## 产品选择

- 选择只读 SELECT、列投影和过滤，加一次 INNER 或 LEFT 等值 JOIN。单表覆盖已有 SQL 包装的来源，两表覆盖通过客户维度统计订单的用途。允许重复键产生多行，业务粒度由定义作者负责。
- 复用既有 PG 语义 profile。能力标识按成功编译的来源区分，旧请求的结果保持原值。调用方若对 `capability_set` 使用枚举，需要在使用 SQL 来源时识别新值。
- 维持 001 的公开错误码。来源内部的歧义归为 `INVALID_DEFINITION`，错误路径定位整个 source 标量，不引入 SQL 字符偏移。预算内对每个被引用表做整表校验。

## 模块与依赖

沿用 Rust 1.98.1、锁文件中的 DataFusion 55.2.0、Arrow 59.3.2、sqlparser 0.62.0 和 yaml-rust2。未增加依赖或 feature。001 的[传递依赖停维记录](../001-semantic-compile/dependencies.md)继续单独跟踪。

| 模块 | 实现职责 |
|---|---|
| `crates/metric-compiler/src/sql.rs` | `parse_source` 优先识别完整表名，否则用 PG 方言解析整条 SQL。检查字节数、词法嵌套与 AST 深度，复用谓词绑定器。 |
| `crates/metric-compiler/src/definition.rs` | `bind_table` 按全名匹配并校验每张物理表。定义层只访问表名来源的列或 SQL 来源的投影列。 |
| `crates/metric-compiler/src/sql_source.rs` | 检查 SELECT、FROM、JOIN、WHERE 和投影的白名单。绑定输入、限定名、连接键、谓词和投影。`BoundSelect::apply` 在连接后过滤、投影并核对 schema。 |
| `crates/metric-compiler/src/lib.rs`、`source.rs` | `source_frame` 逐表校验 provider，创建 DataFrame 并构造连接。`build` 继续应用定义和消费过滤、聚合及输出。生产入口为每张表创建独立的 `SchemaOnlySource`，记录并拒绝扫描。 |
| `crates/metric-compiler/src/contract.rs`、`lib.rs` | `CompiledQuery` 保存按来源选择的能力标识，`response()` 将其写入响应。DTO、路由、CLI 参数及 `/readyz` 不变。 |
| `crates/metric-compiler/tests/sql_source.rs`、`semantic_compile.rs` | 覆盖实际计划、错误三元组、资源边界和 001 回归。通过测试 provider 注入内存行，逐列验证类型与可空性。 |
| `crates/metric-cli/tests/compile.rs`、`fixtures/` | 复用 `compile_both` 对照 Router 与 CLI 子进程。补成功与拒绝夹具、分文件输入和本机冒烟记录。 |

## 关键实现约束

1. 先验证所有 AST 节点，再绑定请求内关系。任何合法但未支持的语法都返回明确错误。不得将来源文本拼入消费 SQL，或用默认会话目录、文件路径和网络解析缺失的表。
2. 对照 catalog 的真实索引构造输入，不依赖 catalog 排列顺序。生产为每个输入建立独立的 `SchemaOnlySource`。测试按同一索引注入 provider，检查物理 schema，不能用预先连好的内存表替代两张表。
3. 保留 `compile`、`compile_with_source` 签名。后者对单表来源继续校验物理 schema。新增 `compile_with_sources`，按[库接口合同](spec.md)借用以 catalog 索引为键的 provider 映射。先写库接口合同测试，生产和测试共用同一来源构造函数。T3 为验证 H206 的 catalog 顺序无关性，需接通实际双表计划并执行一次结果对照。T4 再覆盖完整连接语义和零扫描验收。
4. 显式区分两表的同名列，先连接再应用来源 WHERE，尤其保留 LEFT JOIN 的未匹配行与 NULL 键语义。将投影后的名称、类型、可空性与 DataFusion 实际计划逐项比对。继承 001 精确 SUM 和空集规则，避免靠调整声明掩盖计划偏差。

## 验证与兼容

- 先记录规格示例在当前 CLI 上的失败，再取得业务红灯。分别记录 PG 解析、逻辑规划和测试执行结果。用内存 provider 执行编译器产出的计划，与规格中的手算值对照。带排序逐行比较，否则比较多重集合。检查计划结构，避免锁定调试文本。
- [001 的 H111](../001-semantic-compile/spec.md#验收场景) 在 `metric_view_yaml_and_catalog_contract` 中将普通 SELECT 和块标量 SELECT 改为等价表名来源的正例，保留括号查询和其余错误断言。H106 对消费查询 JOIN 的拒绝不变。历史证据保留在原切片，跨入口复核见 [T7 验证证据](evidence.md)。
- 除主夹具外，交换 catalog 顺序、删除右表、重复右键、置空两表，分别检查绑定、行数和 NULL。用未使用投影中的错误证明全量绑定，用两张表的扫描计数证明生产未读数据。
- 实现阶段逐步运行 `cargo test --locked -p metric-compiler --test sql_source`、`cargo test --locked -p metric-compiler --test semantic_compile` 和 `cargo test --locked -p metric-cli --test compile`。最终运行 `python3 scripts/check.py` 并复核真实 HTTP 与 CLI。远端原生执行、目标 SQL 改写、本地补偿、数据损失和 Spark 差分均未在本切片验证。
