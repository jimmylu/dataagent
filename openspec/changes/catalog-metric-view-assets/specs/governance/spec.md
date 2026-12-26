# Spec Delta

## ADDED Requirements

### Requirement: 口径来源可审计
治理的审计 SHALL 记录每条成功的答案与查询记录的口径来源（metric_view 后端限定名与 `revision`（后端版本号）），SHALL 支持按口径来源检索，并 SHALL 能导出，导出内容 SHALL 含口径来源的发布时间（publication）；`denied` / `unauthenticated` 事件的 asset SHALL 为空。口径说明按纯文本转义展示、作为数据不作为指令（完整表述见 `genie-chat` 规格的「口径来源可见」）。

#### Scenario: 记录口径来源
- **WHEN** 一条成功的答案或查询记录产生
- **THEN** 审计记录包含口径来源：metric_view 后端限定名与实际使用的 `revision`

#### Scenario: 被拒或未认证的事件不带口径来源
- **WHEN** 一条答案或查询记录被拒绝（`denied`）或未认证（`unauthenticated`）
- **THEN** 该事件的 asset 为空，不带资产名与口径来源

#### Scenario: 无口径来源
- **WHEN** 记录来自不经 metric_view 的自由 SQL
- **THEN** 记录标为「无口径来源（自由 SQL）」

#### Scenario: 按口径来源检索
- **WHEN** 用户按某个 metric_view 的后端限定名或 `revision` 筛选审计记录
- **THEN** 列表只显示与该口径来源相关的记录

#### Scenario: 导出
- **WHEN** 用户导出审计记录
- **THEN** 导出内容包含口径来源字段（metric_view 后端限定名、`revision` 与发布时间 publication）；该次导出落一条 `data.export` 审计事件

#### Scenario: 过渡期标注
- **WHEN** 跨层合同尚未落地，记录来自平台现有冻结路径
- **THEN** 记录标为演示，不标口径来源，不作为口径依据

#### Scenario: 与后端审计的关联
- **WHEN** 用户查看一条平台侧记录
- **THEN** 页面只显示平台侧记录；它与后端执行审计的关联方式待数据架构师裁决（开放问题 O9）

### Requirement: 目录读取可审计
目录的各读取路径（列表、详情、版本、血缘、「被谁引用」、表资产）SHALL 落审计事件 `data.metadata.read`；读已发布 metric_view 口径结构与读指定 revision 的口径结构 SHALL 落 action `read_published_model`，按数据访问类处理（先落盘再返回，审计 sink 不可用时 fail-closed）；拒绝读取 SHALL 记 `denied` + `authz`；`denied` / `unauthenticated` 事件 SHALL 不带资产名与口径来源；审计导出 SHALL 落 `data.export`。口径卡片不单列为读取路径：口径明细随答案生成时读取一次，打开卡片不产生单独事件（见 `genie-chat` 规格的「口径来源可见」）。读取路径与页面行为的对应见 `data-catalog` 规格的「目录读取可审计」。

#### Scenario: 读取事件
- **WHEN** 目录的任一读取路径被调用
- **THEN** 审计落一条 `data.metadata.read` 事件；读口径结构（含指定 revision）时 action 为 `read_published_model`，读指定 revision 时事件带 revision

#### Scenario: 读取事件先落盘再返回
- **WHEN** 目录读取 metric_view 的口径结构
- **THEN** 审计事件先落盘再返回内容；审计 sink 不可用时拒绝读取（fail-closed），不静默放行

#### Scenario: 拒绝读取的记录
- **WHEN** 一次目录读取被拒绝
- **THEN** 审计记 `denied` + `authz`（不可见资产 `not_authorized`，可见但无读权限 `forbidden`）；该事件不带资产名与口径来源

#### Scenario: 未认证的读取
- **WHEN** 一次目录读取没有有效身份
- **THEN** 审计记 `unauthenticated`；该事件不带资产名与口径来源

#### Scenario: 审计导出
- **WHEN** 用户导出审计记录
- **THEN** 该次导出落一条 `data.export` 审计事件
