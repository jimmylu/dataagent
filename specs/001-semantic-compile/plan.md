# 001 实施计划

切片已完成T7收尾，状态为`implemented`。范围和错误合同以[规格](spec.md)为准。依赖前提测试使用手写SQL，不计入[业务验收](evidence.md)。

## 模块与写入归属

| 文件/模块 | 职责与依赖方向 |
|---|---|
| crates/metric-compiler/src/contract.rs | 强类型JSON DTO（metric_view、catalog、query）、错误code/stage/path、稳定schema输出；不依赖HTTP/CLI。 |
| crates/metric-compiler/src/metric_view.rs | 定义体YAML 0.1读取：按事件流依字段结构逐项读取，拒绝未知键、重复键、锚点、别名、tag和多文档；不构建通用YAML树。 |
| crates/metric-compiler/src/definition.rs | source分类与catalog查表、被引用表校验、名称/类型检查、全部定义绑定，保留原始字段路径。 |
| crates/metric-compiler/src/sql.rs | PG解析、递归与表达式深度限制、标识符折叠和谓词绑定。 |
| crates/metric-compiler/src/query.rs | 校验PG AST白名单、公开作用域与MEASURE形状，将查询输出绑定到维度或度量。 |
| crates/metric-compiler/src/lib.rs | 编译入口、聚合表达式展开、DataFusion计划构建和结果schema核对。内部CompiledQuery持有计划，响应只暴露描述。 |
| crates/metric-compiler/src/source.rs | 生产编译使用的SchemaOnlySource只提供schema，记录并拒绝扫描请求。 |
| crates/metric-api | /v1/compile传输适配、JSON rejection归一化、尺寸及并发预算、readiness。依赖compiler。 |
| crates/metric-cli | compile文件/stdin入口，使用同一compiler，统一JSON/退出码；保留serve/help/version。 |
| crates/metric-compiler/tests/semantic_compile.rs | H101—H107、H110核心语义矩阵与H111，内存oracle执行实际编译器产生的计划。H109直接检查生产计划中源表的扫描计数。 |
| crates/metric-api/tests/compile.rs、crates/metric-api/src/tests.rs、crates/metric-cli/tests/compile.rs | HTTP/CLI合同、预算、阻塞任务取消、readiness。H109以同一份请求对照Router与CLI子进程。 |

首切片只新增一个有实际职责的metric-compiler crate；无需预建完整目录服务、后端adapter或独立IR crate。源码文件可按实现规模合并，但测试映射更新必须同步。

## 数据流

1. 检查body尺寸、JSON结构、profile和各字段预算。
2. 读取定义体 YAML，source 先按多段标识符解析，成功后按全名在 catalog 中查找并校验唯一的表。无法解析为表名时，沿用 PostgreSQL 方言和递归限制，按 [002 实施计划](../002-sql-source/plan.md) 绑定受限 SELECT。用表的列或 SELECT 的投影列构建定义作用域，验证全部维度、度量和 filter。
3. 验证查询AST子集及公开名称。先处理MEASURE错误，再拒绝其余不支持节点，防止DF容许但产品未承诺的行为漏入。
4. 将公开维度解析为源列，按绑定的度量构造DataFusion聚合表达式。两层filter先于聚合生效。编译器为分组和聚合生成内部别名，再按SELECT顺序投影，最后应用排序和LIMIT。
5. 从实际LogicalPlan提取输出列，逐项核对名称、类型和可空性。计划文本只用于调试。生产路径不执行collect，测试验证计划没有MEASURE残留且扫描计数为零。
6. API/CLI转换同一结果。API阻塞任务持有编译许可直到任务实际完成；拒绝无限排队。

## 依赖决策与实施前验证

YAML读取使用yaml-rust2的事件接口（default-features=false，不引入encoding_rs）；选择理由与维护状态见dependencies.md。不使用已弃用的serde_yaml。

新增依赖仅在实现阶段选择具体版本并提交Cargo.lock：DataFusion与其同版本体系的Arrow/sqlparser，serde派生及类型化错误库按实际需要引入。优先用DataFusion公开重导出的兼容类型，避免两套Arrow/sqlparser。检查官方release、MSRV、维护状态及cargo tree重复类型。固定Rust 1.98.1能否构建所选版本必须实测；不因为历史Python探针通过就认定Rust依赖可用。

第一项技术验证包括：schema-only规划、PG名称折叠、COUNT/SUM返回类型和nullability、SUM溢出、parser递归限制、内存provider执行同一逻辑计划。若DF默认COUNT类型/聚合溢出等与合同不同，加入明确转换/检查并测试；若当前版本无法实现则记录阻塞并调整规格，不静默削弱断言。预算只承诺结构和并发上限，尚无编译超时/性能SLO。

测试oracle通过注入测试TableProvider支持同一绑定流程；禁止另写手工等价SQL替代被测展开器。生产入口使用scan即报错的schema-only provider，并验证扫描计数为零。计划文本不做整段快照；检查节点/输出schema和执行结果，避免无关DF版本格式变化造成脆弱测试。

## 验证顺序

- 新建测试并记录红灯：先H101、H105，再实现最小贯通。
- 补全H102—H110的成功、错误和边界矩阵，比较整数/NULL精确结果；无排序按多重集合比较。
- API Router测试与CLI子进程测试覆盖成功/失败；真实启动服务在临时端口进行HTTP冒烟。
- 更新000骨架的活动测试：原compile=404改由本切片合同取代；readiness=503改为初始化后compile就绪。保留000历史证据并注明替代关系。
- 移除已建立映射的pending；所有测试文件和测试名真实存在后可转ready。通过全部验收、`python3 scripts/check.py`及真实冒烟后才转implemented。
- 新增依赖后执行cargo audit（环境允许时），未运行须标注；Presto和其他后端本切片均不验证。

## 本次规格门禁调整

现有门禁不允许draft引用尚未建立的测试，和SDD状态约定冲突。增加显式pending=true，仅draft可用，路径仍必须位于仓库内；ready/implemented继续拒绝pending，未标pending仍检查文件与测试名。为状态分支先增加失败测试再修改检查器。本调整属于定义新切片所需的工程支持，不引入业务实现。
