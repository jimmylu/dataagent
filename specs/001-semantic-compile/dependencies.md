# T1 计算基座选择与验证边界

## T6 本地依赖复核（2026-12-12）

`cargo audit`未安装。`cargo deny --frozen check advisories`使用cargo-deny 0.20.2默认配置和本地公告库`35cac1c`（2026-12-08），退出1。以下均为该离线快照的检查结果，未在线核查最新状态。

| 锁定包 | 检查结果 |
|---|---|
| chrono 0.4.45 | unmaintained，RUSTSEC-2026-0543 |
| chrono-tz 0.10.4 | unmaintained，RUSTSEC-2026-0555 |
| humantime 2.4.0 | unmaintained，RUSTSEC-2026-0542 |
| serde、serde_core、serde_derive 1.0.229 | 各有一项yanked警告 |

前三项为传递依赖，工具未给出可直接升级的修复版本。T1补充核查保留，后续需更新公告库，核查上游替代路径与serde可用版本后复跑审计和编译验收。T6只为CLI测试复用已有tower，未更换第三方包版本。

## 已选择

- DataFusion精确固定55.2.0，default-features=false，仅启用sql与recursive_protection，用于PG解析、类型化LogicalPlan及测试内存执行。
- Arrow与sqlparser使用DataFusion公开重导出，Cargo.lock实际解析Arrow 59.3.2、sqlparser 0.62.0。cargo tree分别反向查询未发现同名包版本歧义。
- 本地registry的Cargo元数据声明DataFusion MSRV为1.94.0、Apache-2.0许可；项目固定rustc 1.98.1。`cargo check -p metric-compiler --offline`已通过，用时2m32s。这证明此锁文件可在当前机器编译，不代表远端CI通过。
- 未引入Parquet、压缩和其他默认表达式feature；现阶段不需要数据文件读取或后端协议。

## 来源与限制

版本元数据来自本地Cargo registry缓存及`cargo info datafusion --offline`。官方入口：[crate版本](https://crates.io/crates/datafusion/55.2.0)、[API文档](https://docs.rs/datafusion/55.2.0/datafusion/)、[源码仓库](https://github.com/apache/datafusion)。本轮crates.io请求未取得有效响应，docs.rs访问被工具拒绝，因此不声称核实了最新release或当前维护状态。选择缓存中的固定版本以获得可复现构建；上线前仍需在线核查维护与安全信息。

`cargo audit --version`返回未安装命令，漏洞审计未执行。

## 语义前提测试

`crates/metric-compiler/tests/datafusion_prerequisites.rs`覆盖PG名称折叠、SUM/COUNT输出类型及nullable、schema-only逻辑规划、同一计划的分组结果、解析递归上限，以及原生MEASURE缺失/源字段公开行为。

这些测试是手写SQL探针；EmptyTable仅用于依赖规划验证，不是规格要求的scan即报错的生产provider。请求/响应DTO已建立，反序列化只负责形状校验；未知类型/profile保留给后续绑定器分类诊断。公开字段绑定或MEASURE自动展开尚未实现，H101—H110继续pending。

原生整数SUM实测绕回：MAX+1返回MIN，原始溢出断言失败。新增checked_int64_sum表达式规则，将int64输入转为Decimal256(76,0)累加，再通过普通CAST转换回int64，超限返回转换错误；保留原始int64输出与NULL语义，不使用TRY_CAST掩盖溢出。该规则是内部精确累加策略，不开放Decimal请求类型，也不更改公开SUM合同。针对正溢出的原测试经适配后通过，额外回归覆盖空输入、NULL、边界值、抵消和分组负溢出。最终结果见evidence.md。

Decimal256累加仍为有限精度，不承诺无限行数/无限精度；以int64输入达到其76位上限需要超过10^57行，远超本切片可处理规模。后续执行引擎仍需查询行数和资源预算。

## 定义体YAML读取（T4a，2026-12-12）

- 选择yaml-rust2 0.13.2，default-features=false（不启用encoding，避免引入encoding_rs），只用其事件接口`Parser::next_token`。用途：读取metric_view定义体，并在事件层拒绝锚点、别名、tag、重复键和多文档。
- 在线核查（crates.io API，2026-12-12）：最新稳定版0.13.2发布于2026-11-21，此前0.13.1为2026-11-20、0.13.0为2026-09-11；MSRV 1.85.0，许可MIT OR Apache-2.0，仓库https://github.com/Ethiraric/yaml-rust2。直接依赖为arraydeque与hashlink。
- 未选：serde_yaml已标记deprecated；serde_yaml_ng（最近发布2024-05-26）与serde_norway（2024-12-21）基于unsafe-libyaml；serde-saphyr 3.0.0发布于2026-12-06，主版本刚发布且定义体只有五个字段，不需要serde映射层。
- 限制：只核对了crates.io的版本元数据，没有审阅上游issue或安全公告；`cargo audit`仍未安装。
