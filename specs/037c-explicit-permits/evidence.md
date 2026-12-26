# 验证记录

2026-12-15，基线 `ec527ca`。[037a 记录](../037a-analysis-regression/evidence.md)中的临时 `capture_contracts` 在旧许可实现上采集了 52 个计划。查询及必要定义变体进入[内置清单](../../crates/metric-doris/src/models/permits.rs)，旧实现的类型化参数与有序字段合同独立保存为[测试预期](../../crates/metric-doris/src/models/expected.txt)。运行测试时不生成预期。模型校验按定义组复用。

`cargo test --workspace --locked --all-features --lib --test doris_execution_parity --no-fail-fast -- approved_model_contracts rejects_duplicate_permits analysis_edge_cases cancellation_keeps_slot failure_blocks_registry` 通过 5 项。

- H3731 遍历 11 个模型，逐行核对 52 个 ID、表名、参数和输出字段。库存起始日 `2024-02-28` 改为 `2024-02-27` 在连接前返回 `UnverifiedCombination`。执行仍检查完整逻辑计划、输出合同和部署事实。
- H3732 覆盖空组、空查询列表、空 ID、重复 ID 和仅大小写不同的重复计划。补充跨组冲突和非法定义后再跑[共同门禁](../037f-compile-baseline/evidence.md)。
- H3733 在 `crates/metric-cli` 下运行 `TZ=Pacific/Auckland ../../target/debug/deps/query-44db4b02ce58ca98 --ignored --test-threads=1 --nocapture`，10 项通过。包括库存五个许可计划和越界拒绝，以及 `items` 三个计划。对照 `.artifacts/037-query.log` 和 `.artifacts/037-final-query.log`，49 个业务计划均有 `CLI HTTP MATCH`。按名称对齐并删除随机 `query_id`，47 个成功响应完全一致，`orders_overflow` 和 `ads_overflow` 两项仍为预期错误。

仅验证固定许可范围，未开放动态添加计划或按 ID 执行。
