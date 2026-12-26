# 019 验收记录

2026-12-14，Cargo 1.98.1、DataFusion 55.2.0、Arrow 59.3.2。沿用锁定依赖、PG 方言和既有语义 profile。

## 本地

- `cargo test --workspace --all-features --locked` 基线通过 158 项，忽略 1 项 Docker 集成。
- `target/debug/metric compile --request crates/metric-cli/tests/fixtures/measure_filtering.json` 旧实现通过解析，在 `query_bind` 阶段报 `INVALID_MEASURE`。`cargo test --workspace --all-features --locked --test sql_source measure_filtering` 首次 3 项失败，合法引用被拒绝，裸度量错误被旧 HAVING 白名单拦截。
- `cargo test --workspace --all-features --locked --no-fail-fast --test sql_source --test compile --test doris_sql_emitter --test doris_execution_parity -- measure_filtering checks_local_oracle` 实现后通过 6 项。
- H1901 两类来源按 [016 明细](../../crates/metric-compiler/tests/sql_source/decimal_ratios.rs) 执行，毛利率至少 50% 的类别为 2，收入 7.000。先过滤单笔金额大于 1 时，类别 1 的毛利率变为 50%，按类别升序截取首行得到 1。反向比较、组合逻辑、零分母、全 NULL 和纯维度投影均符合预期。
- H1902 空集全局 COUNT 为 0 且 SUM 为 NULL，条件成立返回一行，FALSE 和 UNKNOWN 无行。分组空输入无行。输出别名与模型度量同名时，过滤按模型值判断。仅在 HAVING 中使用的溢出度量会报错。
- H1903 错误用例核对 `code/stage/path`。两个引用合计 4096 个展开节点通过，再加入第三个引用报 `RESOURCE_LIMIT/request`。
- H1904 过滤阶段、来源和关联输出完整，两个 SUM 各一次，参数依次为类别下限、百分比因子和定点阈值。隐藏成本列已损失时两种策略均阻断生成。生产编译零扫描。
- H1905 Router 和四种 CLI 输入对照成功与 `50.001` 精度错误。复跑上述 CLI 命令，输出仅有 `category:int64` 与可空的 `total:decimal(22,3)`。计划中聚合前后各有一次过滤，无 MEASURE 残留。

`python3 scripts/check.py` 六项通过，含 7 项工程测试、20 个切片规格、格式、Clippy、163 项 Rust 测试和文档构建。默认忽略的 1 项 Docker 集成已单独执行。

## H1906 本机 Doris

`DORIS_STRICT_PARITY=1 cargo test --workspace --all-features --locked --test doris_execution_parity -- --ignored --nocapture` 通过。基于 [014 固定输入](../014-doris-execution-parity/plan.md)，镜像 `apache/doris:all-in-one-4.1.3`，构建 `doris-4.1.3-rc02-7126cf65d96`，时区 `+00:00`，查询超时 15 秒。[原始记录](results.txt) 保留新增自动 SQL、参数、元数据、结果与错误。

31 例适配后全部匹配，含 11 个预期执行错误。新增 5 例无协议差异。类别 1 的利润为 2.006，百分比达到 39.98。毛利率为空的组键为 2 和 NULL。全局空输入分别得到一行 NULL 和零行。过滤中溢出时 DataFusion 报算术错误，Doris 报 1105 的 BIGINT 越界。行数、字节、超时及取消检查通过。

原始协议仍有 4 个计数和 2 个 COALESCE 用例缺少非空标记，沿用已有限定适配。未另跑 `DORIS_STRICT_WIRE=1`。仅验证聚合子查询外过滤的自动改写，未验证原生 HAVING 直通。后端结论保持 `Unverified`，未启用生产执行或本地补偿。未运行独立 HTTP 进程、Spark、Druid、Presto 或远端 CI。
