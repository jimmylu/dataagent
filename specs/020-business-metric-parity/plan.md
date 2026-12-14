# 020 实施计划

1. 在 `metric-cli/tests/fixtures` 下提供可直接编译的全局查询，用 `compile.rs` 和 `doris_sql_emitter.rs` 覆盖传输、错误、候选和零扫描。
2. 在 `metric-compiler/tests/parity/business.rs` 固定原始数据、各粒度查询及人工期望。共用同一批 Arrow 数值创建 MemTable 与临时 Doris 表，避免两份输入漂移。期望列独立于编译结果。
3. 复用 014 的本地执行、预算、协议验证及清理。维度升序并在第二维降序。独立验证分组空集、聚合溢出、NULL 和精确计数。对比业务样本不能证明所有数据等价。
4. 跑专项、Docker 差分及 `python3 scripts/check.py`，保存实际命令与结果。无新依赖，不开放生产远端执行。

## 人工基准

输入按各请求 catalog 列序排列，金额以元展示。消费查询使用请求中的全局投影，分组增加 `region` 或 `region, channel`，空集在分组前增加 `WHERE region > 99`。溢出用例分别对 `paid_orders`、`clicks` 加 int64 最大值。

```text
region channel order_id user_id paid unit_price quantity discount refund line_cost
1      1       101      7       1    10.25      2        0.50     NULL   12.00
1      1       101      7       1     4.50      1        NULL     0.50    3.00
1      2       102      8       1     5.01      1        NULL     NULL    4.00
2      1       103      7       1     8.00      2        NULL    16.00   10.00
2      2       104      9       0    99.00      1        NULL     NULL    1.00

region channel views clicks conversions spend revenue
1      1       100   6      2            5.01 12.00
1      1       100   4      0            5.04  8.10
1      2        50   1      0            1.00  0.00
2      1         0   0      0            NULL  NULL
2      2      1000  10      1            0.00  3.00
```

订单 101 两行只计一次。用户 7 跨区出现，全局支付用户 2 人。净额 `46.01 - 0.50 - 16.50 = 29.01`，毛利润 `29.01 - 29.00 = 0.01`，全局毛利率 `0.000345`，销量 6 件。广告全局 1250 次展示、21 次点击、3 次转化、花费 11.05、收入 23.10。CTR 为 `0.0168`，CPM 为 `8.84`。区域 1 渠道 1 的 CPC 为 `10.05 / 10`，舍入后为 `1.01`。
