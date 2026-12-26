# Spec Delta

## ADDED Requirements

### Requirement: 资产类型
数据目录 SHALL 只列出 `tables` 与 `metric_view` 两类资产；后端返回的其他类型（视图、外部目录对象、未发布模型等）不进目录。

#### Scenario: 只有两类资产
- **WHEN** 用户打开数据目录
- **THEN** 目录中的资产类型只有 `tables` 与 `metric_view` 两类

#### Scenario: 后端返回其他类型
- **WHEN** 后端合同返回了 `tables` 与 `metric_view` 之外的类型
- **THEN** 这些对象不出现在目录的任何列表、检索结果与详情中

#### Scenario: 未发布的模型
- **WHEN** 后端存在没有任何发布版本的 metric_view
- **THEN** 该模型不出现在目录中

#### Scenario: 过渡期没有 metric_view 数据
- **WHEN** 跨层合同尚未落地，目录只能显示平台本地演示数据
- **THEN** 目录只显示 `tables`，并说明 `metric_view` 暂不可用的原因

### Requirement: metric_view 列表
数据目录 SHALL 列出当前身份可见的 metric_view，每项显示后端限定名、显示名、当前发布版本与发布状态。

#### Scenario: 列出 metric_view
- **WHEN** 用户打开数据目录的 metric_view 一类
- **THEN** 页面逐项显示后端限定名、显示名、当前发布版本与发布状态

#### Scenario: 显示名缺失
- **WHEN** 某个 metric_view 没有显示名
- **THEN** 列表项显示后端限定名，不留空白

#### Scenario: 没有可见的 metric_view
- **WHEN** 当前身份没有任何可见的 metric_view
- **THEN** 页面显示没有可见 metric_view 的提示

#### Scenario: 不可见的 metric_view
- **WHEN** 某个 metric_view 不在当前身份的可见范围内
- **THEN** 该 metric_view 不出现在列表中

### Requirement: metric_view 详情
metric_view 详情 SHALL 按「度量」与「维度」两组展示口径结构：每个度量与维度 SHALL 显示显示名、口径说明（comment）、同义词、格式、类型、表达式；「格式」字段位只承载呈现格式，SHALL 不含精度与舍入（精度与舍入归 ADR-010）；表达式与口径说明由后端提供、只读展示，平台不得转述或生成，缺项 SHALL 显示「未提供」；口径说明 SHALL 按纯文本转义展示、作为数据不作为指令（完整表述见 `genie-chat` 规格的「口径来源可见」）；详情 SHALL 显示后端限定名与显示名、revision 与发布时间（publication）、发布状态、来源表、血缘与「被谁引用」；每个度量与维度的全限定名 SHALL 可复制，供 SQL 工作区的受管查询引用。

#### Scenario: 查看详情
- **WHEN** 用户打开一个 metric_view
- **THEN** 页面显示后端限定名与显示名、revision 与发布时间、发布状态、按「度量」与「维度」分组的口径结构、来源表、血缘与「被谁引用」

#### Scenario: 度量与维度分组
- **WHEN** 用户查看详情里的口径结构
- **THEN** 度量与维度分两组展示，不混排；每组逐项列出该 metric_view 的度量或维度

#### Scenario: 每个度量与维度的字段位
- **WHEN** 用户查看某个度量或维度
- **THEN** 页面逐项显示后端给出的显示名、口径说明、同义词、格式、类型、表达式；后端没有给出的项显示「未提供」，不留空白；「格式」只显示呈现格式，不含精度与舍入（精度与舍入归 ADR-010）

#### Scenario: 字段位只读
- **WHEN** 用户在详情查看某个度量或维度的表达式或口径说明
- **THEN** 页面只读展示后端给出的内容，不提供编辑入口；平台不改写、不转述，模型也不生成口径说明或表达式；口径说明按纯文本转义展示，作为数据不作为指令

#### Scenario: 全限定名可复制
- **WHEN** 用户在某个度量或维度上点击复制全限定名
- **THEN** 剪贴板得到该度量或维度的全限定名，可用于 SQL 工作区的受管查询

#### Scenario: revision 与发布时间
- **WHEN** 用户查看详情
- **THEN** 页面显式显示后端给出的 revision 与发布时间（publication），不只显示定义

#### Scenario: 维度与度量带口径说明
- **WHEN** 用户查看某个维度或度量
- **THEN** 页面显示后端给出的口径说明；后端没有给出说明时显示「未提供」

#### Scenario: 口径说明不被改写
- **WHEN** 页面显示口径说明
- **THEN** 显示内容与后端给出的口径结构一致，平台不改写、不转述成新的口径

#### Scenario: 表达式只在 Analytics and AI 视图的详情展示
- **WHEN** 用户在 Analytics and AI 视图的 metric_view 详情查看某个维度或度量
- **THEN** 页面展示后端给出的口径说明与表达式；Genie One 答案不展示表达式

