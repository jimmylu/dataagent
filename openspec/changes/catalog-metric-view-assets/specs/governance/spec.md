# Spec Delta

## ADDED Requirements

### Requirement: 口径来源可审计
治理的审计 SHALL 记录每条答案与查询记录的口径来源（metric_view 后端限定名与 `revision`（后端版本号）），SHALL 支持按口径来源检索，并 SHALL 能导出。

#### Scenario: 记录口径来源
- **WHEN** 一条答案或查询记录产生
- **THEN** 审计记录包含口径来源：metric_view 后端限定名与实际使用的 `revision`

#### Scenario: 无口径来源
- **WHEN** 记录来自不经 metric_view 的自由 SQL
- **THEN** 记录标为「无口径来源（自由 SQL）」

#### Scenario: 按口径来源检索
- **WHEN** 用户按某个 metric_view 的后端限定名或 `revision` 筛选审计记录
- **THEN** 列表只显示与该口径来源相关的记录

#### Scenario: 导出
- **WHEN** 用户导出审计记录
- **THEN** 导出内容包含口径来源字段

#### Scenario: 过渡期标注
- **WHEN** 跨层合同尚未落地，记录来自平台现有冻结路径
- **THEN** 记录标为演示，不标口径来源，不作为口径依据

#### Scenario: 与后端审计的关联
- **WHEN** 用户查看一条平台侧记录
- **THEN** 页面只显示平台侧记录；它与后端执行审计的关联方式待数据架构师裁决（开放问题 O9）
