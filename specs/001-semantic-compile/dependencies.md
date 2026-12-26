# T1 计算基座选择与验证边界

## T1 补充核查（2026-12-12，UTC）

**独立审计仍未通过。** 更新到[RustSec 公告库 `9af89d8`](https://github.com/RustSec/advisory-db/commit/9af89d8dc6de67777f9d58b78106c8add835ea2b)后，原锁文件仍报3项 `unmaintained` 和3项 `yanked`。将 `serde`、`serde_core`、`serde_derive` 一起升至 1.0.230 后，撤回警告归零。默认配置的 `cargo deny` 仍因下列3项停维公告退出1。命令与回归结果见[验证证据](evidence.md)。

### 上游维护与版本

按 crates.io 发布记录和上游默认分支提交核对，以下五个项目近期均有开发或发布活动。表中日期取自上游提交，MSRV 取自锁定版本的注册表声明。项目活跃不保证继续为每个旧版本提供补丁。

| 项目及发布记录 | 锁定版本 | 核查时最新稳定版 | 锁定版 MSRV | 上游提交（2026 年） |
|---|---|---|---|---|
| [DataFusion](https://crates.io/crates/datafusion/versions) | 55.2.0 | 56.0.0 | 1.94.0 | [12-11](https://github.com/apache/datafusion/commit/9cc7d30f1bde1e6a71b97cdcdc37b364fea9bbe7) |
| [Arrow](https://crates.io/crates/arrow/versions) | 59.3.2 | 60.2.0 | 1.85 | [12-12](https://github.com/apache/arrow-rs/commit/362b68f37f4dafa62347b916c07e6feddf7f809c) |
| [sqlparser](https://crates.io/crates/sqlparser/versions) | 0.62.0 | 0.64.0 | 未声明 | [12-10](https://github.com/apache/datafusion-sqlparser-rs/commit/2883117f7c199c8b4dddfc5484337687770dc1ce) |
| [yaml-rust2](https://crates.io/crates/yaml-rust2/versions) | 0.13.2 | 0.13.2 | 1.85.0 | [11-21](https://github.com/Ethiraric/yaml-rust2/commit/7085bdd1b2d1ccf40278e0a334a26e129754ecd6) |
| [Serde](https://crates.io/crates/serde/versions) | 1.0.230 | 1.0.230 | 1.71 | [12-08](https://github.com/serde-rs/serde/commit/0233d417233589e5429d6235cacdb93d738d543a) |

### 仍受影响的路径

从 `metric-compiler → datafusion 55.2.0` 起列出代表性路径。三份公告均为 `informational = "unmaintained"`，未撤回且 `patched = []`。它们报告维护风险，未列出可修复该风险的版本。

| 锁定包 | 引入方式 | 公告与维护说明 |
|---|---|---|
| chrono 0.4.45 | DataFusion 直接依赖，Arrow 多个子包也使用 | [RUSTSEC-2026-0543](https://rustsec.org/advisories/RUSTSEC-2026-0543.html) 覆盖全部版本。0.4.46 已发布，但[上游仍标注停维](https://github.com/chronotope/chrono/commit/99a1d562396591b6b6785c976a902596aa1a0d27)。 |
| chrono-tz 0.10.4 | DataFusion 启用 `arrow/chrono-tz`，经 `arrow-array` 引入。`datafusion-functions` 也使用 | [RUSTSEC-2026-0555](https://rustsec.org/advisories/RUSTSEC-2026-0555.html) 与 [Chronotope 维护说明](https://github.com/chronotope/chrono/issues/1768)。 |
| humantime 2.4.0 | `object_store 0.13.2` 的必选依赖 | [RUSTSEC-2026-0542](https://rustsec.org/advisories/RUSTSEC-2026-0542.html) 与[上游停维说明](https://github.com/chronotope/humantime/commit/997ff566cc731e3ece5c792c8b83dd78e459f202)。 |

核对 [DataFusion 注册表依赖](https://index.crates.io/da/ta/datafusion)后确认，55.3.0 和 56.0.0 仍要求 `chrono`、Arrow 的 `chrono-tz` 特性及 `object_store`。[object_store](https://index.crates.io/ob/je/object_store) 的 0.13.2 和 0.14.2 均要求 `humantime`。项目已关闭 DataFusion 默认特性，单独添加 `jiff` 或 `time` 无法替换上述传递依赖。保留当前计算基座，待上游迁移或公告状态改变时复查依赖树、默认审计及语义验收。

## T6 本地依赖复核（2026-12-12）

`cargo audit`未安装。`cargo deny --frozen check advisories`使用cargo-deny 0.20.2默认配置和本地公告库`35cac1c`（2026-12-08），退出1。以下均为该离线快照的检查结果，未在线核查最新状态。

| 锁定包 | 检查结果 |
|---|---|
| chrono 0.4.45 | unmaintained，RUSTSEC-2026-0543 |
| chrono-tz 0.10.4 | unmaintained，RUSTSEC-2026-0555 |
| humantime 2.4.0 | unmaintained，RUSTSEC-2026-0542 |
| serde、serde_core、serde_derive 1.0.229 | 各有一项yanked警告 |

T6只为CLI测试复用已有tower，未更换第三方包版本。后续处理见本页开头的T1补充核查。

## 已选择

- DataFusion精确固定55.2.0，default-features=false，仅启用sql与recursive_protection，用于PG解析、类型化LogicalPlan及测试内存执行。
- Arrow与sqlparser使用DataFusion公开重导出，Cargo.lock实际解析Arrow 59.3.2、sqlparser 0.62.0。cargo tree分别反向查询未发现同名包版本歧义。
- 本地registry的Cargo元数据声明DataFusion MSRV为1.94.0、Apache-2.0许可；项目固定rustc 1.98.1。`cargo check -p metric-compiler --offline`已通过，用时2m32s。这证明此锁文件可在当前机器编译，不代表远端CI通过。
- 未引入Parquet、压缩和其他默认表达式feature；现阶段不需要数据文件读取或后端协议。

## T1 初选时的来源与限制

初选时版本元数据来自本地Cargo registry缓存及`cargo info datafusion --offline`。官方入口：[crate版本](https://crates.io/crates/datafusion/55.2.0)、[API文档](https://docs.rs/datafusion/55.2.0/datafusion/)、[源码仓库](https://github.com/apache/datafusion)。当时crates.io请求未取得有效响应，docs.rs访问被工具拒绝，因此选择缓存中的固定版本以获得可复现构建。在线复核结果见本页开头。

T1执行`cargo audit --version`时工具未安装。T6改用cargo-deny进行离线检查，结果见本页开头。

## 语义前提测试

`crates/metric-compiler/tests/datafusion_prerequisites.rs`覆盖PG名称折叠、SUM/COUNT输出类型及nullable、schema-only逻辑规划、同一计划的分组结果、解析递归上限，以及原生MEASURE缺失/源字段公开行为。

这些手写SQL探针使用EmptyTable验证依赖的规划行为。公开字段绑定和MEASURE展开由`semantic_compile.rs`中的业务测试覆盖。H109另从生产计划取出SchemaOnlySource，验证编译时扫描计数为零且显式扫描会失败。

原生整数SUM实测绕回：MAX+1返回MIN，原始溢出断言失败。新增checked_int64_sum表达式规则，将int64输入转为Decimal256(76,0)累加，再通过普通CAST转换回int64，超限返回转换错误；保留原始int64输出与NULL语义，不使用TRY_CAST掩盖溢出。该规则是内部精确累加策略，不开放Decimal请求类型，也不更改公开SUM合同。针对正溢出的原测试经适配后通过，额外回归覆盖空输入、NULL、边界值、抵消和分组负溢出。最终结果见evidence.md。

Decimal256累加仍为有限精度，不承诺无限行数/无限精度；以int64输入达到其76位上限需要超过10^57行，远超本切片可处理规模。后续执行引擎仍需查询行数和资源预算。

## 定义体YAML读取（T4a，2026-12-12）

- 选择yaml-rust2 0.13.2，default-features=false（不启用encoding，避免引入encoding_rs），只用其事件接口`Parser::next_token`。用途：读取metric_view定义体，并在事件层拒绝锚点、别名、tag、重复键和多文档。
- 在线核查（crates.io API，2026-12-12）：最新稳定版0.13.2发布于2026-11-21，此前0.13.1为2026-11-20、0.13.0为2026-09-11；MSRV 1.85.0，许可MIT OR Apache-2.0，仓库https://github.com/Ethiraric/yaml-rust2。直接依赖为arraydeque与hashlink。
- 未选：serde_yaml已标记deprecated；serde_yaml_ng（最近发布2024-05-26）与serde_norway（2024-12-21）基于unsafe-libyaml；serde-saphyr 3.0.0发布于2026-12-06，主版本刚发布且定义体只有五个字段，不需要serde映射层。
- 限制：只核对了crates.io的版本元数据，没有审阅上游issue或安全公告；`cargo audit`仍未安装。
