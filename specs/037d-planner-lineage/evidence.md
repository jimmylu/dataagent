# 验证记录

2026-12-15，基线 `ec527ca`。旧实现遇到多余扫描索引时没有产生 `UnknownLineage`，`rejects_scan_drift` 首次失败，见 `.artifacts/037d-red.log`。

`cargo test --workspace --locked --all-features --lib --test analysis --test sql_source --test doris_execution_parity --no-fail-fast` 通过 146 项，忽略 4 项。后续把来源形态改为私有枚举，随 `python3 scripts/check.py` 复验，见[共同门禁](../037f-compile-baseline/evidence.md)。

- H3741 创建来源时将 catalog 索引、逻辑名和实际 `TableSource` 绑定。直接表的各分支只能复用同一来源。SQL 来源按引用顺序校验实例和表名，检查是否耗尽。故意注入缺失、额外、交换、重复绑定及错误表名，发射均失败。
- H3742、H3743 普通、排名、固定粒度和期末共用明细过滤。同期、滚动和累计保留各自历史范围。测试跨模式拒绝、投影交换、参数顺序和物理扫描次数。
- H3744、H3745 CTE 重复引用隔离，UNION 按列位置对齐。对照 SQL、参数和实际结果见 [037a](../037a-analysis-regression/evidence.md)。

实例身份只用于同一次编译产生的未优化计划，未将指针用作跨请求的相等性或授权依据。
