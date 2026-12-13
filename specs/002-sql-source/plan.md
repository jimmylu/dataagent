# 002 实施计划

按[来源 SQL 子集](spec.md)先用单表验证投影边界，再接入一次关联。这样可以独立定位名称绑定、行数变化和外连接可空性问题。限定两表让每个来源都有明确的请求内 schema 和可计数的生产 provider，不要求先提供远端连接、目录服务或查询执行接口。

## 草案中的产品选择

- 选择只读 SELECT、列投影和过滤，加一次 INNER 或 LEFT 等值 JOIN。单表覆盖已有 SQL 包装的来源，两表覆盖通过客户维度统计订单的用途。允许重复键产生多行，业务粒度由定义作者负责。
- 复用既有 PG 语义 profile。能力标识按成功编译的来源区分，旧请求的结果保持原值。调用方若对 `capability_set` 使用枚举，需要在使用 SQL 来源时识别新值。实施前在合同测试中固定这一选择。
- 维持 001 的公开错误码。来源内部的歧义归为 `INVALID_DEFINITION`，错误路径定位整个 source 标量，不引入 SQL 字符偏移。预算内对每个被引用表做整表校验。

## 模块与依赖

沿用 Rust 1.98.1、锁文件中的 DataFusion 55.2.0、Arrow 59.3.2、sqlparser 0.62.0 和 yaml-rust2。计划不增加依赖或 feature。001 的[传递依赖停维记录](../001-semantic-compile/dependencies.md)继续单独跟踪。

| 写入位置 | 现状与计划 |
|---|---|
| `crates/metric-compiler/src/sql.rs` | `parse_table_reference` 目前在识别合法 SQL 后直接报错。改为返回表名或已解析的查询，复用 PG、尺寸、递归和深度检查。让现有谓词绑定器接收来源层的列解析逻辑，保持消费查询单限定名规则。 |
| `crates/metric-compiler/src/definition.rs` | 将 `bind_source` 中按全名查找与校验单表的逻辑提取复用。将 `BoundDefinition` 的单表索引与源 schema 拆成物理输入集合和可见输出列，定义层仅访问后者。 |
| `crates/metric-compiler/src/sql_source.rs`（拟新增） | 白名单检查 Query、Select、FROM、Join 和投影的全部修饰符。逐表绑定后记录左右输入、限定名、键、谓词和投影。内部使用输入身份与列名解析同名键，投影后消除底层限定名。 |
| `crates/metric-compiler/src/lib.rs`、`source.rs` | `build` 目前从单个 `read_table` 开始。按已绑定输入分别创建 DataFrame，显式构造连接、来源过滤和投影，检查真实 schema 后进入既有 filter、聚合与输出流程。保留 `SchemaOnlySource` 的扫描拒绝与计数。 |
| `crates/metric-compiler/src/contract.rs`、`lib.rs` | 保留现有能力常量，增加 SQL 来源值。由 `CompiledQuery` 保存选中的能力，`response()` 不再无条件写入旧常量。DTO、路由、CLI 参数及 `/readyz` 不变。 |
| `crates/metric-compiler/tests/sql_source.rs`、`semantic_compile.rs` | 覆盖实际计划、错误三元组、资源边界和 001 回归。通过测试 provider 注入内存行，逐列验证类型与可空性。 |
| `crates/metric-cli/tests/compile.rs`、`fixtures/` | 复用 `compile_both` 对照 Router 与 CLI 子进程。补成功与拒绝夹具、分文件输入和本机冒烟记录。 |

## 关键实现约束

1. 先验证所有 AST 节点，再绑定请求内关系。任何合法但未支持的语法都返回明确错误。不得将来源文本拼入消费 SQL，或用默认会话目录、文件路径和网络解析缺失的表。
2. 对照 catalog 的真实索引构造输入，不依赖 catalog 排列顺序。生产为每个输入建立独立的 `SchemaOnlySource`。测试按同一索引注入 provider，检查物理 schema，不能用预先连好的内存表替代两张表。
3. 保留 `compile`、`compile_with_source` 签名。后者对单表来源继续校验物理 schema。多表测试拟新增 `compile_with_sources`，按 catalog 索引接收 provider。缺少被引用输入或向双表请求只传一个 provider 时返回 `INVALID_REQUEST/request`，定位缺失表的 `/catalog/tables/{索引}`，schema 不符定位其 `/columns`。先写库接口合同测试，生产和测试共用同一来源构造函数。
4. 显式区分两表的同名列，先连接再应用来源 WHERE，尤其保留 LEFT JOIN 的未匹配行与 NULL 键语义。将投影后的名称、类型、可空性与 DataFusion 实际计划逐项比对。继承 001 精确 SUM 和空集规则，避免靠调整声明掩盖计划偏差。

## 验证与兼容

- 先记录规格示例在当前 CLI 上的失败，再取得业务红灯。分别记录 PG 解析、逻辑规划和测试执行结果。用内存 provider 执行编译器产出的计划，与规格中的手算值对照。带排序逐行比较，否则比较多重集合。检查计划结构，避免锁定调试文本。
- 001 的 H111 在 `metric_view_yaml_and_catalog_contract` 中把普通 SELECT、块标量 SELECT 和括号查询都列为拒绝项。单表能力落地时将前两项替换为等价表名来源的正例，保留括号查询和其余错误断言。同步标注 001 相关条款的替代范围，保留历史证据。H106 对消费查询 JOIN 的拒绝不变。
- 除主夹具外，交换 catalog 顺序、删除右表、重复右键、置空两表，分别检查绑定、行数和 NULL。用未使用投影中的错误证明全量绑定，用两张表的扫描计数证明生产未读数据。
- 实现阶段逐步运行 `cargo test --locked -p metric-compiler --test sql_source`、`cargo test --locked -p metric-compiler --test semantic_compile` 和 `cargo test --locked -p metric-cli --test compile`。最终运行 `python3 scripts/check.py` 并复核真实 HTTP 与 CLI。远端原生执行、目标 SQL 改写、本地补偿、数据损失和 Spark 差分均未在本切片验证。
