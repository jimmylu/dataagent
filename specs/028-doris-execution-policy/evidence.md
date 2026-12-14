# 028 验收记录

2026-12-14，基线 `10e3aca`，本机 Darwin、Rust 1.98.1、DataFusion 55.2.0、mysql 28.0.4。无新增依赖。

## 基线与失败

- 使用 027 的 `target/debug/deps/doris_sql_emitter-15ee78676b14960f --quiet`、`target/debug/deps/doris_execution_parity-14e112da87ae932d --quiet` 和 `target/debug/deps/metric_doris-21dd497efe42d38c --quiet` 复跑，分别通过 22、11、3 项，默认忽略两个容器测试。
- `cargo test --workspace --all-features --locked --lib --test doris_sql_emitter --test doris_execution_parity` 重建依赖期间已加入失败测试。首次编译因缺少 `ItemsBinding`、`BoundReader`、`bind_items`、`emit_doris_for_table` 与策略模块失败，见 `.artifacts/028-baseline.log`。
- 本机 MySQL 9.2 客户端缺少 `mysql_native_password` 插件。改用临时容器内的 `mysql`，仅授予本库单表 SELECT 权限即可读取 `SHOW FRONTENDS`、`SHOW BACKENDS`、`DESC` 与 `information_schema.table_options`。`VERSION()` 为兼容版本 `5.7.99`，不作为构建证据。手工探针只验证元数据可见性。

## H2801—H2803 离线核对

同一 Cargo 专项命令复验通过 42 项，默认忽略 3 项容器测试。见 `.artifacts/028-focused.log`。

- `restricts_source_binding` 拒绝多段、引号、换行等不合法物理名，拒绝逻辑表改名、列顺序、类型及可空性漂移。
- `checks_plans_and_lineage` 通过全局、空集条件及分组计划。乘改加、常量变化、取消去重及排序反转无法复用许可。只用于过滤的 cost 与明细粒度同样需要依据。分组查询不使用 amount 和 buyer，允许缺少金额依据或已丢失买家键。
- `checks_runtime_facts` 拒绝无节点、多节点、离线节点、版本不符、时区与查询时限错误、去重改写开关异常、Decimal 精度与小数位漂移，以及非明细表。

## H2804 真实执行

`target/debug/deps/metric_doris-21dd497efe42d38c --ignored --nocapture --test-threads=1` 首次执行时三种结果正确。撤销唯一授权后，握手选库失败被归为 `Connection`，与预期 `Rejected(ReadBlocked)` 不符。改为先建立连接再显式 `USE readonly_lab`，保留原断言，另测仅有同库其他表权限的情况。见 `.artifacts/028-doris.log`。

`cargo test --workspace --all-features --locked --lib -- --include-ignored --nocapture --test-threads=1` 首轮复验中，两种撤权测试通过。UNIQUE 表返回 `MissingSourceFact`，旧只读测试另遇容器就绪超时，见 `.artifacts/028-retest.log`。临时库实测 `information_schema.table_options` 对 UNIQUE、AGGREGATE 分别返回 `UNI`、`AGG`。修正标记并增加目标模型与未知模型的分类测试。`cargo test --workspace --all-features --locked --lib -- checks_runtime_facts` 通过。

同一串行命令最终通过 11 项，包括两个容器测试。见 `.artifacts/028-final.log` 和[自动 SQL、参数、协议列及类型化结果](results.txt)。没有延长就绪时限。

- 本机 `apache/doris:all-in-one-4.1.3`，单 FE 与 BE 均为 `doris-4.1.3-rc02-7126cf65d96`。只读身份 `metric_reader`，UTC `+00:00`，查询时限 15 秒。回读物化视图改写、COUNT DISTINCT 转 Bitmap/HLL、Decimal256 均为 0。
- 逻辑 `items` 绑定到 `internal.readonly_lab.sales_detail`，同名空表无查询权限。全局加权价格 `decimal(23,4)` 得 8.5000，合计 `decimal(22,3)` 得 2.006，精确去重 `int64` 得 2。空集为 NULL、NULL、0。分组价格为 16.6667、5.0000、NULL。保留计数原始可空标记与逐行核对后的非空合同。
- 撤销表权限后，无库访问权限和只有其他表权限均得到 `ReadBlocked`。逐次重建同名表，金额改为 `(12,2)` 或 `(13,3)`、cost 改为可空均得到 `Schema`。UNIQUE 表得到 `DataLoss`。分组计划未使用金额，仍会检查完整物理表。

## 原有后端差分

`TZ=Pacific/Auckland DORIS_STRICT_PARITY=1 target/debug/deps/doris_execution_parity-14e112da87ae932d --ignored --nocapture` 通过。DataFusion 与本机 Doris 的 81 个自动候选适配后全部匹配，含 13 个预期执行错误。37 个原始非空标记差异单独保留。取消与超时探针通过。见 `.artifacts/028-parity.log`。这是原候选生成与执行的回归，未将其余计划加入许可。

## 工程检查

修正表模型分类后再次运行 `python3 scripts/check.py`，六项命令退出码均为 0。Python 工程测试通过 7 项，29 个切片规格无错误。格式、Clippy、205 项 Rust 测试、文档构建通过。默认忽略的 3 项容器测试均已另行执行通过。见 `.artifacts/028-check-final.log` 和 `.artifacts/check.log`。

## 限制

仅核对本机固定构建和三个已验证计划。上游明细和原始值保真依赖部署侧声明。元数据检查与 SELECT 之间没有并发 DDL 隔离，同结构替表或历史数据损失无法单靠元数据识别。未执行远端 CI、远程部署、本地补偿及多引擎验证。CLI、HTTP 查询入口仍未开放。
