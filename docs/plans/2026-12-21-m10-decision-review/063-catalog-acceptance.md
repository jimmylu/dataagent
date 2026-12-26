# 063 目录验收：S1—S6

M10 决策评审包（[索引](README.md)）。063 状态为 `draft`，S1—S6"按推荐项实现、待 owner 确认"（`specs/063-catalog-acceptance/spec.md:27`）。字段含义见 [058 文件](058-schema-evolution.md)开头。

063 的六项都不改变 M10 导入覆盖的对象；它们决定验收的规模、阈值与交付方式。本切片没有改产品代码（`specs/063-catalog-acceptance/evidence.md:15`）。

## S1 规模数据集

- **决策**：规模验收用多大的数据集。
- **当前推荐**：按 M9 建议，1 万张表、每表 50 列、1 千个模型，外加一个可见少量资产的账号（`specs/063-catalog-acceptance/spec.md:31`）。
- **影响**：数据量约 50 万字段行；生成与测量在一台开发机上完成，不代表生产容量。
- **反对意见**：
  - 实测的"准入"用只接受连接并立即关闭的后端桩，准入请求以 502 `BACKEND_FAILED` 结束（`specs/063-catalog-acceptance/evidence.md:68`），所以 p95/p99 不含真实执行。
  - 外部目录同步的规模是另一组数字：059 用 50000 个两字段小对象（`specs/059-catalog-provider/evidence.md:79-93`），与 063 的数据集不可比。
  - M10 导入的规模（一次导入多少对象、耗时多少）没有测过。
- **不改会怎样**：规模数字只作容量讨论。
- **影响 M10 导入范围**：否。
- **难以回退**：否。
- **若改推荐会触及**：`crates/metric-cli/tests/catalog/acceptance/scale.rs`。
- **依据**：`specs/063-catalog-acceptance/spec.md:11,31`；`specs/063-catalog-acceptance/evidence.md:45-68`。

## S2 性能阈值

- **决策**：规模验收是否设通过阈值。
- **当前推荐**：不设通过阈值，只记录 p50/p95/p99、语句数与内存峰值（`specs/063-catalog-acceptance/spec.md:32`）。
- **影响**：数字用于容量讨论，不作为放行条件。
- **反对意见**：
  - 没有阈值就没有回归保护。063 之后任何改动让列表从 6 条语句变成 600 条也不会失败；结构性断言只有"列表语句数与页长无关"一条（`specs/063-catalog-acceptance/spec.md:18`）。
  - M10 导入会新增写入路径（导入写本地对象与映射），没有阈值时它的开销不可见。
  - 备选：把结构性指标（语句数、内存峰值）设为阈值，耗时仍只记录。
- **不改会怎样**：无阈值。
- **影响 M10 导入范围**：否。
- **难以回退**：否。
- **若改推荐会触及**：`crates/metric-cli/tests/catalog/acceptance/scale.rs`。
- **依据**：`specs/063-catalog-acceptance/spec.md:18,32`；`specs/063-catalog-acceptance/evidence.md:52`。

## S3 升级工具的交付方式

- **决策**：格式 5 升级工具是否随服务包交付。
- **当前推荐**：`catalog_upgrade` 随服务包交付为 `bin/catalog_upgrade`（`specs/063-catalog-acceptance/spec.md:33`）。
- **影响**：服务包多一个二进制；独立部署不再需要源码和 cargo。
- **反对意见**：
  - 服务包多了第三个二进制，客户端依赖树检查要跟着维护（`scripts/check_split.py`）。
  - 更关键的是：格式 5 之上还有四个可选 SQL 不在服务包里（`specs/063-catalog-acceptance/spec.md:23`）。独立部署装了升级工具，仍要用源码安装外部目录同步表；M10 的导入依赖这些表。
