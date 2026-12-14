# 020 验收记录

2026-12-14，Cargo 1.98.1，DataFusion 55.2.0，使用锁定依赖、PostgreSQL 方言及现有语义 profile。测试请求为[订单](../../crates/metric-cli/tests/fixtures/commerce_metrics.json)和[广告](../../crates/metric-cli/tests/fixtures/advertising_metrics.json)。见[口径](decision.md)、[固定输入](plan.md)、[分组人工期望及类型](../../crates/metric-compiler/tests/parity/business.rs)和[自动 SQL、参数、协议与实测记录](results.txt)。

## H2001 与 H2004

下表为全局结果。DataFusion 执行编译得到的逻辑计划，Doris 执行同一计划生成的参数化候选。两端都逐行比较人工期望，定点数按完整小数位核对。

| 指标 | 人工 | DataFusion | Doris |
|---|---:|---:|---:|
| GMV | 46.01 | 46.01 | 46.01 |
| 净销售额 | 29.01 | 29.01 | 29.01 |
| 支付订单数 | 3 | 3 | 3 |
| 支付用户数 | 2 | 2 | 2 |
| 客单价 | 9.67 | 9.67 | 9.67 |
| 毛利润 | 0.01 | 0.01 | 0.01 |
| 毛利率 | 0.000345 | 0.000345 | 0.000345 |
| ARPU | 14.51 | 14.51 | 14.51 |
| 加权单价 | 7.67 | 7.67 | 7.67 |
| 展示量 | 1250 | 1250 | 1250 |
| 点击量 | 21 | 21 | 21 |
| CTR | 0.0168 | 0.0168 | 0.0168 |
| CPC | 0.53 | 0.53 | 0.53 |
| CPM | 8.84 | 8.84 | 8.84 |
| 转化率 | 0.1429 | 0.1429 | 0.1429 |
| 投入产出比 | 2.090498 | 2.090498 | 2.090498 |
| CPA | 3.68 | 3.68 | 3.68 |

- 区域升序、渠道降序。订单键对为 `(1,2) (1,1) (2,1)`，未支付行被过滤。区域 2 全额退款，毛利润为 -10.00，毛利率为 NULL。跨区用户 7 只计一次，ARPU 在 14.505 的中点舍入为 14.51。
- 广告键对为 `(1,2) (1,1) (2,2) (2,1)`。区域 CTR 分别为 0.0440 和 0.0100，全局按 21/1250 重算。零转化的 `(1,2)` 返回 NULL CPA，`(2,1)` 的花费全空且曝光为零，六个派生结果均为 NULL。`(2,2)` 花费为零，CPC 为 0.00，投入产出比为 NULL。
- 两个模型空输入时分组无行，全局一行，两个精确计数为 0，其他指标均为 NULL。额外定义的派生值加法分别得到超界值 `9223372036854775810` 和 `9223372036854775828`，DataFusion 报算术溢出，Doris 报 1105 的 BIGINT 越界。

## 命令与结果

- `cargo test --workspace --all-features --locked --test doris_execution_parity` 基线通过 4 项，忽略 Docker 集成 1 项。
- `cargo test --workspace --all-features --locked --test doris_sql_emitter emits_without_execution` 首次因业务请求文件缺失报 `NotFound`。提供两套完整请求后复跑通过。
- `cargo test --workspace --all-features --locked --no-fail-fast --test compile --test doris_sql_emitter -- business emits_without_execution` 通过 3 项。H2002 验证 Router 和四种 CLI 输入的一致性，净销售额和 CPC 的 `HAVING` 阈值 `0.001` 均报 422、`TYPE_ERROR/plan`、路径 `/query`。H2003 验证候选、报告、参数、输出及零扫描。H2005 在两种策略下分别拒绝已损失的单价、花费列和只支持近似去重的订单目标。
- `target/debug/metric compile --request crates/metric-cli/tests/fixtures/commerce_metrics.json` 与 `target/debug/metric compile --request crates/metric-cli/tests/fixtures/advertising_metrics.json` 输出 `semantic_compile_v1`，分别为 9 列与 8 列。
- `cargo test --workspace --all-features --locked --test doris_execution_parity checks_business_metrics` 通过 1 项，含 12 个业务用例。
- `DORIS_STRICT_PARITY=1 cargo test --workspace --all-features --locked --test doris_execution_parity -- --ignored --nocapture` 通过 1 项。镜像 `apache/doris:all-in-one-4.1.3`，构建 `doris-4.1.3-rc02-7126cf65d96`，时区 `+00:00`，查询超时 15 秒。共 43 例适配后匹配，含 13 个预期执行错误。行数、字节、超时和取消检查均通过。

- `python3 scripts/check.py` 六项门禁通过，含 7 项工程测试、21 个切片规格、格式、Clippy、166 项 Rust 测试和文档构建。默认忽略的 1 项 Docker 集成已单独执行。

## 适用边界

单独运行 `DORIS_STRICT_WIRE=1 target/debug/deps/doris_execution_parity-14e112da87ae932d --ignored --nocapture`，原始协议严格检查失败，退出 101。复跑时使用当次 Cargo 输出的测试程序路径。43 例中 32 例匹配，11 例仅缺少非空标记。逐列检查对应 `WIRE_MISMATCH` 记录，名称和类型一致，差异均为协议可空、逻辑非空。

| 用例 | 协议缺少非空标记的列 |
|---|---|
| grouped、global、empty | buyers |
| counts | n、present_amounts、people |
| scalar_groups、scalar_empty | rounded_total |
| orders_global、orders_region、orders_channels、orders_empty、orders_no_groups | paid_orders、paid_users |

5 个新增订单结果沿用 013 的直接计数验证，保留原始列，按列位置核验实际值后恢复非空约束。广告结果无协议差异。

已验证固定样本上的自动改写。实际部署仍需验证数据保真、构建和会话设置。原生直通、本地补偿、生产远端执行均未验证，结论保持 `Unverified`。未运行独立 HTTP 进程、Spark、Druid、Presto 或远端 CI。
