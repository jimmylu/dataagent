# 023 验收记录

2026-12-14。使用锁定依赖、DataFusion 55.2.0、PostgreSQL 方言和现有语义 profile。见[完整请求](../../crates/metric-cli/tests/fixtures/source_union.json)、[手工基准](plan.md)和[合并边界](decision.md)。

## 失败与修复

- `target/debug/metric compile --request crates/metric-cli/tests/fixtures/source_union.json` 在旧实现通过解析，绑定报 `UNSUPPORTED_SYNTAX/definition`，路径 `/metric_view/definition/source`。`cargo test --workspace --all-features --locked --test sql_source` 在构建时纳入新增测试，89 项既有测试通过，3 项新增测试均因只接受 SELECT 失败。
- 两个分支分别绑定，按位置校验类型并合并可空性，再构造 Union 和可选的 Distinct。`cargo test --workspace --all-features --locked --test sql_source union::` 两次均在等待构建锁后运行新实现，3 项通过。
- `cargo test --workspace --all-features --locked --no-fail-fast --test sql_source --test compile --test doris_sql_emitter --test doris_execution_parity -- union:: source_union emits_without_execution` 首次有 1 项失败。四次扫描夹具的右分支重复输出 `net`，触发 `INVALID_DEFINITION`。将重复的投影改为 `base.net AS other`，补充 Decimal 和纯计数后复跑，7 项通过。
- 复核 012 的近似算法限制时，`cargo test --workspace --all-features --locked --test doris_sql_emitter emits_source_union` 新增断言失败，快照仅支持近似去重时仍能生成整行去重候选。Doris 评估改为检查 `ExactDistinct` 条件，覆盖 `COUNT(DISTINCT ...)` 和 `UNION DISTINCT`。`cargo fmt --all -- --check` 提示条件换行，按 rustfmt 调整后通过。

## H2301—H2305

- H2301 两次读取销售表，过滤非负金额后 ALL 的总额、行数、非空数为 `(284,10,10)`。已过账明细与全表合并，保留 NULL 与非负金额，ALL 得 `(184,11,9)`，两种去重写法均得 `(142,6,5)`。同时投影客户键和金额，只消费客户键时仍按两列去重，结果为 `(10,7,6)`。
- H2302 `sales` 和 `customers` 的 catalog 顺序与扫描相反，单表注入报 `INVALID_REQUEST/request`，定位 `/catalog/tables/0`。双表按索引注入得到 `(45,8,6)`。两侧各一次 JOIN 得 `(60,6,4)`。两侧都非空的布尔列保持非空，右分支改为外连接补空后可空。
- H2303 列数不同报 `INVALID_DEFINITION`，布尔与整数混用、Decimal 精度或小数位不同报 `TYPE_ERROR`。同为 `decimal(12,3)` 时求和输出 `decimal(22,3)`。拒绝未绑定列、跨分支别名、定义引用右侧名称、排序、分页、括号分支、其他集合操作、嵌套或连续 UNION。
- H2304 Router 和四种 CLI 输入一致。另用 `target/debug/metric serve --bind 127.0.0.1:0` 启动临时服务，以 Python 3.14 对照 `POST /v1/compile` 和 `target/debug/metric compile --request -` 的完整 JSON。原请求 HTTP 200、退出 0，输出 `category`、`total` 两个可空 int64。将第二侧 `views` 改为 `spend` 得 HTTP 422、退出 2，`TYPE_ERROR/definition` 定位来源第 2 列。服务已结束。
- H2305 两侧表名按实际访问顺序分配，四次扫描使用 `t0` 到 `t3`。SUM 血缘为 `(0,2)` 和 `(1,1)`，两侧分支与定义过滤参数依次为 `0,1,-10`。两种策略下，ALL 可裁掉未消费的 `clicks`、`quantity`，整行去重时任一列丢失都报 `DataLoss`。候选生成零扫描，响应及原计划不变。

## H2306 与 H2307

`DORIS_STRICT_PARITY=1 cargo test --workspace --all-features --locked --test doris_execution_parity -- --ignored --nocapture` 通过。本机镜像 `apache/doris:all-in-one-4.1.3`，构建 `doris-4.1.3-rc02-7126cf65d96`，时区 `+00:00`，查询超时 15 秒。见[自动生成的 SQL、参数、原始列协议和执行结果](results.txt)。

| 用例 | 人工预期、DataFusion 与 Doris 共同结果 |
|---|---|
| 两表 ALL | `(1,230) (2,5) (NULL,-5)` |
| 两表去重 | `(1,130) (2,5) (NULL,-5)` |
| 增加第三列后整行去重 | `(1,230) (2,5) (NULL,-5)` |
| 两侧均为空的分组 | 0 行 |
| 同表 Decimal 去重 | `(1,3.011) (2,NULL) (NULL,-1.005)` |
| ALL 后只计数 | `7` |

55 例适配后匹配，含 13 个预期执行错误，行数、字节、超时和取消检查通过。原始协议有 12 例计数列非空标记差异，新增 `union_count` 返回可空标记，按 013 规则核对直接计数位置及实际值后恢复逻辑非空。其余 5 个新用例无原始协议差异。

修复近似去重限制后，用全量测试生成的程序再次运行。`target/debug/deps/doris_sql_emitter-15ee78676b14960f --exact emits_source_union` 通过，两种策略下均允许 ALL，整行去重报 `LossyOperation`。`DORIS_STRICT_PARITY=1 target/debug/deps/doris_execution_parity-14e112da87ae932d --ignored --nocapture` 再次通过 55 例，两个日志的 `union_` 行逐行相同。其他构建可用前述 Cargo 命令复跑。

仅验证自动候选和编译期的拒绝路径，生产结论保持 `Unverified`。未另跑 `DORIS_STRICT_WIRE=1`、原生 SQL 直通、生产远端执行、本地补偿、Spark、Druid、Presto 或远端 CI。

## 工程门禁

`python3 scripts/check.py` 六项退出码均为 0。7 项工程测试、24 个切片规格、格式、严格 Clippy、184 项 Rust 测试和文档构建通过。默认忽略的 1 项 Docker 集成另行通过。精确去重修复在全量 Rust 测试构建期间完成，修复后单独复跑 `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` 通过。`python3.14 scripts/check_specs.py` 和 `git diff --check` 通过。
