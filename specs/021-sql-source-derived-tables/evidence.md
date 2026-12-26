# 021 验收记录

2026-12-14。沿用锁定依赖、DataFusion 55.2.0、PG 方言和现有语义 profile。输入见[完整请求](../../crates/metric-cli/tests/fixtures/derived_tables.json)与[手工基准](plan.md)。

## 失败与修复

- `cargo test --workspace --all-features --locked --test sql_source` 基线通过 83 项。
- `target/debug/metric compile --request crates/metric-cli/tests/fixtures/derived_tables.json` 在旧实现通过解析，绑定报 `UNSUPPORTED_SYNTAX/definition`，路径 `/metric_view/definition/source`。`cargo test --workspace --all-features --locked --test sql_source derived_tables` 首次 3 项均失败，`TableRef` 只接受物理表。
- `cargo test --workspace --all-features --locked --no-fail-fast --test sql_source --test compile --test doris_sql_emitter --test doris_execution_parity -- derived_tables` 递归绑定后跨入口通过。Doris 生成器对关联前过滤报 `UnknownOperator`，改为右侧谓词进入 ON，左侧及关联后谓词进入 WHERE。按 SQL 占位符顺序重排参数。
- `target/debug/deps/sql_source-10225b3df2890a32 derived_tables::joins_derived_tables` 修复前重复 3 次有 2 次 NULL 行排在最前。用 `cargo test --workspace --all-features --locked --no-fail-fast --test sql_source --test doris_sql_emitter --test doris_execution_parity -- derived_tables --nocapture` 检查物理计划，顶层是 `CoalescePartitionsExec`，无排序。右侧谓词改为显式 `IS TRUE` 后，顶层为 `SortPreservingMergeExec` 和 `SortExec`，方向为 `region ASC NULLS LAST`。原因及适用范围见[决策](decision.md)。保留物理排序属性和实际行序断言，使用上述测试程序加 `--exact derived_tables::joins_derived_tables --quiet` 连续 10 次通过。复跑请使用本次 Cargo 输出的程序路径。

## 本地专项

`cargo test --workspace --all-features --locked --no-fail-fast --test sql_source --test compile --test doris_sql_emitter --test doris_execution_parity -- derived_tables emits_without_execution` 通过 7 项。

- H2101 在 002 销售明细上，单层金额投影过滤后得到总额、行数、非空计数 `(142,5,5)`。内外三次复用别名 `s`，只保留已过账且 `5 < amount < 20` 的两行，得到 `(17,2,2)`。定义引用已隐藏的中间列报 `UNKNOWN_FIELD`，定位到度量表达式。
- H2102 右侧仅投影客户键的 INNER JOIN 得到 `(130,3,3)`。两条 `east` 记录均匹配，LEFT JOIN 中该组总额 20、两行均非空。未匹配组总额 32、四行中三行金额非空。INNER JOIN 只保留 east 且维度非空。catalog 顺序与 FROM 相反，缺少第二张表 provider 时定位 `/catalog/tables/0`。生产两表均零扫描。
- H2103 验证未投影字段、不能穿透的限定名、跨层引用、未使用投影中的错误、重名和歧义。拒绝无别名、LATERAL、列别名列表、自连接、多 JOIN、CTE、集合、聚合和排序。嵌套 8 层通过，9 层或内层 129 列报 `RESOURCE_LIMIT/request`。
- H2104 Router 与四种 CLI 输入一致。另以 `target/debug/metric serve --bind 127.0.0.1:0` 启动本机临时进程，用 Python 3.14 对照 `POST /v1/compile` 和 `target/debug/metric compile --request -` 的完整 JSON。原请求 HTTP 200、CLI 退出 0，输出 `category`、`total`、`impressions` 三个可空 int64。将 `matched.shown` 改为 `matched.views` 得 HTTP 422、CLI 退出 2，`UNKNOWN_FIELD/definition` 定位来源。进程已结束。
- H2105 JOIN 键血缘为 `(0,0)` 和 `(1,0)`，新增外层价格条件后参数为 `2, 100, 0, -10`。两种策略都拒绝缺失连接键或内层过滤列的目标。未用的 `clicks` 丢失不影响生成。原计划、响应、零扫描及 `Unverified` 保持不变。

`python3 scripts/check.py` 六项门禁通过，含 7 项工程测试、22 个切片规格、格式、Clippy、172 项 Rust 测试和文档构建。默认忽略的 1 项 Docker 集成已单独运行。

## H2106 与 H2107

`DORIS_STRICT_PARITY=1 cargo test --workspace --all-features --locked --test doris_execution_parity -- --ignored --nocapture` 通过。镜像 `apache/doris:all-in-one-4.1.3`，构建 `doris-4.1.3-rc02-7126cf65d96`，时区 `+00:00`，查询超时 15 秒。使用相同 Arrow 明细分别创建内存表和临时 Doris 表。见[自动 SQL、参数、协议和结果](results.txt)。

| 来源形状 | 人工期望、DataFusion 与 Doris 共同结果 |
|---|---|
| 子查询两侧过滤后 LEFT JOIN | `(1,30,NULL) (2,5,1000) (NULL,-5,NULL)` |
| INNER JOIN | `(2,5,1000)` |
| LEFT JOIN 后过滤 `matched.shown IS NULL` | `(1,30,NULL) (NULL,-5,NULL)` |

46 例适配后匹配，含 13 个预期执行错误，行数、字节、超时和取消检查通过。新增 3 例无原始协议差异，既有 [11 例非空标记差异](../020-business-metric-parity/evidence.md) 仍在。未另跑 `DORIS_STRICT_WIRE=1`。仅核对自动改写，未验证原生直通、生产远端执行、本地补偿、Spark、Druid、Presto 或远端 CI。
