# 验证记录

基线 `ec527ca`，2026-12-15，Darwin x86_64，Rust 1.98.1，DataFusion 55.2.0。基线 `target/debug/deps/doris_execution_parity-14e112da87ae932d --quiet` 通过 26 项、忽略 1 项。六个重构切片共用同一工作区，工程门禁见 [037f](../037f-compile-baseline/evidence.md)。

## 离线验证

- H3711 在修改前运行 `CAPTURE_PERMITS=1 cargo test --workspace --locked --all-features --lib --test analysis --no-fail-fast -- capture_contracts closing_day_grain --nocapture`。旧版重复日截断返回 `INVALID_QUERY/query_bind`。临时采集测试随后删除。修改后 `cargo test --workspace --all-features --locked --test model --test analysis --test doris_execution_parity --no-fail-fast` 通过 34 项，忽略 1 项。连续日截断成功，内层周、月、季、年桶均拒绝。
- H3712 `fine_units` 的两店明细分别为 `i64::MAX` 和 1，区域销售额为 `40.00`。保持相同明细和分组键，将区域度量换为件数后，单独的 FIXED 分支重算越界。DataFusion 原始错误是 `ArrowError` 内的 `CastError`，测试按类型和确切的越界值识别。Doris 对应 `DECIMAL128I` 转 `bigint` 的 `E-255`，无部分行。
- H3714 同一个仓库在区域 1 的末日有 10 件，在区域 2 的末日有 1 和 3 件。按区域和仓库取末日得到 10、4，单独按仓库取末日得到 4。分片大小从 1 到 4，正序和逆序合并分别验证两种键。

## 真实 Doris

H3713 `TZ=Pacific/Auckland DORIS_STRICT_PARITY=1 target/debug/deps/doris_execution_parity-14e112da87ae932d --ignored --nocapture` 使用临时容器 `apache/doris:all-in-one-4.1.3`，构建 `doris-4.1.3-rc02-7126cf65d96`，会话 `+00:00`。初次尝试的普通分组缺少 `store_id` 非空标记，且测试未识别上述 Doris 错误。将成功对照也改成双粒度计划，只改变区域度量，沿用既有非空适配规则。

111 例匹配，含 14 个预期错误。51 个原始协议缺少非空标记，新增 1 个来自 `fine_units`。按原顺序对照基线 `.artifacts/037-strict.log`，排除[新增四例](results.txt)后，107 条 `local=` 含 SQL 和参数、107 条 `MATCH`、50 条 `WIRE_MISMATCH` 逐行一致。另验证取消与超时。未启用 `DORIS_STRICT_WIRE`，没有扩大生产许可。
