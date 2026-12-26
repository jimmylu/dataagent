# 014 实施计划

`crates/metric-compiler/tests/doris_execution_parity.rs` 负责测试入口，子模块负责数据、对照和隔离环境。基线取 013 的全量门禁。先写验收和失败测试，再实现辅助模块。使用 `cargo test --workspace --all-features --locked --test doris_execution_parity`，真实执行额外指定 `-- --ignored --nocapture`。最后运行 `python3 scripts/check.py`。

## 固定输入

同一张 `items` 表采用明细粒度。bucket、price、quantity、cost、buyer 为 BIGINT，amount 为 DECIMAL(12,3)。过滤 `cost >= 0`。

| bucket | price | quantity | cost | buyer | amount |
|---:|---:|---:|---:|---:|---:|
| 1 | 10 | 1 | 4 | 7 | 1.005 |
| 1 | 20 | 2 | 9 | 7 | 2.006 |
| 2 | 5 | 7 | 10 | 7 | NULL |
| NULL | -5 | 0 | 0 | 8 | -1.005 |
| 2 | 100 | 10 | -1 | 9 | 100.000 |

按 bucket 升序的价格分别为 16.6667、5.0000、NULL，全局 8.5000。全局金额合计 2.006，平均 0.6686667，去重人数 2。全局空集 SUM、AVG、价格为 NULL，人数 0。行级 `price / 2` 得 -2、2、5、10 四组。除零和最大整数加正数在本地应报错。

## 对照

以同一绑定计划的 `MemTable` 执行结果和人工预期为基准。MySQL 协议参数和值分离，定点数按十进制文本或系数核对。记录类型元数据原值和解释。取消及超时在独立慢查询上测试，禁止将控制探针作为业务差分。测试日志可重定向到 `.artifacts/`。

复验沿用原六组用例。增加 `bucket / quantity` 的 NULL 除零与正常截断、`price % quantity` 的模零、先溢出再抵消、乘法溢出和最小值除以 -1 或取余。最小值取余结果为 0，其余越界均须在执行时报错。增加三个计数变体及别名。原始协议比较独立保留，适配结果和所有错误用例一律严格比较。