- **不改会怎样**：升级工具在包内；可选 SQL 仍需源码（见[索引的跨切片发现](README.md#跨切片发现)）。
- **影响 M10 导入范围**：否。
- **难以回退**：否。
- **若改推荐会触及**：`scripts/package_service.py:16,26-29,41`、`scripts/test_harness.py:99`、`crates/metric-catalog/examples/catalog_upgrade.rs`；测试 `crates/metric-cli/tests/catalog/acceptance/upgrade.rs`。
- **依据**：`specs/063-catalog-acceptance/spec.md:23,33,52`；`specs/063-catalog-acceptance/evidence.md:39`。

## S4 外部目录的故障模拟

- **决策**：故障隔离验收用什么模拟外部目录。
- **当前推荐**：用仓库内脚本化的 Unity Catalog 测试服务，不启动真实容器（`specs/063-catalog-acceptance/spec.md:34`）。
- **影响**：覆盖不可用、撤权与中止，不覆盖真实网络抖动；服务端只接受 `gravitino` 与 `unity` 两种 kind。
- **反对意见**：
  - 脚本化服务与真实产品的差异已在 060/061 的实测中暴露：列表分页、授权过滤、单页 4 MiB 上限。
  - "服务端只接受两种 kind"是配置层的白名单（`crates/metric-providers/src/config.rs:138-139`），M10 若新增适配器要改这里。
- **不改会怎样**：验收继续用脚本服务。
- **影响 M10 导入范围**：否。
- **难以回退**：否。
- **若改推荐会触及**：`crates/test-support/unity.rs`、`crates/metric-cli/tests/catalog/acceptance.rs`、`crates/metric-cli/tests/catalog/acceptance/isolation.rs`、`crates/metric-cli/tests/catalog/acceptance/observability.rs`、`crates/metric-providers/src/config.rs:138-139`。
- **依据**：`specs/063-catalog-acceptance/spec.md:12,34`；`specs/063-catalog-acceptance/plan.md:31`。

## S5 "采集进程中止"的含义

- **决策**：验收里"采集进程中止"指什么。
- **当前推荐**：同步是服务进程内的后台任务；让它停在对象列表阶段后杀掉服务进程，已提交快照与引用行不变，在途标记解除前不展示旧描述，租约到期后重新同步成功（`specs/063-catalog-acceptance/spec.md:35`）。
- **影响**：只验证事务边界，不验证长时间运行中的部分进度。
- **反对意见**：
  - 杀掉服务进程在容器化部署里是常态（滚动更新、OOM）。
  - 验收只覆盖"停在对象列表阶段"这一个位置；提交阶段（候选索引已封存、切换前）被杀没有覆盖。059 的接管靠 90 秒租约（`specs/059-catalog-provider/spec.md:180`）。
- **不改会怎样**：验收范围不变。
- **影响 M10 导入范围**：否。
- **难以回退**：否。
- **若改推荐会触及**：`crates/metric-cli/tests/catalog/acceptance/isolation.rs`、`crates/metric-catalog/src/sync/executor.rs`。
- **依据**：`specs/063-catalog-acceptance/spec.md:35`；`specs/063-catalog-acceptance/evidence.md:72`。

## S6 端到端正确性的环境

- **决策**：端到端正确性在什么环境上验收。
- **当前推荐**：本地 PostgreSQL 加 `apache/doris:all-in-one-4.1.3` 容器（`specs/063-catalog-acceptance/spec.md:36`）。
- **影响**：单次运行约数分钟；Doris 不进门禁。
- **反对意见**：
  - 端到端只覆盖"三行库存样例加第二张表"（`specs/063-catalog-acceptance/spec.md:9`）。
  - M10 的"从外部目录到可查询指标"需要一条新的端到端用例：外部 Metric View、评估、导入、绑定、发布、查询。当前验收没有这条路径的样本。
- **不改会怎样**：端到端验收保持现状。
- **影响 M10 导入范围**：否。
- **难以回退**：否。
- **若改推荐会触及**：`crates/metric-cli/tests/catalog/acceptance/end_to_end.rs`、`crates/test-support/doris.rs`。
- **依据**：`specs/063-catalog-acceptance/spec.md:9,36`；`specs/063-catalog-acceptance/evidence.md:30-35`。