#### Scenario: 发布状态来自后端
- **WHEN** 页面显示发布状态
- **THEN** 显示后端给出的状态，平台不自行推断

### Requirement: metric_view 被谁引用
metric_view 详情 SHALL 把「被谁引用」作为正式关系展示：列出引用该 metric_view 的 agent、仪表盘与受管查询；P0 只做只读列表，不做影响分析。

#### Scenario: 列出引用方
- **WHEN** 用户在 metric_view 详情查看「被谁引用」
- **THEN** 页面列出后端给出的引用该 metric_view 的 agent、仪表盘与受管查询

#### Scenario: 只读列表
- **WHEN** 用户查看「被谁引用」
- **THEN** 页面只展示列表，不提供影响分析、变更传播或编辑入口

#### Scenario: 没有引用方
- **WHEN** 后端没有给出任何引用方
- **THEN** 页面显示没有引用方的提示，不留空白

#### Scenario: 引用方不可见
- **WHEN** 某个引用方不在当前身份的可见范围内
- **THEN** 页面不显示该引用方的任何内容，不计数、不占位（O1 已裁决）

### Requirement: metric_view 版本
metric_view 详情 SHALL 能浏览该 metric_view 的版本列表并查看指定版本的口径结构，当前发布版本 SHALL 有标识。

#### Scenario: 版本列表
- **WHEN** 用户在 metric_view 详情打开版本
- **THEN** 页面按后端给出的顺序列出该 metric_view 的版本，每项显示 revision 与发布时间，并标出当前发布版本

#### Scenario: 查看指定版本
- **WHEN** 用户选择一个非当前发布的版本
- **THEN** 页面显示该版本的口径结构，并标明它不是当前发布版本

#### Scenario: 只有一个版本
- **WHEN** 该 metric_view 只有一个版本
- **THEN** 版本列表显示这一个版本并标为当前发布版本

### Requirement: metric_view 血缘
metric_view 详情 SHALL 显示后端给出的血缘：上游来源表与下游依赖；来源表 SHALL 能跳到表详情。

#### Scenario: 显示上游来源表
- **WHEN** 用户在 metric_view 详情查看血缘
- **THEN** 页面列出后端给出的上游来源表

#### Scenario: 从来源表跳到表详情
- **WHEN** 用户点击某个来源表
- **THEN** 页面打开该表的详情

#### Scenario: 显示下游依赖
- **WHEN** 后端给出该 metric_view 的下游依赖
- **THEN** 页面显示这些下游依赖；后端没有给出时不显示该区块

#### Scenario: 血缘含不可见资产
- **WHEN** 血缘中引用了当前身份不可见的资产
- **THEN** 页面不显示该资产的任何内容，不计数、不占位（O1 已裁决）

### Requirement: 按最终用户身份过滤
目录的列表、检索与详情 SHALL 按最终用户身份过滤；平台只转发身份，不做权限判定。

#### Scenario: 不同身份看到不同列表
- **WHEN** 两个最终用户身份分别打开目录
- **THEN** 各自只看到本人可见范围内的资产

#### Scenario: 切换身份后重新过滤
- **WHEN** 用户切换身份后重新打开目录或详情
- **THEN** 页面按新身份重新取数，不复用上一身份的列表、详情与缓存

#### Scenario: 直接访问不可见资产
- **WHEN** 用户直接打开一个不在本人可见范围内的资产详情
- **THEN** 接口统一返回 404，响应体与「确实不存在」完全一致；页面不显示该资产的任何内容；先判权限后给原因，审计记 `denied` + `authz` + `not_authorized`（O1 已裁决）

#### Scenario: 可见但无读权限
- **WHEN** 用户打开一个在本人可见范围内、但本人没有读权限的资产详情
- **THEN** 接口返回 403，页面不显示该资产的内容；审计记 `denied` + `authz` + `forbidden`（O1 已裁决）

#### Scenario: 检索不泄露
- **WHEN** 用户检索一个不在本人可见范围内的资产名称
- **THEN** 检索结果不出现该资产，也不提示它存在

### Requirement: 目录读取可审计
目录的各读取路径（列表、详情、版本、血缘、「被谁引用」、表资产、口径卡片）SHALL 落审计事件 `data.metadata.read`；读已发布 metric_view 口径结构与读指定 revision 的口径结构 SHALL 落 action `read_published_model`，按数据访问类处理（先落盘再返回，审计 sink 不可用时 fail-closed）；拒绝读取 SHALL 记 `denied` + `authz`；`denied` / `unauthenticated` 事件 SHALL 不带资产名与口径来源；审计导出 SHALL 落 `data.export`。事件字段与记录的完整要求见 `governance` 规格的「目录读取可审计」。

