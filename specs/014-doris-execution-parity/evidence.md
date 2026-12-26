# 014 验收记录

2026-12-13，基线 `1ed2a6d`，见 [013 验收](../013-doris-sql-emitter/evidence.md)。Darwin x86_64、Rust 1.98.1、DataFusion 55.2.0、Arrow 59.3.2、mysql 28.0.4。Docker Desktop，镜像 `apache/doris:all-in-one-4.1.3`，SHOW BACKENDS 返回 `doris-4.1.3-rc02-7126cf65d96`。实测 `time_zone='+00:00'`、`query_timeout=15`。其余设置沿用镜像默认值。

## 修复后复验

同一构建、同一份明细和时区。生成语句增加 `SET_VAR(enable_strict_cast=true)`。13 个用例均执行 DataFusion 计划及 Doris 预处理语句，适配后的结果和错误类别均一致。见[修复后 SQL、参数、原始协议、错误与输出](results-checked.txt)。下方保留修复前的失败证据。

| 范围 | 实测结果 |
|---|---|
| grouped、global、empty、counts | 顺序、值、精度、小数位一致。计数协议仍缺非空标记。按绑定位置核验每行后恢复逻辑约束。别名 n、present_amounts、people 分别返回 4、3、2。 |
| division、null_zero、min_rem | 有符号除法向零截断，NULL 除以零保持 NULL，最小 int64 对 -1 取余为 0。 |
| zero、mod_zero | Doris 抛出 1105 `metric divide by zero`，没有返回静默 NULL。分组加权单价仍在零分母时返回 NULL。 |
| overflow、intermediate、product、min_div | 均收到 1105 BIGINT 越界错误，包括中间越界后抵消及最小 int64 除以 -1。 |

- `DORIS_STRICT_PARITY=1 cargo test --workspace --all-features --locked --test doris_execution_parity -- --ignored --nocapture` 扩展用例后先在旧实现退出 101，包含模零、乘法及中间溢出、最小值运算和计数别名失败。修复后退出 0。H1401—H1406 适配后通过。超时、控制连接取消及行数和字节限制均复验通过。
- `DORIS_STRICT_WIRE=1 cargo test --workspace --all-features --locked --test doris_execution_parity -- --ignored --nocapture` 退出 101。原始协议 9 项一致，4 个含计数的查询未通过，仅有非空标记差异。无实际 NULL 被放行。`docker ps -a` 未留下临时容器。
- `python3 scripts/check.py` 修复后六项退出码均为 0。7 项工程测试、15 个切片规格检查、fmt、严格 Clippy、137 项 Rust 测试和 rustdoc 通过。默认忽略的 1 项 Docker 测试已显式执行。`git diff --check` 与 13 份文档的本地链接核对通过。

## 首轮结果

差分驱动已运行。**严格等价未通过**。六个用例全部完成解析、绑定、DataFusion 执行、SQL 生成及 Doris 二进制预处理与执行。四组正常结果的每个值及顺序一致。仅 `division` 连同元数据完全一致。另两组错误语义不同。见[输入与人工预期](plan.md)和[严格模式原始 SQL、参数、协议列及输出摘录](results.txt)。

| 用例 | 实际观察 | 严格对照 |
|---|---|---|
| grouped | bucket 顺序 1、2、NULL。价格 16.6667、5.0000、NULL。分组 2 的 SUM 与 AVG 均为 NULL。各组去重数都是 1。 | buyers 缺少 NOT_NULL_FLAG |
| global | 价格 8.5000，金额 2.006，平均 0.6686667，去重人数 2。 | 同上 |
| empty | 价格、金额和平均值为 NULL，去重数为 0。 | 同上 |
| division | 正负 DIV 按零截断并排序为 -2、2、5、10。 | 本样本一致 |
| zero | DataFusion 报 Divide by zero，Doris 返回 0、10 和 NULL 三组。 | 错误语义不同 |
| overflow | DataFusion 报 Arithmetic overflow，Doris 回绕。例如 10 加 int64 最大值为 -9223372036854775799。 | 错误语义不同 |

H1401—H1404 核对实际 Arrow 列和协议列。Doris 定点字段的长度与小数位分别为 (25,4)、(24,3)、(18,7)，扣除符号与小数点后对应 (23,4)、(22,3)、(16,7)。计数列的协议 flags 为 0，不能证明非空。保持原合同不变。对两个未指定顺序的错误用例按行多重集核对已知差异，其他用例精确比较有序行。未将小样本去重结果视为精确算法证明。

H1405 默认结果预算为 10 行和 1024 字节，按解码后的值文本长度累计，NULL 计 1 字节。分别限制 1 行或 1 字节均返回错误，不交付部分结果。独立 `SELECT SLEEP(8)` 探针在 `query_timeout=1` 下返回 1105 HY000 `query timeout`。控制连接观察到工作连接 12 正在执行目标 SQL 后发出 `KILL QUERY 12`，工作连接返回 1105 HY000 `cancel query by user`，控制连接复查运行状态。复跑后 `docker ps -a` 无遗留容器。

## 首轮命令与结果

- `python3.14 scripts/check_specs.py` 检查 15 个切片。先用 `rustc --test --edition 2024 --emit metadata --out-dir .artifacts crates/metric-compiler/tests/doris_execution_parity.rs` 观察到 E0583 缺少 parity 模块。此单独编译也缺 Cargo 外部依赖。`cargo metadata --offline --format-version 1` 完成依赖解析。
- `cargo test --workspace --all-features --locked --test doris_execution_parity` 初版本地 3 项通过、1 项忽略。首次真实对照因计数列元数据失败，继续逐项执行后发现两个错误用例不一致。
- `cargo test --workspace --all-features --locked --test doris_execution_parity -- --include-ignored --nocapture` 最终 5 项回归通过，含显式运行的 Docker 用例。未知差异仍令命令失败。
- `DORIS_STRICT_PARITY=1 cargo test --workspace --all-features --locked --test doris_execution_parity -- --ignored --nocapture` 退出 101，准确列出以上五项不一致，不能计为语义通过。
- `python3 scripts/check.py` 退出 0。7 项工程测试、15 个切片规格检查、fmt、严格 Clippy、135 项 Rust 测试和 rustdoc 通过。默认忽略 1 个 Docker 测试，该测试已在前两条命令中显式执行。`git diff --check` 通过。

## 限制

只验证固定样本、单节点明细表和整数参数。未覆盖所有 JOIN、38 位边界、分布式执行、并发负载、传输字节或引擎内存上限。超时和取消使用控制探针，未验证 HTTP 断连。未运行本地补偿、丢失数据恢复、远端 CI、独立依赖审计、Druid、PrestoDB 或 Spark。生产不启用远端执行，012 的能力结论与证据等级保持不变。
