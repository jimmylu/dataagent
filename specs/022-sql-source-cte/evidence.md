# 022 验收记录

2026-12-14。沿用锁定依赖和 PostgreSQL 方言。见[请求](../../crates/metric-cli/tests/fixtures/source_cte.json)、[手工基准](plan.md)与[名称及展开规则](decision.md)。

## 失败与修复

- `target/debug/metric compile --request crates/metric-cli/tests/fixtures/source_cte.json` 在旧实现返回 `UNSUPPORTED_SYNTAX/definition`，定位 `/metric_view/definition/source`。`cargo test --workspace --all-features --locked --test sql_source` 在构建时包含了新增测试，86 项既有测试通过，3 项 CTE 测试均因拒绝 WITH 失败。
- 来源入口单独取出顶层 WITH，依次绑定完整定义并检查展开后的 JOIN 和深度。每次引用独立限定列，单表 provider 仅供首次访问的 catalog 索引复用。`cargo test --workspace --all-features --locked --test sql_source cte::` 等待构建锁后运行了新实现，3 项通过。
- `cargo fmt --all -- --check` 首次提示测试文件格式差异，按 rustfmt 调整后通过。

## H2201—H2205

`cargo test --workspace --all-features --locked --no-fail-fast --test sql_source --test compile --test doris_sql_emitter --test doris_execution_parity -- cte:: source_cte emits_without_execution` 通过 7 项，含 H2206 和生产零扫描回归。

- H2201 同名 `sales` 读取物理表，后续声明和派生表引用投影后的 `gross`，得到总额、行数和非空计数 `(22,3,3)`。未使用的 `customers` 不进入计划。限定名 `shop.sales` 直达物理表。含 JOIN 的 CTE 得到 `(30,3,2)`，缺少第二张表的 provider 时定位 `/catalog/tables/0`。
- H2202 单表和按索引注入两种入口都得到 east、west 的四个匹配组合和一行 `(ghost,NULL,1)`。左列非空，右列可空。
- H2203 拒绝前向引用、无物理表的自引用、别名遮蔽后使用原名、隐藏列、非法未用定义、折叠重名、递归、嵌套 WITH、列列表、物化提示、DML 和展开后多次 JOIN。8 个串联声明通过，第 9 个声明或合计 9 层引用报 `RESOURCE_LIMIT/request`。
- 另用 `target/debug/metric compile --request -` 对照三组未使用的定义。独立合法 JOIN 不占用主体的 JOIN 额度，展开后含两次 JOIN 报 `UNSUPPORTED_SYNTAX/definition`，7 次引用叠加 2 层派生表报 `RESOURCE_LIMIT/request`。三组均定位或返回预期结果。
- H2204 Router 与四种 CLI 输入一致。另用 `target/debug/metric serve --bind 127.0.0.1:0` 和 Python 3.14 对照 `POST /v1/compile` 与 `target/debug/metric compile --request -` 的完整 JSON。成功响应 HTTP 200、退出 0，`category`、`own_total` 和 `peer_total` 均为可空 int64。把 `peer.net` 改为 `peer.price` 得 HTTP 422、退出 2，`UNKNOWN_FIELD/definition` 定位来源。临时服务已结束。
- H2205 两次扫描均指向索引 0，Doris 使用 `t0`、`t1` 关联 `items`，按 SQL 顺序传入 `0,10,0`。两种策略均拒绝连接键、价格或过滤列丢失，允许未使用的数量列丢失。生产路径零扫描。

## H2206 与 H2207

`DORIS_STRICT_PARITY=1 cargo test --workspace --all-features --locked --test doris_execution_parity -- --ignored --nocapture` 通过。镜像 `apache/doris:all-in-one-4.1.3`，构建 `doris-4.1.3-rc02-7126cf65d96`，时区 `+00:00`，查询超时 15 秒。见[自动生成的 SQL、参数、列协议与结果](results.txt)。

| 用例 | 人工期望、DataFusion 与 Doris 共同结果 |
|---|---|
| 链式引用 LEFT JOIN | `(1,60,60) (2,5,NULL) (NULL,-5,NULL)` |
| 两侧直接引用 eligible | `(1,60,60) (2,5,5) (NULL,-5,NULL)` |
| 链式引用 INNER JOIN | `(1,60,60)` |

49 例适配后匹配，含 13 个预期执行错误。行数、字节、超时与取消检查通过。新增 3 例没有原始协议差异，既有 11 例计数列非空标记差异仍在。未另跑 `DORIS_STRICT_WIRE=1`。后端保持 `Unverified`，未验证原生直通、生产执行、本地补偿、Spark、Druid、Presto 或远端 CI。

## 工程门禁

`python3 scripts/check.py` 六项均退出 0。7 项工程测试、23 个切片规格、格式、严格 Clippy、178 项 Rust 测试和文档构建通过。默认忽略的 1 项 Docker 集成已单独通过。`python3.14 scripts/check_specs.py` 和 `git diff --check` 通过。