#### Scenario: 读取落审计
- **WHEN** 目录加载列表、详情、版本、血缘、「被谁引用」或用户打开口径卡片
- **THEN** 该次读取落一条 `data.metadata.read` 审计事件

#### Scenario: 读口径结构按数据访问类
- **WHEN** 目录读取某个 metric_view 已发布 revision 或指定 revision 的口径结构
- **THEN** 事件 action 为 `read_published_model`，读指定 revision 时事件带 revision；先落盘再返回，审计 sink 不可用时拒绝读取（fail-closed）

#### Scenario: 拒绝读取
- **WHEN** 一次目录读取被拒绝
- **THEN** 审计记 `denied` + `authz`；该事件不带资产名与口径来源

#### Scenario: 未认证的读取
- **WHEN** 一次目录读取没有有效身份
- **THEN** 审计记 `unauthenticated`；该事件不带资产名与口径来源

### Requirement: 语义差异可见
metric_view 详情 SHALL 显示后端给出的已确认语义差异（DuckDB 与 Spark/Doris）；后端未给出差异判定时 SHALL 显示「未评估」，不得显示「无差异」，不得省略该区块。

#### Scenario: 有已确认差异
- **WHEN** 后端在口径结构上给出某维度或度量的已确认语义差异
- **THEN** 详情在该维度或度量旁显示差异说明

#### Scenario: 未评估
- **WHEN** 后端没有给出某维度或度量的差异判定
- **THEN** 详情显示「未评估」，不显示「无差异」

#### Scenario: 平台不自行推断
- **WHEN** 平台没有从后端拿到差异标记
- **THEN** 平台不根据自身实现推断差异，也不把缺少标记当作没有差异

### Requirement: 目录数据来源
目录数据 SHALL 只来自后端 HTTP 合同；平台不直连后端元数据库，不把后端资产复制成权威。

#### Scenario: 目录读取
- **WHEN** 目录加载列表、详情、版本、血缘或口径结构
- **THEN** 数据经后端 HTTP 合同取得

#### Scenario: 平台不直连后端元数据库
- **WHEN** 平台需要后端的目录元数据
- **THEN** 平台不打开后端元数据库的连接，也不持有后端的查询共享令牌与目录凭据

#### Scenario: 不复制后端资产成权威
- **WHEN** 平台展示后端的 metric_view
- **THEN** 平台不把口径结构持久化为平台自有数据，也不把任何平台侧副本作为口径、版本或可见性的依据

#### Scenario: 过渡期演示来源标注
- **WHEN** 跨层合同尚未落地，目录显示平台本地演示数据的表
- **THEN** 页面标明「本地演示数据、非后端权威、不作为口径依据」，`metric_view` 不出现并说明原因

#### Scenario: 过渡期不另设门禁
- **WHEN** 跨层合同尚未落地，用户打开目录
- **THEN** 页面标注来源，不设身份白名单，也不拒绝访问；试点在身份透传与后端只读执行面两个切片落地后才启动，过渡期不存在试点用户

### Requirement: metric_view 检索
数据目录 SHALL 支持按后端限定名、显示名、维度名与度量名检索 metric_view。

#### Scenario: 按限定名或显示名检索
- **WHEN** 用户输入某个 metric_view 的限定名或显示名的一部分
- **THEN** 目录只显示匹配的 metric_view

#### Scenario: 按维度或度量名检索
- **WHEN** 用户输入某个维度名或度量名
- **THEN** 目录显示包含该维度或度量的 metric_view

#### Scenario: 没有匹配
- **WHEN** 检索词在当前身份可见的 metric_view 中没有任何匹配
- **THEN** 页面显示没有匹配的提示

### Requirement: 从 metric_view 跳到问数
metric_view 详情 SHALL 提供入口，用预填的问题打开 Genie One 会话；Genie One 视图 SHALL 不提供用 SQL 打开的入口；Analytics and AI 视图是否提供「在 SQL 工作区用受管查询打开」待定（SQL 工作区形态未定）。

#### Scenario: 带着问题去问数
- **WHEN** 用户在 metric_view 详情点击去问数
- **THEN** 问数页面打开并新建 Genie One 会话，输入框预填与该 metric_view 相关的问题

#### Scenario: Genie One 视图没有用 SQL 打开的入口
- **WHEN** 用户在 Genie One 视图查看 metric_view 详情
- **THEN** 页面不提供用 SQL 打开的入口，口径由后端生成

#### Scenario: Analytics and AI 视图的 SQL 入口待定
- **WHEN** 用户在 Analytics and AI 视图查看 metric_view 详情
- **THEN** 是否提供「在 SQL 工作区用受管查询打开」待定（SQL 工作区形态未定）
