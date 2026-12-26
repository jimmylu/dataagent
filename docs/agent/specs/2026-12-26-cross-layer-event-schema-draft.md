# 跨层事件 schema 草案（可观测 + 审计统一）

> 用途：平台工程侧主笔的**规格草案**，供安全与治理工程师、项目经理、数据架构师会签。**只写文档**：不改代码、不改 workflow、不动任何外部状态。
> 基线：本工作区 `jimmylu/docs-spec-drafts-data` @ `5412fa8`（Merge PR #7）。
> 现状来源：`/tmp/platform-metricview-gate-report.md` 第 7 节（已核实）；本文引用的 `文件:行号` 均在本基线复核过。
> 写法约定：**【事实】**＝本基线代码直接读到；**【推断】**＝由事实推出、未执行验证；**【待裁决】**＝需要人定，不在本草案里替 owner 决定；**【已裁决】**＝项目经理 2026-12-26 已定（见 §7.1）；**【已定（安全侧）】**＝安全与治理工程师 2026-12-26 已定（见 §7.2）；**【待会签】**＝仍待安全与治理工程师或数据架构师会签（见 §7.3）。
> 相关文档：`docs/decisions/007-process-and-mode-boundaries.md`（ADR-007，草案）、`docs/PROJECT.md`、`specs/063-catalog-acceptance/spec.md`（H6305）、**安全侧交付物（未入库）**：审计统一草案与授权冻结退役草案（安全与治理工程师主笔，**路径待入库**；本文只引用其结论，不代写、不搬运）。
> 修订记录：2026-12-26 按**项目经理裁决**修订（裁决 1—6 落到 §3.1 字段表、§3.2、§3.3、§3.4、§4.1、§6.1、§6.3、§6.4、§7.1）。裁决 7—10 与两条补充落在同批的 `docs/agent/specs/2026-12-26-metric-definition-freeze-gate-draft.md`。**仍待安全与治理工程师、数据架构师会签的项保留为待会签，见 §7.2、§7.3。**
> 修订记录（第二轮）：2026-12-26 吸收**安全与治理工程师的 9 项安全要求 + H6305 命名检查**（落到 §3.1 新增字段、§3.3、§3.4 迁移记录、§3.5、§4.3、§4.4、§5.2、§5.3、§5.4、§5.5、§6.1、§6.2、§7.2）。**仍待会签项见 §7.3。** 安全侧后续独立交付 `config/audit/event-vocabulary.json`，本文只引用、不代写内容。
> 修订记录（第三轮）：2026-12-26 按**数据架构师的 5 项语义裁决与两条必改**修订（对应冻结门禁草案的第四轮）。裁决 1（`metric_source` 五取值、`authoritative` 规则、冻结按字段 / 口径归属按内容）落到 §3.1、§3.4、新增 §3.6、§4.1；裁决 2（`asset.version` 后端权威、`version_source` 三取值含 `backend_partial`、新增 `query_id` 与 `action`、`error_code` 举例、`sql_ref.asset_ref` 轻量引用）落到 §2、§3.1、§3.4、§3.6、§5.2、§5.3；裁决 5（与 ADR-009 的边界）落到 §8。**必改二**：本文引用的两份安全侧草案在本分支不存在，已改为「安全侧交付物（未入库），路径待入库」，**不代写、不从别处搬运**（第 6 行、§3.3、§8）。§7.3 的数据架构师项相应缩减。**双签口径不变**：产品负责人 + 数据架构师（项目经理裁定）。
> 修订记录（第四轮）：2026-12-26 按 **ADR-009（`docs/decisions/009-conflict-detection-and-version-negotiation.md`，草案，数据架构师主笔，分支 `jimmylu/docs-adr-009-conflict-detection` @ `61f60b6`/`092af98`，未推送）**对齐——① **实现状态统一标注为「草案，尚未实现」**（本文未合入 main；`config/audit/event-vocabulary.json` 等安全侧交付物未入库；本文所有字段、日志、指标端点、correlation 传递路径均为待实现），落到新增的「实现状态」块与 §0；② **跨层检测的前置口径对齐**（ADR-009 决策 7）：**跨层检测待前置满足后启用**（前置＝跨层合同 v0.1 定稿含口径只读端点 + metric_view 作为一类资产进目录），**过渡期只做平台侧自检**，落到 §3.6、§4.1、§5.2、§8；③ **L0/L1/L2 命名冲突消歧**：本文的 L0/L1/L2 是**留存层级**（保留），ADR-009 的检测分级**已改为不编号的全称「平台侧自检」「跨层检测」**（本条按第七轮裁决改写，见 §5.2）。
> 修订记录（第五轮）：2026-12-26 按**安全与治理工程师的基线更正与三条发现**修订——① **授权调用点基线更正为 16 处**（不是 12 处；12 是入口路径数），键为「文件 + 所在符号 + 被调用者」、**不含行号**，口径用**集合相等**（增减都失败，**减少同样是失败**），落在同批冻结门禁草案；② **扫描类门禁遇到无法解析的文件必须判失败**（不得静默跳过），并写明解析器版本必须与 `requires-python` 一致；③ **新增「判定原因」字段** `decision_reason`（guard 判定原因本身）与 `decision_class`（授权类 vs 校验类的可还原分类），落到 §3.1、§3.3、§3.4、§3.5、§5.5、§7.2、§7.3——根因事实：`src/genie/api/queries.py:12-17` 的 `_refusal` 只按 `exc.table in catalog` 分流，**丢弃了 `SqlGuardError.reason`**，导致 `UNKNOWN_TABLE` 混装 `not_available`（授权）与 `unknown_table`（校验）、`FORBIDDEN` 混装 `not_authorized` 与 `not_available`；④ **引用安全侧已交付的词表与不变式**（`config/audit/event-vocabulary.json`、`config/audit/code-mapping.md`、`tests/test_audit_vocabulary.py`、**INV-11**），**删除本草案自拟的 `error_class` 子类初值表**（取值集合一律以词表为准，不另立一套）；已核对这三个文件**在本分支不存在**，按前几轮做法写成「安全侧交付物（未入库），路径待入库」，不代写、不搬运。
> 修订记录（第六轮）：2026-12-26 按 **owner 定位裁定与安全侧三项裁决**修订——① **owner 已确认 metric_view 定位**（定义与裁决唯一在后端 metric_view；装配与提示词注入在智能体与平台层；平台不得另建口径定义、不得把后端资产复制成权威），落到 §3.6 新增块，**只改定性、不改判据**（`metric_source` 五取值、`authoritative` 规则、「唯一权威 = `backend_published_model` + `asset.version` 齐备」全部不变）；全文检索未发现把该定位写成「待确认 / 待评估 / 待 owner 确认」的表述。② **`action` 撞 H6305：采纳 ①，不采纳 ②**——平台原始 `action` **只留在平台侧事件存储与平台日志**，**不进入后端审计读出，也不进入任何被 H6305 断言覆盖的序列化输出**；**跨层只传 `event_type`**（受控词表值，**INV-10** 保证不含黑名单子串）；**不为字段命名放宽黑名单**；若将来要动 H6305，**前提是先有字段级白名单**（审计读出只序列化枚举出的字段），黑名单保留做值级兜底——**那是后端规格变更，走 `specs/` 并与 Rust 平台后端工程师会签，不在本次**；落到 §3.1 `action` 行、§5.5 末段、§7.3 第 8 项。③ **读 agent 定义必须进审计**（`agent.get_definition` / `agent.update_definition` 这类读定义动作，**实测可复现的越权读取**，泄露可信资产 SQL 与 `column_values`），词表新增事件类型 **`product.resource.read`**（**安全侧已并入 revision 2**），本文只引用、不代写；落到 §4.3 补充块。④ **`semantic_parts` 取值现在就改**（`select-list` → `projection-list`，基线新建、无兼容负担）、**INV-10 定为大小写不敏感**——落在同批冻结门禁草案 §1.5、§3.2。
> 修订记录（第七轮）：2026-12-26 按**项目经理对 D 档的追加裁决（L 命名按全称引用）**修订——本文的**留存层级保留 L0 / L1 / L2**（安全侧 12 项裁决已按「L1 原文留存」定稿，改动会波及已交付文本与不变式编号，**本轮不改留存层命名**）；ADR-009 的检测分级**已由数据架构师改为不编号的全称「平台侧自检」「跨层检测」**，**§5.2 消歧规则加一句「检测分级不使用 L 编号，引用时写全称」**，并把 §0、§3.6、§4.1、§8 与第四轮修订记录里「检测 L1 / 检测 L2」的写法全部改为全称。**本文不改 ADR-009 正文**（改名提交已落地于分支 `jimmylu/docs-adr-009-conflict-detection` @ `8138345`，未推送）。
> 修订记录（第八轮）：2026-12-26 按**安全侧词表 revision 4** 对齐不变式编号——**机器不变式一律按 INV-01—INV-13 引用**（词表 `vocabulary_version` 1、`revision` 4、13 条不变式），**删除本草案自拟的 1—6 条编号**、不改名；本文侧语义要求保留但**不编号**。**引用说明补 revision 4 的来历**：INV-01—INV-04 是双向的，无码错误面配不出合法 `outcome`；INV-06 澄清为「`unclassified` 可与任一非 success 的 `outcome` 并存，此时豁免 INV-01—INV-04 的 `outcome ⇒ error_class` 方向」；**编号不变**。**已知机器形态按安全侧文本引用**：**INV-09** `when {field: metric_source, prefix: platform_} ⇒ authoritative = false`（**无类别限制**，已从「仅数据访问类」扩到所有类别）、**INV-10** 黑名单子串匹配大小写不敏感、**INV-11** 归属校验失败必须记 `denied` + 授权类即使对外仍返回 404、**INV-13** `when {field: authoritative, equals: true} ⇒ {metric_source: backend_published_model, version_source: backend}`。**词表与校验测试未入库**（安全侧工作区 `sec-authz-audit`、分支 `jimmylu/sec-authz-audit`，尚未提交）：`tests/test_audit_vocabulary.py` 本机 **9/9 通过**；`config/audit/code-mapping.md` **仍在收尾**（无码错误面按来源填 `outcome`、后端 `CONFLICT` 映射为 `conflict`、HTTP 兜底补规则），**哈希随后报**——按「**待安全侧交付**」写，**不写具体哈希、不写行数**（原写法里的映射行数与通过数已删除，不再写具体数字）。落到 §3.3 词表归属段、§3.4 迁移记录、§3.5、§0 第 13 行、§7.2 第 8 项。**第九轮更正**：本条引用的 `revision` 4、「13 条不变式」与「INV-01—INV-13」**已按安全侧最新答复更新为 `revision` 7、按 INV 编号引用且不再断言条数**（`revision` 4 的「子类初值」是**码**的清单、不是类名清单），见第九轮修订记录。

> 修订记录（第九轮）：2026-12-27 按**项目经理对 §7.3 的六项裁决**与**本轮更正**修订——① **401 与授权子类边界**：**401 记 `outcome = unauthenticated` + `error_class = authn`（身份未认证）；403 与用 404 掩盖的授权拒绝记 `outcome = denied` + `error_class = authz`（已认证但无权）；两者不得混**；② **30/180 天不分档**（维持 L1 原文 30 天、L0 事件 180 天，**试点前复核一次**）；③ **SSO 审计角色待身份切片（SSO 落地）定义**，草案**只留角色名与权限位占位**、不写成已定；④ **`guard_pass_backend_rejected_total` 采纳为指标**（guard 放行但后端拒绝）；⑤ **`unclassified` 归零计划**：与 `lossy_code` 同类——**试点前 `unclassified` 计数必须为 0**，过渡期允许存在但必须计数并有归零计划；⑥ **`decision_class` 采纳为独立字段**（不折叠进 `error_class`）、平台 `_refusal` 丢弃 `exc.reason` 的修复**归属 item 57（含工具路径）**、**后端 `actor` 本轮不改名、用 `actor{kind}`**、**item 41 排期在身份透传之前**（已裁）；**日志外发第三方需批准保持为约束，不改**。**更正（安全侧最新答复）**：`authn` / `authz` **已在词表内**——`config/audit/event-vocabulary.json` **`revision` 7** 的 `error_class` 是六个**类名**（`authz`＝`not_authorized` / `not_available` / `forbidden`；`authn`＝`missing_identity` / `unknown_identity` / `credential_invalid`；`validation` / `state` / `execution` / `unclassified`）；此前引用的「`revision` 4 子类初值」是**码**的清单、不是类名清单，且 `policy_blocked` 已在 revision 6 移除——**本文引用从 revision 4 全部更新为 `revision` 7、不再断言不变式条数**（第八轮修订记录与 §0 第 16 行、§3.4 迁移记录里残留的 revision 4 / 13 条不变式按本条更正），并与 **INV-01（`denied ⇔ authz`）**、**INV-02（`unauthenticated ⇔ authn`）** 一致；**INV-06 只豁免「`outcome ⇒ error_class`」这一个方向**，且 `error_class = unclassified` 仍要求 `outcome` 属于非 success 的 `allowed_outcomes`。**只读核查（不改代码）**：仓库内**不存在无码 401**（平台 4 处、后端 3 处均带 `error.code`），潜在无码面是平台 legacy 路径上的框架层响应，处置为记 `unauthenticated` + `unclassified` 并**按 INV-12 补码**（安全侧在 `code-mapping.md` §6.1 补一行）。**`code-mapping.md` 保持「待安全侧交付」，入库后做一次引用核对（INV 编号与机器形态照抄、不改写）**。落到 §3.1、§3.3、§3.4、§3.5、§4.3、§4.4、§5.2、§6.2、§7.2、§7.3.1、§7.3.2、§0 第 17 行。

> 修订记录（第十轮）：2026-12-27 按**项目经理第十五轮对冻结例外登记的裁决**（落在同批的 `docs/agent/specs/2026-12-26-metric-definition-freeze-gate-draft.md` §3.8 与 §8.12；**安全与治理工程师复核中**）对齐本文——① **本文不新增字段、不改枚举取值**：`outcome = rejected` 与 `error_class = state` 已在 §3.1 引用的词表取值内，**`schema_version` 不变、无迁移记录**；② **冻结门禁在运行时写路径拒绝已冻结条目的写入**（例如再写 `synonyms.销售额`）**必须写事件**，按 **INV-15** 记 **`outcome = rejected` + `error_class = state`（`invalid_state`）**——冻结是状态闸门、不是主体授权判定，**主体无写权限才是 `denied` + `authz`**；`invalid_state` 的字段归属与 INV-15 机器形态**以安全侧词表为准，本文不代写、不自造取值**（INV-15 目前只在未合入的 `openspec/changes/catalog-metric-view-assets` @ `f6a0fb5` 被引用）；落到 §4.3 拒绝行；③ **会签记录与冻结例外登记属冻结门禁侧的机器判定，不进事件层、不进任何被 H6305 断言覆盖的序列化输出**（与 §5.5 末段同类口径）；**签署记录格式**（change 的 `approvals/` 下正好两个文件、`role` 与 `signer` 两个独立字段、`conclusion` 只有 `approved` 通过、`date` 为 ISO 8601 日期、`ref` 指向 change 目录内的 owner 裁决记录文件、**PR 描述不算记录**）**不产生事件**；④ **冻结门禁拒绝仍按安全要求 9 进审计**（含例外到期、`expires_when` 求值失败、会签未通过导致的门禁失败），**本轮不改变该口径**。落到 §0 第 18 行、§4.3、§8。

---

## 0. 结论速览

| # | 结论 | 性质 |
|---|---|---|
| 1 | 两侧都没有 correlation id、结构化日志、`/metrics`；平台有最终用户身份但无资产版本，后端有资产名与版本但无最终用户身份 | 事实 |
| 2 | 统一 schema 共 34 个字段，其中十余个在过渡期必须显式标注「缺失来源」或占位值，而不是留空或猜测 | 建议 |
| 3 | 后端 `outcome` 把「结果」与「错误码」混在一列，平台 `result` 只有 success/failure；统一后必须拆成 `outcome` + `error_class` 两栏，否则拒绝无法分类 | 事实 + 建议 |
| 4 | 「最终用户」与「执行者」必须分两栏：平台 `actor` 是最终用户（自报 `X-User-Id`），后端 `actor` 是目录服务身份，同名不同义 | 事实 |
| 5 | SQL 文本两侧策略相反（后端 H6305 禁止、平台保留）；建议事件层只放不可逆摘要 + 资产引用，原文只留在平台侧受控留存，并写明这是取舍不是无损方案 | 建议 |
| 6 | H6305 的脱敏断言是子串黑名单（含 `SELECT`、`definition`、`temporary`、`orders`），新增字段名与枚举值必须避开这些子串，否则门禁会红 | 事实 + 约束 |
| 7 | correlation id 必须是 canonical UUID v4：后端两条查询路由都强制 v4 + RFC4122 + `to_string() == raw`，非规范写法直接 400 | 事实 |
| 8 | 最小可行实现顺序里 1—6 步纯平台侧可独立落地；后端加列、跨层透传属于后端切片，需与安全会签同批 | 建议 |
| 9 | 已按项目经理 2026-12-26 裁决修订：版本策略、权威面、MVP 排期、correlation id 走方案 B、`actor` 本轮不改名、平台资产版本本轮不补齐；已裁决项见 §7.1，版本与迁移规则见 §3.4 | 已裁决 |
| 10 | 已吸收安全与治理工程师 2026-12-26 的 9 项安全要求与 H6305 命名检查：指纹用 HMAC-SHA256 + 每部署密钥、L1 留存边界与 30/180 天、拒绝事件不带对象全名、身份切换 `session_ref`/`session_source`、`header-demo` 落 `end_user` 的四条与机器不变式、审计写入可靠性三类、`/metrics` 管理监听与日志分离、词表与机器不变式、422/401/403/5xx 进审计；已定项见 §7.2 | 已定（安全侧） |
| 11 | 已按数据架构师 2026-12-26 的语义裁决修订：`metric_source` 五取值与「唯一权威 = `backend_published_model` + `asset.version` 齐备」、`unknown` 不得与 `authoritative: true` 并存、退役后两个平台取值必须为 0 事件但**不得删枚举**；`asset.version` 产生方改为后端权威、平台恒填 `version_source: missing` 且不得自造版本、新增 `version_source: backend_partial`；字段表补 `query_id` 与 `action`；`error_code` 保留后端实际错误码；`sql_ref.asset_ref` 明确为轻量引用、不得用于 L2 口径解释；规则见 §3.6 | 已裁决（数据架构师） |
| 12 | **实现状态：草案，尚未实现**（与 ADR-009 统一标注）。本文未合入 main；`config/audit/event-vocabulary.json` 与安全侧交付物**未入库**；本文所有字段、结构化日志、`/metrics` 端点、correlation id 传递路径都是**待实现**，不是当前已生效的行为。**跨层检测按 ADR-009 决策 7 对齐**：**跨层检测**待前置满足后启用（跨层合同 v0.1 定稿含口径只读端点 + metric_view 进目录），**过渡期只做平台侧自检**；本文的**留存层 L0/L1/L2 保留**，ADR-009 的检测分级已改为**不编号的全称「平台侧自检」「跨层检测」**，**检测分级不使用 L 编号、引用时写全称**（§5.2） | 事实 + 约束 |
| 13 | **拒绝性质必须可还原**：新增 `decision_reason`（guard 判定原因本身）与 `decision_class`（授权类 vs 校验类的可还原分类）；`error_class` **必须由 `decision_reason` 推导、不得由 `error_code` 推导**（`error_code` 混装）；`outcome != success` 时两者必须非空；授权拒绝优先于其他失败的不变式仍然成立；**INV-11**：归属校验失败必须记 `denied` + 授权类，即使对外仍返回 404。取值集合与不变式编号一律以安全侧词表为准（**按安全侧词表的 INV 编号引用，第九轮起引用 `revision` 7，不断言条数**），**本草案自拟的 `error_class` 子类初值表与自拟不变式编号均已删除** | 已定（安全侧） |
| 14 | 已按 **owner 定位裁定与安全侧三项裁决**修订：**owner 已确认 metric_view 定位**——定义与裁决唯一在后端 metric_view，装配与提示词注入在智能体与平台层，平台不得另建口径定义、不得把后端资产复制成权威（§3.6，只改定性不改判据）；**`action` 撞 H6305 采纳 ①、不采纳 ②**——平台原始 `action` 只留在平台侧事件存储与平台日志，不进后端审计读出、不进任何被 H6305 断言覆盖的序列化输出，跨层只传 `event_type`（INV-10 保证不含黑名单子串），不为字段命名放宽黑名单（§3.1、§5.5、§7.3 第 8 项）；**读 agent 定义必须进审计**，词表新增 `product.resource.read`（安全侧已并入 revision 2，本文只引用，§4.3） | 已裁决（owner + 安全侧） |
| 15 | 已按**项目经理对 D 档的追加裁决**修订命名消歧：本文的**留存层 L0 / L1 / L2 保留不变**（安全侧 12 项裁决已按「L1 原文留存」定稿，改动会波及已交付文本与不变式编号）；ADR-009 的检测分级已由数据架构师改为**不编号的全称「平台侧自检」「跨层检测」**，**检测分级不使用 L 编号，引用时写全称**；本文与同批草案不再出现「检测 L1 / 检测 L2」写法，引用检测分级一律写全称、引用留存层级一律写「留存层 L0 / L1 / L2」，两者不得混用。**本文不改 ADR-009 正文**（改名提交已落地于分支 `jimmylu/docs-adr-009-conflict-detection` @ `8138345`，未推送）。见 §5.2、§3.6、§4.1、§0、§8 | 已裁决 |
| 16 | 已按**安全侧词表的 INV 编号**对齐（**第九轮引用更新为 `revision` 7**）：**机器不变式一律按 INV 编号引用**（`config/audit/event-vocabulary.json`，安全侧交付、未入库），**不断言不变式条数**，**本草案自拟的 1—6 条编号已删除**、不改名；引用说明补不变式的来历（INV-01—INV-04 双向、INV-06 豁免 `outcome ⇒ error_class` 方向，编号不变）与已知机器形态（**INV-09** `metric_source` 前缀 `platform_` ⇒ `authoritative = false`，**无类别限制**；**INV-10** 黑名单匹配大小写不敏感；**INV-11** 归属校验失败记 `denied` + 授权类；**INV-13** `authoritative = true` ⇒ `backend_published_model` + `version_source: backend`）。**词表与校验测试未入库**（安全侧工作区 `sec-authz-audit`、分支 `jimmylu/sec-authz-audit`，尚未提交），`tests/test_audit_vocabulary.py` 本机 9/9 通过；`code-mapping.md` 仍在收尾、按「待安全侧交付」写，**不写具体哈希、不写行数**。（第九轮补 **INV-01** `denied ⇔ authz`、**INV-02** `unauthenticated ⇔ authn`、**INV-06** 只豁免 `outcome ⇒ error_class` 方向、**INV-12** 无码错误面必须补码，见 §3.5）见 §3.3、§3.4、§3.5、§7.2 第 8 项 | 已定（安全侧） |
| 17 | 已按**项目经理对 §7.3 的六项裁决**（2026-12-27）与安全侧 `revision` 7 更正修订：**401 记 `unauthenticated` + `authn`、403 与用 404 掩盖的授权拒绝记 `denied` + `authz`，两者不得混**（与 INV-01 / INV-02 一致，`authn` / `authz` **已在词表 revision 7 内**，不是词表外取值）；**30/180 天不分档**、试点前复核一次；**SSO 审计角色待身份切片定义**（只留角色名与权限位占位）；**`guard_pass_backend_rejected_total` 采纳为指标**；**`unclassified` 与 `lossy_code` 同类、试点前计数必须为 0**（INV-06 只豁免 `outcome ⇒ error_class` 方向）；**`decision_class` 采纳为独立字段**、`_refusal` 修复归属 **item 57（含工具路径）**、后端 `actor` 本轮不改名用 `actor{kind}`、**item 41 排期在身份透传之前**；**日志外发第三方需批准保持为约束**。**只读核查结论**：仓库内**不存在无码 401**（平台 `src/genie/api/common.py:152`、`:156`、`src/genie/api/app.py:132`、`src/genie/actions/registry.py:207`；后端 `crates/metric-api/src/catalog.rs:105`、`:234`、`crates/metric-api/src/query.rs:92`；框架兜底 `src/genie/api/common.py:31`），潜在无码面是平台 legacy 路径的框架层响应。见 §3.1、§3.5、§4.3、§4.4、§5.2、§6.2、§7.3.1、§7.3.2 | 已裁决 |

| 18 | 已按**项目经理第十五轮对冻结例外登记的裁决**（2026-12-27，落在同批冻结门禁草案 §3.8 与 §8.12；**安全侧复核中**）对齐：**本文不新增字段、不改枚举取值**（`outcome = rejected`、`error_class = state` 已在 §3.1 引用的词表取值内，**`schema_version` 不变、无迁移记录**）；**冻结门禁在运行时写路径拒绝已冻结条目的写入**（例如再写 `synonyms.销售额`）**必须写事件**，按 **INV-15** 记 **`outcome = rejected` + `error_class = state`（`invalid_state`）**——冻结是状态闸门、不是主体授权判定，**主体无写权限才是 `denied` + `authz`**（`invalid_state` 的字段归属与 INV-15 机器形态以安全侧词表为准，本文不代写、不自造取值）；**会签记录与冻结例外登记不进事件层、不进任何被 H6305 断言覆盖的序列化输出**；**冻结门禁拒绝仍按安全要求 9 进审计**（含例外到期、`expires_when` 求值失败、会签未通过），**本轮不改变该口径**。见 §4.3、§8 | 已裁决（项目经理；安全侧复核中） |

**实现状态（与 ADR-009 统一标注：草案，尚未实现）**

- 本文：平台工程规格草案，**未合入 main**（ADR-009 背景 5 记为 draft PR #14、仓库内零命中）；本分支 `docs/agent/specs/` 之外无任何实现。
- 事件字段、SQL 文本口径、结构化日志、`/metrics` 端点、correlation id 传递路径：**全部待实现**（现状事实见 §2：两侧都无 correlation id、无结构化日志、无 `/metrics`；跨层调用为零）。
- `config/audit/event-vocabulary.json`（安全侧交付）：**未入库**；本文只引用、不代写。
- **跨层检测（与后端已发布模型比对）**：**跨层检测待前置满足后启用**；**过渡期只做平台侧自检**（同一 agent 内部条目之间的重复与矛盾）。

---

## 1. 范围与不做的事

**范围**：平台（`src/genie/`、`web/`）与后端（`crates/`）共用的一套事件字段定义；事件分类；SQL 文本口径；结构化日志与指标端点形态；correlation id 传递路径；最小可行实现顺序；裁决与会签项。

**不做**：

- 不定义后端数据库迁移（`metric.events` 加列属后端切片，走 `specs/`）。
- 不定义词表的最终内容（`event_type` / `error_class` 词表由安全与治理工程师维护，本草案只给形态与初值）。
- 不做跨层 SQL 语义比对（属 ADR-007 决策 5 的「冲突检测另立 ADR」，归数据架构师）。
- 不改任何代码；本文所有「实现」都是待排期的建议。

---

## 2. 现状事实（复核）

| 维度 | 平台 | 后端 |
|---|---|---|
| correlation id | 无（`src`、`tests` 全量搜索 `trace_id`、`correlation`、`request_id`、`x-request-id` 零命中） | 无；受管查询有 `query_id`（执行 id），`/v1/compile` 无 id |
| 最终用户身份 | 有：`X-User-Id`（`src/genie/api/common.py:148-157`），自述 demo 级（`src/genie/api/app.py:76`） | 无：`actor` 来自目录身份配置；查询路由只认单一共享 Bearer（`docs/PROJECT.md:66`） |
| 执行者 | `actor.kind ∈ {user, genie-code}`（`src/genie/policy/identity.py:8`） | `metric.events.actor`（工作区身份名） |
| 资产名 | 部分：`agent_id`、`SqlCall.asset`（`src/genie/session/events.py:34-40`）、审计 `resource` | 有：`name`（`crates/metric-catalog/governance.sql:17-22`） |
| 资产版本 | 无：`AgentDefinition` 无 version（`src/genie/agents/definition.py:57-66`）；`AgentStore._write` 原地覆写（`src/genie/agents/store.py:97-104`）；`AgentRegistry.put` 原地替换（`src/genie/agents/registry.py:28-31`） | 有**五元组**：`revision`、`publication`、`source_id`、`source_version`、`binding_version`（**数据架构师裁决 2**：`source_id` **属版本**，不再归类为资产名） |
| 耗时 | 有：`elapsed_ms`（`src/genie/actions/sql.py:88-97`） | 有：`duration_ms`（`governance.sql` 默认事务内耗时；`record_failure` 传请求总耗时，`crates/metric-catalog/src/store/managed/governance.rs:393-411`） |
| 结果 | `result ∈ {success, failure}`（`src/genie/workspace/audit.py:15`）；查询历史另有 `status ∈ {succeeded, rejected, failed}` | `outcome` 混装结果（`accepted`/`success`）与错误码（`FORBIDDEN`/`RESOURCE_LIMIT`/…），`governance.rs:210-224,393-411` |
| 行数 / 字节 | 行数有（`row_count`）；字节无 | 行数、字节上限有（`max_rows` / `max_bytes`），超限以 `ROW_LIMIT` / `BYTE_LIMIT` 失败而非截断（`crates/metric-api/src/catalog/managed.rs:157`） |
| 截断 | 有：`truncated`（`src/genie/actions/sql.py:129`，`cap + 1` 探测） | 无截断语义（超限即错误） |
| SQL 文本 | 保留：历史 `sql`、会话事件 `SqlCall.sql` / `SqlResult.sql`、审计 `summary` | 禁止：H6305（`specs/063-catalog-acceptance/spec.md:48`） |
| 结构化日志 | 无：3 个 stdlib logger，仅 2 处调用 | 无：4 处 `eprintln!`；无 `tracing`/`log` 依赖 |
| 指标端点 | 无 | 无 `/metrics`；有 `/healthz`、`/readyz`（`crates/metric-api/src/lib.rs:47-48`） |
| 跨层调用 | 零：`src/genie` 无 `METRIC_*`、无 HTTP 客户端 | — |

---

## 3. 统一事件 schema

### 3.1 字段表

「产生方」＝谁负责写入该字段；「过渡期」＝现状缺口下怎么填（不允许静默留空：缺失必须显式标注来源）。

| 字段 | 类型 | 必填 | 产生方 | 过渡期填法 |
|---|---|---|---|---|
| `schema_version` | string（语义化 `MAJOR.MINOR.PATCH`） | 必填 | 两侧各自 | **已裁决（裁决 1）**：版本放字段、不放路径。当前草案期写 `0.1.0`；v1（`1.0.0`）在跨层合同 v0.1 定稿时冻结。现状无该字段的旧事件按 `v0-legacy` 解析（不得假定任何新字段存在）。规则见 §3.4 |
| `event_id` | string（UUID） | 必填 | 产生方各自 | 平台沿用 `src/genie/workspace/audit.py:57-65` 的 `id`；后端沿用 `metric.events.event_id` |
| `ts` | string（UTC，毫秒） | 必填 | 产生方各自 | 平台沿用 `stamp()`（应用时钟）；后端沿用 `created_at`（数据库时钟） |
| `clock` | enum `app`/`db` | 必填 | 两侧各自 | 现状即各自的值；统一后仍保留，用于跨层时间对齐时的误差判断 |
| `correlation_id` | string（canonical UUID v4） | 必填（目标态） | 平台入口生成，后端只接收 | **已裁决（裁决 4）**：过渡期平台侧自生成并标 `correlation_source: platform`；后端接不到就填 `null` 并标 `correlation_source: absent`。**不得用受管查询路径 id 顶替**（方案 A 否决，见 §6.3） |
| `correlation_source` | enum `client`/`platform`/`absent` | 必填 | 两侧各自 | **已裁决（裁决 4）**：过渡期平台事件写 `platform`；缺失显式标注 `absent`，不静默留空。原草案的 `backend-query-id` 取值随方案 A 否决而移除（v0 调整记录见 §3.4） |
| `query_id` | string（canonical UUID v4）或 null | 必填（数据访问类） | 后端（权威） | **数据架构师裁决 2**：后端执行 id（受管查询路径 id，强制 v4 + RFC4122 + `to_string() == raw`）；平台过渡期填 `null`。**没有它 correlation 与执行无法关联**（裁决 4 的方案 B 要求两者分离） |
| `action` | string | 必填 | 两侧各自 | **数据架构师裁决 2**：来源动作原值（平台点分动作名如 `sql.run`；后端 `metric.events.action` 如 `run`/`cancel`/`recover`/`publish`/`revoke`）。`event_type` 由它映射而来，**两者都要留**，否则跨层无法把事件对回原始动作。**已裁决（安全侧，采纳 ①）**：平台原始 `action` **只留在平台侧事件存储与平台日志**，**不进入后端审计读出，也不进入任何被 H6305 断言覆盖的序列化输出**；**跨层只传 `event_type`**（受控词表值，**INV-10** 保证不含黑名单子串）。**不为字段命名放宽黑名单**（§5.5 末段） |
| `event_type` | enum（见 §4） | 必填 | 两侧各自 | 平台：由 `action` 映射（`sql.run` → `product.action.invoked`）；后端：由 `action` 映射（`run`/`cancel`/`recover`/`publish`/`revoke`） |
| `end_user` | object `{id, auth}` | 必填 | 平台（权威） | 平台：`{id: <X-User-Id>, auth: "header-demo"}`（**安全要求 5**：`header-demo` 期间允许落 `end_user`，但 `auth` 必须标未认证）；后端：过渡期填 `null` 且 `end_user_source: "absent"`，不得用共享 Bearer 或目录身份冒充（ADR-007 决策 3）。机器不变式见 §3.5 |
| `end_user_source` | enum `sso`/`header-demo`/`cli`/`absent` | 必填 | 两侧各自 | 现状平台 `header-demo`、CLI `cli`、后端 `absent`。**安全要求 5**：消费者必须先判 `end_user_source == "sso"` 才能当已认证身份；治理页显示来源并标「未认证」 |
| `session_ref` | string 或 null | 必填（身份相关事件） | 平台 | **安全要求 4**：`header-demo` 期间填 `null` + `session_source: "absent"`，该类事件 `authoritative: false`、不作证据；SSO 后取服务端签发会话标识的**哈希或短 id**，绝不存令牌或令牌前缀 |
| `session_source` | enum `sso`/`absent` | 必填（身份相关事件） | 平台 | **安全要求 4**：与 `session_ref` 成对，`absent` 时 `session_ref` 必须为 `null` |
| `actor` | object `{kind, name, producer, principal_kind}` | 必填 | 两侧各自 | **已裁决（裁决 5）**：用 `actor.kind` 显式区分同名不同义——平台 `kind: principal`（`name` = `X-User-Id`，`principal_kind` = `user` 或 `genie-code`，沿用 `src/genie/policy/identity.py:8`）；后端 `kind: service`（`name` = `metric.events.actor` 列值，**本轮不改名**）。`producer` = `genie-platform` 或 `metric-server`，表示谁产生该事件 |
| `asset` | object `{kind, name, version}` | 必填（数据访问类） | **后端权威** | **数据架构师裁决 2**：产生方改为**后端权威**——五元组就是 `metric.events` 的 `revision` / `publication` / `source_id` / `source_version` / `binding_version`（`source_id` 属版本）；平台恒填 `version_source: missing`、**不得自造版本**。平台 `{kind: "agent", name: <agent_id>, version: null}`；后端 `{kind: "metric_view", name, version: {revision, publication, source_id, source_version, binding_version}}` |
| `version_source` | enum `backend`/`backend_partial`/`missing` | 必填（数据访问类） | 两侧各自 | **数据架构师裁决 2**：三取值——`backend`（五元组齐备）、**`backend_partial`（失败与生命周期事件缺资产列，如 `record_failure` / `register` / `retire`）**、`missing`（平台恒填）。没有 `backend_partial` 就无法同时满足「必填」与「禁止静默留空」。平台资产版本化等 metric_view 作为一类资产进目录时一起做（v0 调整记录见 §3.4） |
| `resource` | object `{type, id}` | 必填（产品操作类） | 平台 | 沿用 `ResourceRef`（`src/genie/workspace/audit.py:18-24`）；后端无此概念，数据访问类填 `null` |
| `metric_source` | enum `backend_published_model`/`platform_metric_expression`/`platform_context_only`/`platform_freeform_sql`/`unknown` | 必填（数据访问类） | 两侧各自 | **数据架构师裁决 1（五取值）**：`backend_published_model`（唯一权威）；`platform_metric_expression`（平台侧**含口径**的来源：`sql_expressions`、`instructions` 中的口径规则、`trusted_assets` 中决定数字怎么算的部分）；`platform_context_only`（平台侧**不含口径**的来源：`synonyms` 的纯术语项、`joins`、`column_values`、`tables`、`name`、`description`、纯参数化可信资产、示例与基准题的非口径部分）；`platform_freeform_sql`（SQL 工作区人写 SQL）；`unknown`。规则见 §3.6 |
| `authoritative` | bool | 必填（数据访问类） | 两侧各自 | **数据架构师裁决 1**：后端 `backend_published_model` 且 `asset.version` 齐备（至少 `revision` + `publication`）才可为 `true`；**平台任何取值都不得 `authoritative: true`**；**`unknown` 不得与 `authoritative: true` 并存**。平台过渡期直连路径恒 `false`（见 §4.1、§3.6） |
| `outcome` | enum `success`/`denied`/`rejected`/`failed`/`cancelled`/`timeout`/`unauthenticated` | 必填 | 两侧各自 | 平台 `result=success` → `success`；`result=failure` → 先填 `failed` + `error_class: "unclassified"`（现状只有自由文本）；查询历史 `status=rejected` → `rejected`；后端 `outcome` 是结果词（`accepted`/`success`）→ `success`，是错误码 → 按码映射到 `denied`/`failed` 并把原值放 `error_code`。**安全要求 8**：新增 `unauthenticated`（对应 401），词表与不变式见 §3.5。**已裁决（项目经理，2026-12-27）**：**401 记 `outcome = unauthenticated` + `error_class = authn`（身份未认证）；403 与用 404 掩盖的授权拒绝记 `outcome = denied` + `error_class = authz`（已认证但无权）；两者不得混**。`authn` / `authz` **已在安全侧词表内**（revision 7 的 `error_class` 六个类名：`authz` / `authn` / `validation` / `state` / `execution` / `unclassified`），与 **INV-01（`denied ⇔ authz`）**、**INV-02（`unauthenticated ⇔ authn`）** 一致 |
| `error_class` | enum（受控词表，安全侧维护） | 必填（`outcome != success`） | 两侧各自 | **取值集合以安全侧词表为准，本文不列初值、不另立一套**（`config/audit/event-vocabulary.json`，安全侧交付、**未入库**；映射见 `config/audit/code-mapping.md`）。**必须由 `decision_reason` 推导，不得由 `error_code` 推导**（`error_code` 混装，见 `decision_reason` 行）。无法判定时按词表规定的未分类取值处理，并计数 `events_unclassified_total`、有归零计划。**已裁决（项目经理，2026-12-27）**：**revision 7 的 `error_class` 是六个类名**——`authz`（`not_authorized` / `not_available` / `forbidden`）、`authn`（`missing_identity` / `unknown_identity` / `credential_invalid`）、`validation`、`state`、`execution`、`unclassified`；**401 用 `authn`、403 与 404 掩盖的授权拒绝用 `authz`，两者不得混**（与 INV-01 / INV-02 一致）。**`unclassified` 的约束**：**INV-06 只豁免「`outcome ⇒ error_class`」这一个方向**，且 `error_class = unclassified` 仍要求 `outcome` 属于非 success 的 `allowed_outcomes`。**归零计划（已裁决）**：`unclassified` 与 `lossy_code` 同类——**试点前 `unclassified` 计数必须为 0**，否则审计不可信；**过渡期允许存在，但必须计数并有归零计划** |
| `error_code` | string | 可选 | 两侧各自 | **数据架构师裁决 2**：后端保留 `metric.events.outcome` 的**实际错误码**（如 `RESOURCE_LIMIT`）；`ROW_LIMIT` / `BYTE_LIMIT` **只在独立查询路径**（`/v1/query/{source}/{id}`）出现，不属受管审计事件。平台保留 `ApiError.code` |
| `decision_reason` | string（安全侧词表受控取值） | 必填（`outcome != success`） | 两侧各自 | **安全与治理工程师，2026-12-26**：**guard 的判定原因本身**，用于**还原拒绝性质**——只落 `error_code` 无法还原。平台填 `SqlGuardError.reason` 原值（`src/genie/policy/sql_guard.py` 现有六个取值：`parse_error` / `multiple_statements` / `not_readonly` / `not_available` / `not_authorized` / `unknown_table`）；后端填其等价原因。**取值集合以安全侧词表为准，本文不另立一套**。**现状根因（事实）**：`src/genie/api/queries.py:12-17` 的 `_refusal` 只按 `exc.table in catalog` 分流成 `UNKNOWN_TABLE`(422) / `FORBIDDEN`(403)，**丢弃了 `exc.reason`**——因此 `UNKNOWN_TABLE` 混装 `not_available`（授权）与 `unknown_table`（校验），`FORBIDDEN` 混装 `not_authorized` 与 `not_available` |
| `decision_class` | enum（安全侧词表受控取值） | 必填（`outcome != success`） | 两侧各自 | **安全与治理工程师，2026-12-26**：**授权类 vs 校验类的可还原分类**（语义上区分「授权类 / 校验类 / 执行失败」）。取值与安全侧词表中 `error_class` 的**分组**一一对应（授权类 ↔ 授权子类、校验类 ↔ 校验子类、执行失败 ↔ 执行失败），**不新增独立取值集**；**具体取值集合由 `config/audit/event-vocabulary.json` 定义，本文不列初值**。与 `outcome` / `error_class` / `error_code` 的关系见 §3.5。**已裁决（项目经理，2026-12-27）**：**`decision_class` 采纳为独立字段**（授权类 vs 校验类的可还原分类），**不折叠进 `error_class`**；平台 `_refusal` 丢弃 `exc.reason` 的修复**归属 item 57（含工具路径）** |
| `duration_ms` | int ≥ 0 | 必填（数据访问类） | 两侧各自 | 平台沿用 `elapsed_ms`；后端沿用 `duration_ms` |
| `duration_scope` | enum `request`/`transaction` | 必填（数据访问类） | 两侧各自 | 现状各自如实填（后端 `record_failure` 传请求总耗时、`mark` 走数据库默认事务内耗时）；统一后才能做跨层耗时对比 |
| `row_count` | int 或 null | 可选 | 两侧各自 | 平台：SQL 工作区有；问数、仪表盘、目录样例、评测现状无 → `null`；后端：受管查询响应可给，过渡期允许 `null` |
| `byte_count` | int 或 null | 可选 | 两侧各自 | 两侧现状都缺 → 过渡期 `null`；后端有 `max_bytes` 上限，可先填上限命中情况 |
| `truncated` | bool | 必填（数据访问类） | 两侧各自 | 平台沿用 `truncated`；后端恒 `false`（超限不截断，见 `limit_hit`） |
| `limit_hit` | enum `none`/`rows`/`bytes` 或 null | 必填（数据访问类） | 两侧各自 | 平台：`rows`（`cap + 1` 探测命中）；后端：`rows`/`bytes`（`ROW_LIMIT`/`BYTE_LIMIT` 失败时填）——用它区分「截断返回」与「超限拒绝」，两件事在现状里语义相反 |
| `mask_applied` | bool | 必填（数据访问类） | 两侧各自 | **安全要求 8**：本次访问是否应用了列掩码；平台现状可从 guard 重写是否注入掩码判断，过渡期允许按「是否命中 `column_masks`」填 |
| `masked_column_count` | int ≥ 0 | 必填（数据访问类） | 两侧各自 | **安全要求 8**：被掩码的列数（只给数量，不给列名——列名属对象全名范畴，受 §4.4 约束） |
| `policy_version` | string | 必填（数据访问类） | 两侧各自 | **安全要求 8**：策略内容哈希（平台对应 `config/users.yaml` 内容哈希；后端对应其授权配置版本）。过渡期缺失时填 `null` 并在迁移记录说明，不得静默留空 |
| `sql_ref` | object（见 §5.3） | 必填（数据访问类） | 两侧各自 | 事件层只放摘要与引用，不放原文（§5） |
| `workspace` | string | 必填（目标态） | 两侧各自 | 后端沿用 `metric.events.workspace`；平台过渡期填部署标识（如 workspace 目录名），无则 `null` |
| `summary` | string | 可选 | 平台 | 沿用现状自由文本，必须标注 `unstructured: true`，且不得作为判定依据（判定看 `outcome`/`error_class`）。**安全要求 3**：审计事件的 `summary` 必须去掉表名与查询片段（现状表类拒绝含表名、`parse_error`/`QUERY_FAILED` 含查询片段，见 §4.4）；面向用户的错误响应可保留表名 |
| `unstructured` | bool | 可选 | 平台 | 现状恒 `true` |
| `reason` | string | 可选 | 后端 | 沿用 `metric.events.reason`；受 §5.5 的脱敏约束（不得含对象全名、令牌、SQL 原文） |

### 3.2 三个必须显式处理的语义冲突

1. **`outcome` 混装**（后端）与 **`result` 二值**（平台）。统一后拆成 `outcome` + `error_class` + `error_code`；后端 `outcome` 的历史值需要一张映射表，映射表属后端切片。不拆的后果：跨层聚合时「被拒绝」与「执行失败」不可区分，四类必审事件里的「拒绝」无法统计。
2. **`actor` 同名不同义**。平台 `actor` 是最终用户，后端 `actor` 是服务身份。**已裁决（裁决 5）**：`end_user` 与 `actor` 分两栏，`actor.kind` 取 `principal`（平台）或 `service`（后端）显式区分；后端 `metric.events.actor` 列**本轮不改名**（改名会破坏 15 个能力位与既有合同），事件层把它读进 `actor.name` 并标 `actor.kind: service`。是否改名由**数据架构师与 Rust 平台后端工程师在身份透传切片评估**（见 §7.3）。跨层合同 v0.1 必须写清这两个 `actor` 的语义差异。
3. **截断语义相反**。平台超限截断返回（`truncated=true`），后端超限失败（`ROW_LIMIT`/`BYTE_LIMIT`）。统一后用 `truncated`（是否截断）+ `limit_hit`（撞了哪个上限）两栏表达，禁止把后端超限失败记成 `truncated=true`。

### 3.3 与安全侧草案的字段对齐

安全侧的审计统一草案（**未入库**，路径待入库）§4.1 给出 11 个必填字段。本草案的对应与差异：

| 安全草案字段 | 本草案 | 说明 |
|---|---|---|
| `subject` | `end_user` + `end_user_source` | **安全要求 8（已定）**：命名统一采纳 `end_user`；安全侧草案的 `subject` **作废** |
| `actor` | `actor`（`kind`/`name`/`producer`/`principal_kind`） | **已裁决（裁决 5）**：`actor.kind` = `principal`（平台）或 `service`（后端）；本轮不改后端列名。安全草案若也用 `actor` 承载最终用户，需按同一 `kind` 词表对齐 |
| `decision` + `result` | `outcome` + `error_class` + `error_code` + **`decision_reason` + `decision_class`** | **安全要求 8（已定）**：采纳 `outcome` + `error_class` + `error_code`；安全侧草案的 `decision` + `result` **作废**。**本轮新增** `decision_reason`（guard 判定原因本身）与 `decision_class`（授权类 / 校验类的可还原分类），因为只落 `error_code` 无法还原拒绝性质（§3.1、§3.5） |
| `scope` | `row_count` / `byte_count` / `truncated` / `limit_hit` / `mask_applied` / `masked_column_count` | **安全要求 8（已定）**：`scope` **只作聚合名**，不作为字段名；具体字段如左 |
| `action`（受控词表） | `event_type` + 保留原 `action` | 本草案要求 `event_type` 必填、原 `action` 作为来源字段保留（不丢可追溯性） |
| `query_ref` | `sql_ref` | **安全要求 8（已定）**：采纳 `sql_ref`；安全侧草案的 `query_ref` **作废**。规范化与指纹要求见 §5.3 |
| `source` | `actor.producer` + `metric_source` | 本草案把「谁产生」（`actor.producer`）与「口径来源」（`metric_source`）分成两栏 |
| — | `duration_ms` / `duration_scope` / `clock` / `version_source` / `correlation_source` / `authoritative` | 本草案新增：耗时口径、时钟源、资产版本缺失来源、correlation 来源、权威性标记，都是过渡期诚实标注所必需 |

**词表归属（安全要求 8，已定）**：`event_type` / `outcome` / `error_class` / `error_code` / `decision_reason` / `decision_class` 由**安全与治理工程师维护一份、两侧共用、机器门禁校验**，落点 `config/audit/event-vocabulary.json`（项目经理裁决）。**该词表文件在本分支未入库**（`config/` 目前只有 `users.yaml`；`tests/` 下只有 `test_audit.py`；本地任何分支也未找到——安全侧工作区 `sec-authz-audit`、分支 `jimmylu/sec-authz-audit`，**尚未提交**）：引用按**安全侧最新答复的 `revision` 7**（`error_class` 为六个类名 `authz` / `authn` / `validation` / `state` / `execution` / `unclassified`）；校验测试 `tests/test_audit_vocabulary.py` 本机 **9/9 通过**；`config/audit/code-mapping.md` **仍在收尾**（无码错误面按来源填 `outcome`、后端 `CONFLICT` 映射为 `conflict`、HTTP 兜底补规则，**无码 401 的兜底规则由安全侧在 §6.1 补一行**），**哈希随后报**——本文按「**待安全侧交付**」写，**不写具体哈希、不写行数**。**本草案只引用，不代写、不从别处搬运**；取值集合与不变式编号一律以词表为准，本文不列初值、不另立编号（§3.5）。**引用核对（待安全侧入库后做一次）**：入库后须把本文引用的 **INV 编号与机器形态照抄核对一遍、不改写**；在此之前本文的引用以安全侧答复文本为准。

### 3.4 版本与迁移

**已裁决（项目经理，2026-12-26，裁决 1）：事件层用语义化 `schema_version` 字段，不使用路径版本。**

| 规则 | 内容 |
|---|---|
| 版本载体 | 事件字段 `schema_version`（`MAJOR.MINOR.PATCH`），不放 URL 路径、不放事件类型名 |
| v0（草案期） | `0.x.y`，允许调整；**每次调整必须更新 `schema_version` 并在下方「迁移记录」写迁移说明**。当前基线为 `0.1.0` |
| 字段只增不减 | 新增字段升 MINOR；**删除字段或改变字段语义必须升 MAJOR**（`1.0.0`）；不得在同版本内改义。**自 v1 冻结起生效**；v0 草案期见下一行 |
| v0 草案期例外 | v0（`0.x.y`）**允许移除与改义**，只需**更新 `schema_version` 并在「迁移记录」写迁移说明**（裁决 1：v0 为草案期、允许调整）。下方迁移记录里 `0.1.0` 的移除/改名条目（`correlation_source` 移除 `backend-query-id`、`version_source` 的 `absent`→`missing`、`statement_kind`→`query_shape`、`metric_source` 移除 `platform_knowledge_store`）都属这一类；**v1 冻结后同类调整一律禁止** |
| v1 冻结时点 | `1.0.0` 在**跨层合同 v0.1 定稿时冻结**；冻结后只允许新增字段（升 MINOR）与新增枚举值（升 MINOR，且不得改变既有取值语义） |
| 兼容期 | 到**身份透传切片落地为止**：期间 `v0-legacy`（无 `schema_version` 字段的现状事件）、`0.x` 与 `1.0.0` 事件并存，读取方必须按 `schema_version` 解析，不得把旧事件当新事件读 |
| 枚举值变更 | 移除或改义枚举值等同字段改义，必须升 MAJOR；新增枚举值升 MINOR。**自 v1 冻结起生效**（v0 草案期按上一行处理）；**数据架构师裁决 1 补充：退役后 `platform_metric_expression` 与 `platform_context_only` 必须为 0 事件、出现即告警，但不得删枚举**（删除会破坏 `v0-legacy` 解析） |
| 迁移说明放哪 | ① 本文 §3.4「迁移记录」小节（规格侧，随每次调整更新）；② 落地时平台侧走 `openspec/changes/`、后端侧走 `specs/` 切片，各留一份实现侧迁移说明，两边互相引用（AGENTS.md 的规格体系边界） |

**迁移记录（v0 调整）**

| 版本 | 调整 | 原因 |
|---|---|---|
| `0.1.0` | 基线字段表（§3.1）定稿 | 本草案 |
| `0.1.0` | `correlation_source` 移除取值 `backend-query-id` | 裁决 4：方案 A（correlation id 复用受管查询 `query_id`）否决 |
| `0.1.0` | `actor` 由 `{service, principal, kind}` 改为 `{kind, name, producer, principal_kind}`，`kind` 取值 `principal`/`service` | 裁决 5：显式区分同名不同义，且后端列本轮不改名 |
| `0.1.0` | `version_source` 取值 `absent` 改为 `missing` | 裁决 6：平台资产版本本轮不补齐，用 `missing` 显式标注 |
| `0.1.0` | `statement_kind` 字段改名为 `query_shape`，枚举值 `single-select`/`union`/`cte` 改为 `single`/`union`/`cte` | 安全侧 H6305 命名检查：`single-select` 含黑名单子串 `select` |
| `0.1.0` | 新增字段 `session_ref`、`session_source`、`mask_applied`、`masked_column_count`、`policy_version` | 安全要求 4、8（只增不减） |
| `0.1.0` | `outcome` 新增取值 `unauthenticated`（401） | 安全要求 8 |
| `0.1.0` | `metric_source` 由四取值改为**五取值**：新增 `platform_metric_expression`、`platform_context_only`，移除 `platform_knowledge_store` | 数据架构师裁决 1（草案期允许调整；**v1 冻结后不得删枚举**，否则破坏 `v0-legacy` 解析） |
| `0.1.0` | `version_source` 新增取值 `backend_partial` | 数据架构师裁决 2（失败与生命周期事件缺资产列） |
| `0.1.0` | 新增字段 `query_id`、`action` | 数据架构师裁决 2（没有它们 correlation 与执行无法关联） |
| `0.1.0` | `asset` 的产生方改为**后端权威**；`source_id` 归类为**版本**五元组成员（修正 §2 两行与 §3.1 行的归类不一致） | 数据架构师裁决 2 |
| `0.1.0` | `error_code` 举例改为后端保留 `metric.events.outcome` 的实际错误码；`ROW_LIMIT` / `BYTE_LIMIT` 只在独立查询路径出现 | 数据架构师裁决 2 |
| `0.1.0` | `sql_ref.asset_ref` 明确为**轻量引用**，不得用于 L2 口径解释 | 数据架构师裁决 2 |
| `0.1.0` | **新增字段 `decision_reason`、`decision_class`** | 安全与治理工程师（2026-12-26）：`error_code` 混装 guard 判定原因，拒绝性质不可还原；必须落 guard 判定原因本身与授权/校验分类（§3.1、§3.5） |
| `0.1.0` | **删除本草案自拟的 `error_class` 子类初值表**（授权类 / 校验类 / 其余 / 未分类四行） | 安全侧词表已交付（`config/audit/event-vocabulary.json`，未入库）；自拟取值等于第二份词表。**取值集合一律以安全侧词表为准**（§3.5） |
| `0.1.0` | **删除本草案自拟的机器不变式编号（1—6 条）**，改为按安全侧词表的 **INV 编号**引用；本文侧语义要求保留但不编号、不改名 | 安全侧词表（引用按 `revision` 7；编号不变、不断言条数）；另立一套编号会与词表冲突（§3.5） |
| `0.1.0` | 引用说明补 **INV-09**（`when {field: metric_source, prefix: platform_} ⇒ authoritative = false`，**无类别限制**）与 **INV-13**（`when {field: authoritative, equals: true} ⇒ {metric_source: backend_published_model, version_source: backend}`） | 安全侧词表（`revision` 7）；INV-09 已从「仅数据访问类」扩到所有类别（§3.5） |
| `0.1.0` | 引用从 `revision` 4 更新到 **`revision` 7**：`error_class` 是六个**类名**（`authz` / `authn` / `validation` / `state` / `execution` / `unclassified`），**`authn` / `authz` 已在词表内**（401 记 `unauthenticated` + `authn`；403 与用 404 掩盖的授权拒绝记 `denied` + `authz`，两者不得混）；不变式按 **INV 编号**引用、**不再断言条数** | 项目经理裁决（2026-12-27）+ 安全侧最新答复；与 INV-01 / INV-02 一致（§3.5） |

【约束】新增字段名与枚举值仍受 §5.5 的 H6305 子串黑名单约束（不得包含 `SELECT`、`definition`、`temporary`、`TOKEN`、`orders` 等）。

### 3.5 词表与机器不变式（安全与治理工程师，2026-12-26）

**词表（安全侧已交付，本分支未入库）**：`event_type` / `outcome` / `error_class` / `error_code` / `decision_reason` / `decision_class` 由安全与治理工程师维护**一份**、两侧共用、机器门禁校验。**安全侧交付物**：

| 交付物 | 状态 | 说明 |
|---|---|---|
| `config/audit/event-vocabulary.json` | **安全侧交付物（未入库），路径待入库** | 词表本体；引用按**安全侧最新答复的 `revision` 7**（`error_class` 六个类名：`authz` / `authn` / `validation` / `state` / `execution` / `unclassified`）；不变式按 **INV 编号**引用；两侧实现只引用，不得各自维护第二份 |
| `config/audit/code-mapping.md` | **待安全侧交付**（仍在收尾） | 收尾项：无码错误面按来源填 `outcome`、后端 `CONFLICT` 映射为 `conflict`、HTTP 兜底补规则、**无码 401 的兜底规则（安全侧在 §6.1 补一行）**；**哈希随后报**——本文**不写具体哈希、不写行数**；**入库后须做一次引用核对**（INV 编号与机器形态照抄、不改写） |
| `tests/test_audit_vocabulary.py` | **安全侧交付物（未入库），路径待入库** | 安全侧报告本机 **9/9 通过**（含变异检查） |

**本分支核对结论**：`config/audit/` 与 `tests/test_audit_vocabulary.py` **在本分支不存在**（`config/` 目前只有 `users.yaml`；`tests/` 下只有 `test_audit.py`），**在本地任何分支也未找到**（安全侧工作区 `sec-authz-audit`、分支 `jimmylu/sec-authz-audit`，**尚未提交**）。**本文只引用，不代写、不从别处搬运。**

**本草案不列词表初值**：原草案自拟的 `error_class` 子类初值表（授权类 / 校验类 / 其余 / 未分类四行）**已删除**——安全侧词表已交付，自拟取值等于第二份词表。**取值集合一律以 `config/audit/event-vocabulary.json` 为准**。

**机器不变式：按安全侧词表的 INV 编号引用（第八轮对齐，第九轮按 revision 7 更新）**

- **编号一律用安全侧词表的 INV 编号**（`config/audit/event-vocabulary.json`，引用按**安全侧最新答复的 `revision` 7**）。**本草案不另立编号、不改名**；原草案自拟的 1—6 条编号**已删除**。**条数与机器形态一律以词表为准**，本文不断言条数。
- **INV-01—INV-04 是双向的**，无码错误面配不出合法 `outcome`；**INV-06 澄清**：**只豁免「`outcome ⇒ error_class`」这一个方向**，且 `error_class = unclassified` 仍要求 `outcome` 属于非 success 的 `allowed_outcomes`。**编号不变。**
- **本文已知的机器形态（按安全侧文本引用，不改写）**：
  - **INV-01**：`denied ⇔ authz`。
  - **INV-02**：`unauthenticated ⇔ authn`。
  - **INV-06**：`unclassified` 只豁免 `outcome ⇒ error_class` 方向，且 `error_class = unclassified` 仍要求 `outcome` 属于非 success 的 `allowed_outcomes`。
  - **INV-09**：`when {field: metric_source, prefix: platform_} ⇒ authoritative = false`——**无类别限制**（已从「仅数据访问类」扩到**所有类别**）。
  - **INV-10**：黑名单子串匹配**大小写不敏感**——字段名与枚举值不得含 H6305 黑名单子串（§5.5）。
  - **INV-11**：**归属校验失败必须记 `denied` + 授权类，即使对外仍返回 404**（对外不泄露对象是否存在，事件层必须如实记授权拒绝）。
  - **INV-12**：**无码错误面必须补码**——无码 401 记 `unauthenticated` + `unclassified` 并按 INV-12 补码（机器形态以词表为准；安全侧在 `code-mapping.md` §6.1 补一行）。
  - **INV-13**：`when {field: authoritative, equals: true} ⇒ {metric_source: backend_published_model, version_source: backend}`。
- **其余不变式的机器形态以词表为准**；本文**不重复列举、不改写**。下列语义要求**保留为本文侧约束（不编号、不改名）**，其与 INV 编号的对应关系**以词表为准**：
  - **授权拒绝优先于其他失败**（同一次请求既越权又执行失败时记 `denied`）。
  - `outcome != success` 时 `error_class` **必须非空**。
  - **已裁决（项目经理，2026-12-27）**：**401 记 `unauthenticated` + `authn`；403 与用 404 掩盖的授权拒绝记 `denied` + `authz`；两者不得混**（与 INV-01 / INV-02 一致）。
  - `outcome != success` 时 `decision_reason` 与 `decision_class` **必须非空**——否则拒绝性质不可还原。
  - `error_class` **必须由 `decision_reason` 推导，不得由 `error_code` 推导**（`error_code` 混装，见 §3.1 `decision_reason` 行）；`decision_class` 为授权类 **当且仅当** `error_class` 属授权子类。
- **`code-mapping.md` 仍在收尾**：无码错误面按来源填 `outcome`、后端 `CONFLICT` 映射为 `conflict`、HTTP 兜底补规则、**无码 401 兜底（§6.1 补一行）**；**哈希随后报**——本文按「**待安全侧交付**」写，**不写具体哈希、不写行数**；**入库后做一次引用核对**（INV 编号与机器形态照抄、不改写）。

**`end_user` 机器不变式**（安全要求 5）：`end_user.id` 非空**当且仅当** `end_user_source != absent`；后端过渡期 `end_user: null` + `end_user_source: absent`；**不得**用共享 Bearer 或目录身份填 `end_user`；后端事件里 `end_user.id` **不得等于** `actor.name`（安全侧原文写作 `actor.principal`，对应本草案裁决 5 后的 `actor.name`）。

**`header-demo` 期间允许落 `end_user`，四条同时满足**（安全要求 5）：① `end_user_source: "header-demo"` 且 `end_user.auth` 标未认证；② 消费者必须先判 `end_user_source == "sso"` 才能当已认证身份；③ 治理页显示来源并标「未认证」；④ `header-demo` 事件**不得**作为「越权为 0」验收或对外承诺依据。

**`session_ref` / `session_source` 成对不变式**（安全要求 4）：`session_source: absent` 时 `session_ref` 必须为 `null`；`header-demo` 期间的身份切换事件 `authoritative: false`、**不作证据**；SSO 后 `session_ref` 只存服务端签发会话标识的哈希或短 id，**绝不存令牌或令牌前缀**。

### 3.6 口径来源与资产版本的机器规则（数据架构师，2026-12-26）

**`metric_source` 五取值规则（裁决 1）**

| 取值 | 含义 | `authoritative` |
|---|---|---|
| `backend_published_model` | 后端已发布模型，**唯一权威** | 可为 `true`（须 `asset.version` 齐备，见下） |
| `platform_metric_expression` | 平台侧**含口径**的来源：`sql_expressions`、`instructions` 中的口径规则、`trusted_assets` 中决定数字怎么算的部分 | 恒 `false` |
| `platform_context_only` | 平台侧**不含口径**的来源：`synonyms` 的纯术语项、`joins`、`column_values`、`tables`、`name`、`description`、纯参数化可信资产、示例与基准题的非口径部分 | 恒 `false` |
| `platform_freeform_sql` | SQL 工作区人写 SQL | 恒 `false` |
| `unknown` | 无法判定 | **不得与 `authoritative: true` 并存** |

- **`unknown` 不得与 `authoritative: true` 并存**；P2 之后作为**归零指标**（进 `/metrics`）。
- **退役后** `platform_metric_expression` 与 `platform_context_only` **必须为 0 事件、出现即告警**，但**不得删枚举**（删除会破坏 `v0-legacy` 解析）。
- **唯一权威** = `metric_source: backend_published_model` **且** `asset.version` 齐备（至少 `revision` + `publication`）；`record_failure` / `register` / `retire` 这类**缺资产列**的事件（`version_source: backend_partial`）**不得用于口径解释**。
- **平台任何取值都不得 `authoritative: true`**。

**分类冲突的处理（裁决 1）**：**冻结按字段**（可机器判定，见冻结门禁草案 §1.2），**口径归属按内容**（由口径冲突检测 **ADR-009** 裁决）。反例：`synonyms.销售额` 与 `sql_expressions.净销售额` **重复定义同一指标**——按字段冻结两者都在 A 档，但「谁才是口径」由 ADR-009 判。

**与冻结门禁的字段冻结不冲突（项目经理第三轮裁决，2026-12-26）**：冻结门禁把 `knowledge_store.joins` 与 `knowledge_store.column_values` 纳入**按字段整体冻结**（不新增、不修改），**不改变**本节的 `metric_source` 分类——**字段冻结按字段、口径归属按内容**：`joins` / `column_values` 的纯关联与纯取值字典仍记 `platform_context_only`，其中**含来源口径或过滤口径**的条目记 `platform_metric_expression`。门禁不问内容，事件层不问字段；`platform_context_only` 的枚举与定义**不因门禁变化而改动**（本轮无字段或枚举变更，`schema_version` 不变、无迁移记录）。

**跨层一致性校验属 ADR-009 的跨层检测，待前置满足后启用（ADR-009 决策 7）**：本节的 `metric_source` 与 `asset.version` 只**记录**口径来源与版本，**不做跨层比对**。平台条目与后端已发布模型的度量、维度、时间口径比对属**跨层检测**，前置＝**跨层合同 v0.1 定稿（含口径只读端点）+ metric_view 作为一类资产进目录**；在此之前**只做平台侧自检**（同一 agent 内部条目之间的重复与矛盾，例如 `synonyms.销售额` 与 `sql_expressions.净销售额` 定义同一指标）。**不得把跨层一致性校验或 `asset.version` 的跨层对齐写成已具备**。（检测分级按全称引用，见 §5.2。）

**owner 已确认 metric_view 定位（owner 裁定，2026-12-26）**

- **定义与裁决唯一在后端 metric_view**；
- **装配与提示词注入在智能体与平台层**；
- **平台不得另建口径定义、不得把后端资产复制成权威**。

**本条只改定性、不改判据**：`metric_source` 五取值、`authoritative` 规则与「唯一权威 = `backend_published_model` + `asset.version` 齐备」保持不变；「平台任何取值都不得 `authoritative: true`」与该定位一致。原文里把该定位写成「待确认 / 待评估 / 待 owner 确认」的表述**在本草案中未发现**（全文检索无命中），本轮只补上 owner 确认的显式定性。

**`asset.version` 规则（裁决 2）**

- 产生方是**后端权威**；平台恒填 `version_source: missing`，**不得自造版本**。
- 五元组就是 `metric.events` 的 `revision` / `publication` / `source_id` / `source_version` / `binding_version`（**`source_id` 属版本**）。
- `version_source: backend_partial` 用于**失败与生命周期事件缺资产列**的情形；否则「必填」与「禁止静默留空」无法同时满足。

---

## 4. 事件分类与审计范围

### 4.1 数据访问类（后端唯一权威）

`event_type` 初值：`data.query.completed`、`data.query.denied`、`data.query.failed`、`data.query.cancelled`、`data.metadata.read`、`data.export`。

**权威规则**（与 ADR-007 决策 3、决策 4 一致）：凡是「读到了数据」的事件，目标态只在后端产生一次；平台不重复产生，只补产品面事件。

**唯一权威的定义（数据架构师裁决 1）**：`metric_source: backend_published_model` **且** `asset.version` 齐备（至少 `revision` + `publication`）才构成唯一权威；`record_failure` / `register` / `retire` 这类缺资产列的事件（`version_source: backend_partial`）**不得用于口径解释**；**平台任何取值都不得 `authoritative: true`**；`unknown` 不得与 `authoritative: true` 并存（P2 之后作为归零指标）；退役后 `platform_metric_expression` 与 `platform_context_only` 必须为 0 事件、出现即告警，但**不得删枚举**（规则见 §3.6）。

**「唯一权威」是记录口径，不等于已具备跨层检测（ADR-009 决策 7）**：本节的权威规则只规定**事件怎么记**，**不表示**平台已能与后端已发布模型比对。跨层检测（平台条目 × 后端模型的度量、维度、时间口径）属 ADR-009 的**跨层检测**分级，**待前置满足后启用**（跨层合同 v0.1 定稿含口径只读端点 + metric_view 作为一类资产进目录）；**过渡期只做平台侧自检**。平台对后端今天零 HTTP 调用（§2），因此任何「跨层口径一致性校验」「`asset.version` 跨层对齐」都**不得写成已具备**（§5.2 命名消歧）。

**过渡期**（ADR-007 过渡期条款 (a)：平台 DuckDB 路径冻结运行）：平台直连路径产生的数据访问类事件必须带 `metric_source: platform_*`、`actor.producer: "genie-platform"` 且 `authoritative: false`。这类事件不得作为审计权威依据，也不得用于对外承诺。

**已裁决（项目经理，2026-12-26，裁决 2）**：过渡期平台数据访问类事件**不进审计权威面**——一律标 `authoritative: false`；**治理页在统一前必须显示覆盖范围标注**（明确写出「本审计面只覆盖平台产品操作事件，不含后端数据访问事件；平台直连路径的事件为过渡期、非权威」）。覆盖范围标注的具体文案与展示位置由平台侧在实现时确定，标注本身是硬要求。

【事实】现状平台侧这些路径根本不写审计：问数工具（`src/genie/tools/sql_tools.py`）、仪表盘取数（`src/genie/dashboards/service.py:31`）、目录样例、评测运行——都不经动作注册表，因此无 `audit.record`。补齐它们是平台侧工作项，属 §6.4 的 MVP 第 2—5 步。

### 4.2 产品操作类（平台产生）

`event_type` 初值：`product.action.invoked`（含成功/拒绝/失败三态）、`product.resource.created|updated|deleted`、`product.undo`、`product.genie_code.step`、`product.identity.switched`、`product.policy.changed`、`product.audit.read`、`product.audit.exported`。

【事实】现状只有经动作注册表的路径写审计（`src/genie/actions/registry.py` 的成功与失败两处）；身份解析层（401/403）不进注册表，因此认证失败无事件。

### 4.3 四类必须进审计

| 类别 | 现状（事实） | 目标事件 | 过渡期做法 |
|---|---|---|---|
| 拒绝（denial） | 平台：只有 `result="failure"` + 自由文本 `summary`，无判定码、无被拒对象；401 完全不写（`current_actor` 在依赖层抛错）。后端：`record_failure` 尽力而为，失败只计内存计数；401 不写（`crates/metric-api/src/catalog.rs` 取 session 前返回） | `data.query.denied` / `product.action.invoked` 且 `outcome=denied` + `error_class` 必填 | **安全要求 9**：运行时 422（冻结门禁）、401、403、5xx **都要进审计**；拒绝事件可做**有界聚合或限流**但**不得完全不记**。**已裁决（项目经理，2026-12-27）**：**`guard_pass_backend_rejected_total` 采纳为指标**（guard 放行但后端拒绝）；**401 记 `unauthenticated` + `authn`、403 与用 404 掩盖的授权拒绝记 `denied` + `authz`，两者不得混**。**第十五轮补充（项目经理 2026-12-27 裁决，安全侧复核中）**：冻结门禁在**运行时写路径**拒绝已冻结条目的写入（例如再写 `synonyms.销售额`）记 **`outcome = rejected` + `error_class = state`（`invalid_state`）**，按 **INV-15**——**冻结是状态闸门、不是主体授权判定**，**主体无写权限才是 `denied` + `authz`**；`invalid_state` 落在哪个字段、INV-15 的机器形态**以安全侧词表为准，本文不代写、不自造取值**（INV-15 目前只在未合入的 `openspec/changes/catalog-metric-view-assets`，分支 `jimmylu/spec-catalog-metric-view` @ `f6a0fb5`，被引用；入库后做一次引用核对）。落盘可靠性按 §4.4 的三类语义 |
| 导出（export） | 平台无导出功能（`web/src` 无下载/Blob 路径），但结果经响应、仪表盘、聊天记录、评测记录、Genie Code 步骤离开进程，均无「数据被取走」事件 | `data.export` / `product.audit.exported` | 先登记「结果离开进程」的候选路径清单（响应返回、加入仪表盘、Genie Code 步骤结果、评测记录、审计导出），事件类型先定义、写入点随功能落地。导出动作本身必须审计 |
| 身份切换 | 纯前端行为（顶栏切换演示身份），服务端无会话概念，无事件；`X-User-Id` 自报，审计无法区分真实用户与冒充者 | `product.identity.switched`（含 `end_user` 前后值、`session_ref`/`session_source`、来源） | **安全要求 4**：`header-demo` 期间 `session_ref: null` + `session_source: "absent"`，事件 `authoritative: false`、**不作证据**；SSO 后取服务端签发会话标识的哈希或短 id，绝不存令牌或前缀（不变式见 §3.5） |
| 策略变更 | `policy.*` 动作已进审计，但整份保存只有一条 `policy.save` + `summary="保存策略"`，无差异（差异在 revisions 快照里，无 API 暴露）；任何身份可写策略 | `product.policy.changed`（含变更前后版本号 + 差异摘要 + 审批引用） | 先落「策略版本号」（内容哈希）+ 变更条目数；差异明细是否入事件受 §5 脱敏约束（策略 SQL 含表全名）。策略版本号与差异口径【待裁决】 |

**补充（安全与治理工程师，2026-12-26）：读 agent 定义必须进审计**（不改变上面「四类必须进审计」的既有裁决，是其之外的补充要求）

- `agent.get_definition` / `agent.update_definition` 这类**读 agent 定义**的动作**必须进审计**——**实测可复现的越权读取**，会泄露**可信资产 SQL** 与 `column_values`。
- 词表新增事件类型 **`product.resource.read`**（**安全侧已并入 revision 2**）；本文**引用**它，**不代写词表内容**。

**【事实】401 是否总带 `error_code`（本轮只读核查，2026-12-27；不改代码）**

- **平台（`src/genie/`）发出 401 的路径共 4 处，全部带 `error.code`**：`src/genie/api/common.py:152`（`MISSING_IDENTITY`）、`src/genie/api/common.py:156`（`UNKNOWN_USER`）、`src/genie/api/app.py:132`（`UNKNOWN_USER`）、`src/genie/actions/registry.py:207`（`UNKNOWN_USER`）。框架层 401 由 `src/genie/api/common.py:31` 的 `_HTTP_CODES[401] = "UNAUTHENTICATED"` 兜底填码（处理器在 `src/genie/api/common.py:86-92`）。
- **后端（`crates/metric-api/`）发出 401 的路径共 3 处，全部带 `error.code = "UNAUTHORIZED"`**：`crates/metric-api/src/catalog.rs:105`（`Error::Unauthorized` 分类）、`crates/metric-api/src/catalog.rs:234`（取不到 session）、`crates/metric-api/src/query.rs:92`（Bearer 令牌不匹配或重复头）。`crates/metric-api/src/lib.rs`（compile 路由）无 401；两侧都**没有鉴权中间件层**（只有 `DefaultBodyLimit`），因此没有框架级无码 401。
- **结论：当前仓库内不存在无码 401。**
- **潜在无码面（今天不触发，必须写进 `code-mapping.md` §6.1 的兜底规则）**：平台 **legacy 路径**（`/api/v1/agents`、`/api/v1/agents/*`、`/api/v1/one/*`，判定见 `src/genie/api/common.py:42-47`）上 `StarletteHTTPException` 直接交给框架处理器（`src/genie/api/common.py:88`），响应体是 `{"detail": ...}`、**没有 `error.code`**；`src/genie` 内**没有任何 `HTTPException(` 抛出点**（`rg` 0 命中），所以今天不会产生无码 401，但一旦 legacy 路径引入框架层 401（例如第三方鉴权依赖）就会变成无码面。**无码 401 的处置**：记 `unauthenticated` + `unclassified` 并**按 INV-12 补码**（安全侧在 `code-mapping.md` §6.1 补一行）。

### 4.4 拒绝事件、对象全名与落盘可靠性（安全与治理工程师，2026-12-26）

**拒绝事件不带对象全名（安全要求 3）**：

- 事件层只带受控引用 `object_refs`：**类型、数量、受控 id 或哈希**；**不得**写对象全名。
- 对象全名只在**有审计角色的视图**里由目录解析，且**解析本身写事件**（`product.audit.read`）。
- 平台侧必须收紧：审计事件的 `summary` **去掉表名与查询片段**。现状事实：表类拒绝的消息含表全名（`src/genie/policy/sql_guard.py:83-94`、`src/genie/api/queries.py:13-15`），`parse_error` 与 `QUERY_FAILED` 的文本含查询片段（`src/genie/policy/sql_guard.py:50`、`src/genie/api/queries.py:40`）。**面向用户的错误响应可保留表名**，只有审计事件里的 `summary` 需要去掉。

**审计写入可靠性按动作类型分三种（安全要求 6）**：

| 动作类型 | 语义 |
|---|---|
| 状态变更类 | 审计失败即**回滚** |
| 数据访问类 | **先落盘再返回**；sink 不可用时 **fail-closed 拒绝服务** |
| 只读元数据浏览 | 允许写失败后**告警计数**，但必须进 `/metrics` 与 readiness |

【事实】平台现状与三条都不符：成功审计在动作之后写且失败不回滚（`src/genie/actions/registry.py:229-236`）；失败审计写失败会掩盖原始错误（`src/genie/actions/registry.py:247-250`）；JSONL 追加无 fsync（`src/genie/workspace/audit.py:69-70`，对比 `workspace/store.py` 的 `write_atomic` 显式 fsync）。**这是行为变更，排期见 item 41；已裁决（项目经理，2026-12-27）：item 41 排期在身份透传之前。**

---

## 5. SQL 文本的统一口径

### 5.1 现状对立（事实）

- 后端禁止：H6305（`specs/063-catalog-acceptance/spec.md:48`）「状态与审计输出不含令牌、用户 SQL 和对象全名」；`crates/metric-cli/tests/catalog/acceptance/observability.rs:132-143` 断言审计输出不含子串 `SELECT`、`stock_detail`、`definition`、`temporary`、令牌与身份名；`:242-250` 对同步输出断言不含 `lab.sales`、`orders`、`uc-reader-token`。
- 平台保留：查询历史 `sql`（`src/genie/actions/sql.py:88-97`）、会话事件 `SqlCall.sql` / `SqlResult.sql`（`src/genie/session/events.py:34-50`）、审计 `summary`、agent 定义里的示例 SQL 与可信资产 SQL。
- 结论：跨层排障今天只能靠平台侧原文；后端事件里连「查了哪张表」都拿不到（对象全名也被禁）。

### 5.2 建议方案：三层，事件层永不放原文

| 层 | 内容 | 谁写 | 谁能读 |
|---|---|---|---|
| L0 事件层（两侧都写） | 不可逆摘要 + 结构化引用，无原文、无对象全名 | 两侧 | 审计读者（现状平台任何身份可读全量，需收紧） |
| L1 平台受控原文留存（唯一允许原文的地方） | **guard 重写之前的用户原始 SQL** 原文 + 指纹 + 资产引用 | 平台 | 归属用户 + 审计角色（见下方安全要求 2）；读原文本身写 `product.audit.read` 事件 |
| L2 口径可解释性 | `metric_source` + `asset`（含五元组版本）+ `sql_ref` 三件套回答「这次结果按哪个口径算的」；**口径解释只用 `asset`（含版本），不用 `sql_ref.asset_ref`**（后者是轻量引用，见 §5.3） | 两侧 | 同 L0 |

**核心取舍**：摘要不可还原语义，所以排障能力依赖 L1；而 L1 的原文本身可能含敏感字面量与用户输入的过滤条件，所以 L1 必须有访问边界、留存期，且明确不作为口径依据（`authority: none`）——它只是排障材料。L0 保证跨层事件面满足 H6305，L1 保证平台侧排障不瞎。

**留存层 L0 / L1 / L2 与 ADR-009 检测分级的消歧规则（已裁决，项目经理，2026-12-26）**

- 本文的 **L0 / L1 / L2 是留存层级，保留不变**：L0 事件层、L1 平台受控原文留存、L2 口径可解释性。（安全侧 12 项裁决已按「L1 原文留存」定稿，改动会波及已交付文本与不变式编号，**本轮不改留存层命名**。）
- **检测分级不使用 L 编号，引用时写全称**：ADR-009 的检测分级已由数据架构师改为**不编号的全称**——**「平台侧自检」**（今天即可做，不依赖后端：同一 agent 内部条目之间的重复与矛盾）与**「跨层检测」**（平台条目与后端已发布模型的度量、维度、时间口径比对）。ADR-009 正文写明「检测分级不使用 L 编号；`L0`/`L1`/`L2` 只指事件 schema 的留存层级」。**本文不改 ADR-009 正文**，只按全称引用（改名提交已落地于分支 `jimmylu/docs-adr-009-conflict-detection` @ `8138345`，未推送）。
- 因此**本文与同批草案里不再出现「检测 L1 / 检测 L2」的写法**：引用检测分级一律写**「平台侧自检」**或**「跨层检测」**；引用留存层级一律写**「留存层 L0 / L1 / L2」**。**两者不得混用。**
- **跨层检测的前置（ADR-009 决策 7）**：**跨层合同 v0.1 定稿（含口径只读端点）+ metric_view 作为一类资产进目录**；在此之前**只做平台侧自检**。因此本文的**留存层 L2「口径可解释性」在过渡期只能基于平台侧已记录的 `metric_source` + `asset`（后端权威事件）回答「这次结果按哪个口径算的」，不做跨层比对**；`asset.version` 的**跨层对齐**与**跨层口径一致性校验**都属**跨层检测**，**待前置满足后启用**，**不得写成已具备**。

**指纹与 L1 的安全要求（安全与治理工程师，2026-12-26）**

*安全要求 1（指纹）*

- 算法：**HMAC-SHA256 + 每部署密钥**；**裸 SHA-256 不接受**。可截断到 32 hex。
- 密钥存放：**事件库与 workspace 之外**（环境变量或密钥管理）；不进仓库、不进事件、不进日志、不进指标标签。
- `fingerprint_version` **含密钥代次**（如 `v1.k1`）；**轮换即换新代次，旧指纹不重算**；疑似泄露**立即轮换**，否则**年度**轮换。
- **不得**提供「输入任意 SQL 算指纹」的接口。
- 指纹**不展示给无审计角色的用户**。
- 指纹对象是 **guard 重写之前的用户原始 SQL**；**重写后的 SQL 不进事件层也不进 L1**。

【事实与影响】现状平台把**重写后**的 SQL 写进会话事件与聊天记录：工具返回 `rewritten`（`src/genie/tools/sql_tools.py:52-57`），`SqlResult.sql` 取自该返回值（`src/genie/session/stream.py:139-141`），聊天服务把事件落盘（`src/genie/chat/service.py:375`）。因此「重写后的 SQL 不进事件层也不进 L1」是**行为变更**，需在实现切片里处理。

*安全要求 2（L1 原文留存）*

- **访问边界**：归属用户 + 审计角色；`header-demo` 期间**只对归属用户**（按 `end_user.id` 匹配）；**治理视图只显示指纹与元信息**；SSO 后加审计角色。**已裁决（项目经理，2026-12-27）**：**SSO 审计角色待身份切片（SSO 落地）定义**——本草案**只留角色名与权限位占位**，**不写成已定**。
- **SSO 审计角色占位（已裁决，项目经理，2026-12-27）**：**待身份切片（SSO 落地）定义**——本草案**只留角色名与权限位占位，不写成已定**：

| 占位项 | 占位值 | 说明 |
|---|---|---|
| 角色名 | `<audit-role-name>` | **待身份切片定义**；本草案不写死具体角色名 |
| 权限位 | `<audit.read>` | **待身份切片定义**；权限位形态与授权来源未定 |
| 生效时点 | SSO 落地后 | `header-demo` 期间**只对归属用户**（按 `end_user.id` 匹配），审计角色尚未生效 |

- **读原文必须写 `product.audit.read` 事件**。
- **留存期（策略值，owner 可复核，一行可改）**：L1 原文 **30 天**（到期删除、指纹保留）；L0 事件 **180 天**（项目经理裁决，2026-12-26）。**已裁决（项目经理，2026-12-27）**：**不分档**——维持 L1 原文 30 天、L0 事件 180 天，**试点前复核一次**。
- **用户清空历史时**：原文随历史删除；**L0 事件保留且用户不可删**；清空本身记 `product.history.cleared` 事件。
- **L1 是个人数据**：文件权限 `0600`、不在 web 静态目录、不进 git、备份同口径。
- **L1 原文永不进模型上下文。**

### 5.3 `sql_ref` 字段定义

| 子字段 | 必填 | 说明 |
|---|---|---|
| `fingerprint` | 必填 | **安全要求 1**：**HMAC-SHA256 + 每部署密钥**（裸 SHA-256 不接受），可截断到 32 hex；对象是 **guard 重写之前的用户原始 SQL**；密钥存在事件库与 workspace 之外，不进仓库/事件/日志/指标标签；不展示给无审计角色的用户；**不提供「输入任意 SQL 算指纹」的接口** |
| `fingerprint_version` | 必填 | 规范化规则版本 **+ 密钥代次**（如 `v1.k1`）；轮换即换新代次、**旧指纹不重算**（疑似泄露立即轮换，否则年度）；两侧规则或代次不同时不做跨侧比对，只做同侧内部聚合 |
| `text_length` | 可选 | 原文长度（字节），用于判断量级；不泄露内容 |
| `query_shape` | 可选 | 粗粒度形状，枚举值 `single`、`union`、`cte`。**原 `statement_kind` 及取值 `single-select` 已改名**（`single-select` 含 H6305 黑名单子串，见 §5.5） |
| `object_refs` | 可选 | **安全要求 3**：受控引用——**类型、数量、受控 id 或哈希**（后端用 `source_id`；平台用 `asset.name` 或表引用的哈希）。**不得写对象全名**；全名只在有审计角色的视图里由目录解析且解析写事件（§4.4） |
| `asset_ref` | 必填（受管查询） | **数据架构师裁决 2**：明确为**轻量引用**——后端 `{kind, name}`（可带 `publication`），平台 `agent_id`；**不得用于 L2 口径解释**（口径解释只用 `asset` 的五元组版本，§5.2） |
| `text_ref` | 可选（平台） | 指向 L1 留存记录的指针（工作区相对路径 + 记录 id）；后端恒 `null` |

**规范化规则（初值，v1）**：解析为文本后去除行尾空白与注释、统一换行 `\n`、关键字大小写归一；标识符与字面量保持原样（改写它们会改变语义）。两侧必须使用同一份规则实现，否则 `fingerprint` 不可比；实现放在哪一侧、是否共用一份代码【待裁决】（两层不互相链接代码，见 `docs/PROJECT.md`）。

### 5.4 风险与取舍

| 风险 | 影响 | 缓解 |
|---|---|---|
| 摘要可被穷举还原（低熵 SQL） | 变相泄露查询内容 | **安全要求 1**：HMAC-SHA256 + 每部署密钥（裸 SHA-256 不接受）；密钥代次进 `fingerprint_version`，轮换即换新代次、旧指纹不重算；`fingerprint` 不进日志与指标标签，不展示给无审计角色 |
| 摘要不可解释，排障失败 | 线上问题定位成本上升 | L1 原文留存 + 事件带 `asset_ref`/`metric_source`；治理页提供「按 correlation id 展开」的原文查看入口（受访问边界约束） |
| 两侧规范化不一致 | 指纹不可比，跨层关联退化为只能靠 correlation id | `fingerprint_version` 必填；过渡期只承诺同侧内部聚合，跨侧只用 `correlation_id` |
| L1 原文留存成为新的泄露面 | 合规风险（原文含字面量、用户输入条件） | **安全要求 2**：访问边界（`header-demo` 期间只对归属用户，SSO 后加审计角色；治理视图只显示指纹与元信息）、读原文写 `product.audit.read`、留存 30 天（策略值）、文件权限 `0600`、不在 web 静态目录、不进 git、备份同口径、**原文永不进模型上下文** |
| 平台原文与「平台不得成为口径权威」冲突 | 治理口径混淆 | 事件与留存记录都标注 `metric_source`；口径解释只认 `metric_source=backend_published_model` + `asset.version` |
| 现状「本人可清空历史」破坏可排障性 | 原文随用户操作消失 | **安全要求 2（已定）**：`sql.clear_history` 时原文随历史删除；**L0 事件保留且用户不可删**（含指纹）；清空本身记 `product.history.cleared` |

### 5.5 与 H6305 断言的兼容（实现约束）

H6305 的断言是对序列化输出做子串黑名单匹配，不是字段级白名单。因此：

- 新增到后端审计读出（`governance.rs:379-391` 的 SELECT 列表）的事件字段名与枚举值，不得包含 `SELECT`、`definition`、`temporary`、`TOKEN`、`PEER`、`OTHER`（大写）、`MARKER`、`BEARER`；同步输出侧还不得包含 `lab.sales`、`orders`、`uc-reader-token`。
  - 反例：字段名 `definition_version`、`temporary_query` 会直接让 `audit_and_status` 变红（该测试当前带 `#[ignore]`，见报告第 3.3 节，但一旦执行即失败）。
  - 正例：`asset_version`、`sql_fingerprint`、`metric_source`。
- 后端加列必须同步更新 `observability.rs` 的断言集合，否则新字段可能绕过脱敏检查。属后端切片范围。

**本草案字段名与枚举值的黑名单自查（安全与治理工程师，2026-12-26）**

- 安全侧新增字段 `mask_applied`、`masked_column_count`、`policy_version`、`session_ref`、`session_source`、`object_refs` **不含**黑名单子串。
- `statement_kind` 的枚举值 `single-select` 含 `select`，**已改名**为 `query_shape`，取值 `single`、`union`、`cte`（见 §3.4 迁移记录、§5.3）。
- 本草案其余字段名与枚举值（`schema_version`、`correlation_source`、`end_user_source`、`version_source`、`metric_source`、`limit_hit`、`duration_scope`、`clock`、`outcome`、`error_class`、`event_type`、`sql_ref` 各子字段）自查**均不含** `SELECT`、`definition`、`temporary`、`TOKEN`、`PEER`、`OTHER`、`MARKER`、`BEARER`、`lab.sales`、`orders`、`uc-reader-token`、`stock_detail`。
- 新增字段或枚举值时必须重跑该自查；**字段名与枚举值不得包含黑名单子串**，否则后端 `audit_and_status` 断言会红。

**本轮（数据架构师裁决 1、2）新增字段与枚举值的自查**

- 新增字段名 `query_id`、`action`，新增枚举值 `version_source: backend_partial`，`metric_source` 的五个取值 `backend_published_model` / `platform_metric_expression` / `platform_context_only` / `platform_freeform_sql` / `unknown`——**均不含** `SELECT`、`definition`、`temporary`、`TOKEN`、`PEER`、`OTHER`、`MARKER`、`BEARER`、`lab.sales`、`orders`、`uc-reader-token`、`stock_detail`。
- 本轮新增字段名 `decision_reason`、`decision_class`——**均不含**黑名单子串；平台侧现有 guard 判定原因取值（`parse_error` / `multiple_statements` / `not_readonly` / `not_available` / `not_authorized` / `unknown_table`）**也均不含**黑名单子串。**`decision_class` 的取值集合由安全侧词表定义**，入库前必须重跑本自查。
- 同批冻结门禁草案新增的 `sequence_sha256` 与 `semantic_parts` 取值**只存在于 `config/freeze/` 基线**，**不进事件层、不进任何被 H6305 断言覆盖的序列化输出**。**已裁决（安全侧）**：**取值现在就改**——`select-list` 改为 **`projection-list`**（基线是新建文件、无兼容负担），**不留「将来进事件层再改」**；**INV-10 定为大小写不敏感**，不留「小写可以过」的灰色地带（见该草案 §3.2）。

**已裁决（安全与治理工程师，2026-12-26）：采纳 ①，不采纳 ②**

- **冲突（事实）**：`action` 按裁决 2 落「来源动作原值」，而平台侧现有动作名含 `agent.get_definition` / `agent.update_definition`（`src/genie/actions/agents.py:342,353`），其中 `definition` **命中 H6305 黑名单子串**；若平台事件的 `action` 原值进入被 H6305 断言覆盖的序列化输出，`audit_and_status` 会红。
- **采纳 ①**：平台原始 `action` **只留在平台侧事件存储与平台日志**；**不进入后端审计读出，也不进入任何被 H6305 断言覆盖的序列化输出**；**跨层只传 `event_type`**（受控词表值，**INV-10** 保证不含黑名单子串）。
- **不采纳 ②**（不为 `action` 排除 H6305 断言作用域）。
- **不为字段命名放宽黑名单**。若将来要动 H6305，**前提是先有字段级白名单**（审计读出只序列化枚举出的字段），黑名单保留做值级兜底——**那是后端规格变更，走 `specs/` 并与 Rust 平台后端工程师会签，不在本次**。

---

## 6. 落地方式

### 6.1 结构化日志格式

两侧都输出单行 JSON（一行一事件），字段取 §3.1 的子集：`ts`、`level`、`logger`、`event_type`、`correlation_id`、`end_user`（有则）、`actor.kind`、`actor.producer`、`outcome`、`error_class`、`duration_ms`、`message`。

- 平台：`logging` + 自写 JSON formatter（零新依赖）；现状 3 个 logger、2 处调用（`src/genie/api/common.py:100`、`src/genie/streaming.py:133`）改为结构化字段。
- 后端：现状只有 4 处 `eprintln!`、无 `tracing`/`log` 依赖。建议先做零依赖的单行 JSON 输出；是否引入 `tracing` + `tracing-subscriber` 属新依赖，按 AGENTS.md 第 8 条需先确认用途与维护状态，【待裁决】。
- 硬约束（**安全要求 7**）：日志**不得**含令牌、SQL 原文、对象全名（与 H6305 同口径）；**日志里不放 `sql_ref.fingerprint`**；`message` 自由文本不得含令牌、SQL 原文、对象全名，且不作为判定依据。
- **安全要求 7**：审计事件**不得只经应用日志留存**——**审计落盘与日志分离**；**日志外发第三方需批准**。

### 6.2 指标端点形态

- 平台新增 `GET /metrics`；后端在既有 router（`crates/metric-api/src/lib.rs:47-48`，已有 `/healthz`、`/readyz`）加 `GET /metrics`。Prometheus text exposition 格式，手写输出、零依赖（是否引 `metrics`/`prometheus` crate【待裁决】）。
- **安全要求 7（暴露面）**：`/metrics` 走**单独管理监听**（`127.0.0.1` 或内网）+ **运维凭据**，**不上用户面端口**；与用户面同进程时，该路由**必须要求运维 bearer 且不进 CORS**。
- 最小指标集（全部低基数）：
  - `events_total{event_type, outcome, service}`（计数）
  - `denied_total{error_class, service}`（拒绝分类计数）
  - `duration_ms` 直方图（按 `event_type`）
  - `events_missing_correlation_total{service}` 与 `events_missing_end_user_total{service}`（过渡期进度指标：这两个计数归零即表示字段补齐）
  - `events_unclassified_total{service}`（**安全要求 8**：`unclassified` 允许但必须计数，并有归零计划。**已裁决（项目经理，2026-12-27）**：`unclassified` 与 `lossy_code` 同类——**试点前 `unclassified` 计数必须为 0**，否则审计不可信；过渡期允许存在但必须计数并有归零计划）
  - `guard_pass_backend_rejected_total`（**已裁决（项目经理，2026-12-27）：采纳为指标**——guard 放行但后端拒绝的计数）
- 禁止高基数标签：`end_user.id`、`correlation_id`、`asset.name`、`resource.id` 一律不得进指标标签（会打爆基数并变相泄露）。**安全要求 7**：标签值**不得含对象名、用户 id、SQL 片段**；`sql_ref.fingerprint` 不进指标标签。

### 6.3 correlation id 传递路径

```text
前端 web/src/lib/api/client.ts（唯一 fetch 出口）
  └─ 每次 request 生成 canonical UUID v4（crypto.randomUUID()），写请求头 X-Correlation-Id
      ▼
平台 FastAPI 入口中间件（新增）
  └─ 读 X-Correlation-Id；缺失/非法则生成；写入请求上下文（contextvars 或 Request.state）
  └─ 回写响应头 X-Correlation-Id（前端可据此把一次问数的多轮请求串起来）
      ▼
平台内部：ActionContext / 审计 / 历史 / 会话事件 / 结构化日志都带同一 id
      ▼
平台 → 后端（目标态，现状零调用）
  └─ 透传同一 id；后端两条查询路由的路径 id 必须是 canonical UUID v4
```

**关键事实（决定了 id 的格式）**：后端两条查询路由都强制路径 id 为 UUID v4 + RFC4122 变体 + `to_string() == raw`（`crates/metric-api/src/catalog/managed.rs:162-171`、`crates/metric-api/src/query.rs:100-103`），不满足直接 `400 INVALID_QUERY_ID` / `INVALID_REQUEST`。

**两种接线方案**：

| 方案 | 做法 | 代价 | 结论 |
|---|---|---|---|
| A：correlation id 直接当路径 id | 一次平台请求 = 一次后端调用，路径 id = correlation id，后端零改代码即可落进 `metric.events.query_id` | 语义混淆（`query_id` 的语义是**查询任务 ID**，不是请求 id）；一次问数内多次后端调用会撞 `DUPLICATE_QUERY_ID`（`query.rs` 的 `Admission::Duplicate` → 409） | **已否决（裁决 4）** |
| B：correlation id 与 query_id 分离 | 后端事件同时落 `correlation_id`（请求级）与 `query_id`（执行级），多次调用共享 correlation、各自 query_id | 后端需加列（`metric.events` + 读出 SELECT + H6305 断言同步），属后端切片 | **已采纳（裁决 4）** |

**过渡期做法（裁决 4）**：平台侧自生成 correlation id，事件带 `correlation_source: platform`；字段缺失一律显式标注（如 `correlation_source: absent`），**不静默留空**。跨层透传与后端加列随身份透传切片（item 21）落地，属 §6.4 步 7—8。

**无 id 的后端路径**：`/v1/compile`、`/v1/interop/assess` 与目录读路由都没有 id 概念，这些事件过渡期 `correlation_id: null` + `correlation_source: "absent"`。

### 6.4 最小可行实现顺序

| 步 | 内容 | 侧 | 依赖 |
|---|---|---|---|
| 1 | 请求中间件：生成/透传 correlation id、回写响应头；审计与历史条目加 `correlation_id` + `correlation_source` | 平台 | 无（读旧记录向后兼容） |
| 2 | 审计/历史条目补 `event_type`、`outcome` + `error_class`、`duration_ms` + `duration_scope`、`row_count`、`truncated` + `limit_hit`、`metric_source`、`authoritative` | 平台 | 无（从现有 `status`/`elapsed_ms`/`truncated` 映射） |
| 3 | 结构化日志（单行 JSON）+ `GET /metrics`（低基数指标 + 两个「缺失字段」进度计数） | 平台 | 步 1 |
| 4 | guard 判定码入事件（拒绝可分类）；身份解析层（401/403）产生拒绝事件；身份切换事件 | 平台 | 步 2 |
| 5 | 补齐现状不写审计的数据访问路径（问数工具、仪表盘取数、目录样例、评测），全部标 `authoritative: false` | 平台 | 步 2 |
| 6 | `sql_ref` 指纹（HMAC + 规范化 v1）与 L1 受控原文留存的访问边界 | 平台 | 步 2 + 安全裁决 |
| 7 | 后端：`/metrics`、结构化日志行、`metric.events` 加 `correlation_id`/`end_user` 列并同步 H6305 断言 | 后端（`specs/` 切片） | 安全会签 |
| 8 | 跨层透传（平台调用后端时带身份头 + correlation 头），数据访问类事件改为后端唯一产生 | 两侧 | 身份透传切片（ADR-007 决策 3） |

**已裁决（项目经理，2026-12-26，裁决 3）**：步 1—6 纯平台侧，**与 item 23 的 P0 CI 修复并行、互不阻塞**；步 7—8 **绑定身份透传切片（item 21），不单独排期**。步 7—8 仍须与后端切片和安全会签同批，不得先切流量后补字段（与 ADR-007 决策 4(b) 的前置条件一致）。

---

## 7. 裁决与会签

§7.1 是项目经理 2026-12-26 的裁决与落点；§7.2 是安全与治理工程师 2026-12-26 已定的安全要求与落点；**§7.3.1 是项目经理 2026-12-27 的六项裁决与落点，§7.3.2 是仍待会签的项**。正文里标【待裁决】且未出现在 §7.1、§7.2、§7.3.1 的条目（例如是否引入 `tracing`/`metrics` 依赖、规范化实现放哪一侧）同样**未定**，不得当作已定。

### 7.1 已裁决（项目经理，2026-12-26）

| 裁决 | 内容 | 落点 |
|---|---|---|
| 1 | schema 版本：事件层用语义化 `schema_version` 字段（不是路径版本）；v0 为草案期，允许调整，但每次调整必须更新 `schema_version` 并写迁移说明；字段只增不减，删除或改义必须升版本；v1 在跨层合同 v0.1 定稿时冻结；兼容期到身份透传切片落地为止 | §3.1 `schema_version` 行；新增 §3.4「版本与迁移」（含 v0 规则、字段只增不减、v1 冻结时点、迁移说明放哪、v0 调整记录） |
| 2 | 过渡期平台数据访问类事件不进审计权威面：标 `authoritative: false`；治理页在统一前必须显示覆盖范围标注 | §3.1 `authoritative` 行；§4.1「过渡期」与新增的覆盖范围标注要求 |
| 3 | MVP 排期：步 1—6 纯平台，与 item 23 的 P0 CI 修复并行、不阻塞；步 7—8 绑定身份透传切片（item 21），不单独排期 | §6.4 表下新增的排期段 |
| 4 | correlation id 走方案 B（后端加列），方案 A 否决（`query_id` 语义是查询任务 ID，复用会撞 `DUPLICATE_QUERY_ID`）；过渡期平台侧自生成，事件带 `correlation_source: platform`，缺字段显式标注、不静默留空 | §3.1 `correlation_id` 与 `correlation_source` 行；§6.3 方案表改为「结论」列并标注否决/采纳；§3.4 迁移记录 |
| 5 | 后端 `actor` 本轮不改名（会破坏 15 个能力位与既有合同）；schema 用 `actor{kind: service 或 principal}` 显式区分同名不同义，并在跨层合同 v0.1 写清；是否改名由数据架构师与 Rust 平台后端工程师在身份透传切片评估 | §3.1 `actor` 行（`{kind, name, producer, principal_kind}`）；§3.2 第 2 条；§3.3 `actor` 行；§3.4 迁移记录；改名评估转入 §7.3 |
| 6 | 平台资产版本本轮不补齐：用 `version_source: missing` 显式标注，等 metric_view 作为一类资产进目录时一起做版本化 | §3.1 `asset` 与 `version_source` 行；§3.4 迁移记录 |

裁决 7—10 与两条补充（评测与冻结的关系）落在同批的 `docs/agent/specs/2026-12-26-metric-definition-freeze-gate-draft.md` §8.1。

### 7.2 已定（安全与治理工程师，2026-12-26）

| 安全要求 | 内容 | 落点 |
|---|---|---|
| 1 指纹 | HMAC-SHA256 + 每部署密钥，裸 SHA-256 不接受；密钥在事件库与 workspace 之外，不进仓库/事件/日志/指标标签；`fingerprint_version` 含密钥代次（`v1.k1`），轮换换新代次、旧指纹不重算，疑似泄露立即轮换否则年度；可截断 32 hex；不提供「输入任意 SQL 算指纹」接口；不展示给无审计角色用户；对象是 guard 重写之前的用户原始 SQL，重写后的 SQL 不进事件层也不进 L1 | §5.2「安全要求 1」块；§5.3 `fingerprint`、`fingerprint_version` 行；§5.4 第一行 |
| 2 L1 原文留存 | 访问边界 = 归属用户 + 审计角色，header-demo 期间只对归属用户（按 `end_user.id` 匹配），治理视图只显示指纹与元信息，SSO 后加审计角色；读原文写 `product.audit.read`；留存原文 30 天（到期删除、指纹保留）、L0 事件 180 天（项目经理裁决，**策略值、owner 可复核**）；清空历史时原文随历史删除、L0 保留且用户不可删、清空记 `product.history.cleared`；L1 是个人数据（`0600`、不在 web 静态目录、不进 git、备份同口径）；原文永不进模型上下文。**已裁决（项目经理，2026-12-27）**：**30/180 天不分档**（维持 L1 原文 30 天、L0 事件 180 天，**试点前复核一次**）；**SSO 审计角色待身份切片（SSO 落地）定义**，草案**只留角色名与权限位占位**、不写成已定 | §5.2 L1 行与「安全要求 2」块；§5.4 第四、六行；§7.3.1 裁决 2、3 |
| 3 拒绝不带对象全名 | 事件层只带受控引用 `object_refs`（类型、数量、受控 id 或哈希）；全名只在有审计角色的视图里由目录解析且解析写事件；平台审计事件的 `summary` 去掉表名与查询片段，面向用户的错误响应可保留表名 | §3.1 `summary` 行；§4.4；§5.3 `object_refs` 行 |
| 4 身份切换 | header-demo 期间 `session_ref: null` + `session_source: "absent"`，事件 `authoritative: false`、不作证据；SSO 后取服务端签发会话标识的哈希或短 id，绝不存令牌或前缀 | §3.1 `session_ref`、`session_source` 行；§3.5 成对不变式；§4.3 身份切换行 |
| 5 header-demo 落 `end_user` | 四条同时满足（`end_user_source: "header-demo"` + `auth` 标未认证；消费者先判 `== "sso"` 才能当已认证；治理页显示来源并标「未认证」；不得作为「越权为 0」验收或对外承诺依据）；机器不变式（`end_user.id` 非空 ⟺ `end_user_source != absent`；后端 `null` + `absent`；不得用共享 Bearer 或目录身份填；后端 `end_user.id` 不得等于 `actor.name`） | §3.1 `end_user`、`end_user_source` 行；§3.5 |
| 6 审计写入可靠性 | 按动作类型三种：状态变更类失败即回滚；数据访问类先落盘再返回、sink 不可用 fail-closed 拒绝服务；只读元数据浏览允许写失败后告警计数但必须进 `/metrics` 与 readiness。平台现状三条都不符，属行为变更，**排期见 item 41**。**已裁决（项目经理，2026-12-27）：item 41 排期在身份透传之前** | §4.4；§7.3.1 裁决 6 |
| 7 `/metrics` 与日志 | `/metrics` 单独管理监听（`127.0.0.1` 或内网）+ 运维凭据、不上用户面端口，同进程时要求运维 bearer 且不进 CORS；标签禁高基数且标签值不得含对象名、用户 id、SQL 片段；日志不放 `sql_ref.fingerprint`；`message` 不得含令牌、SQL 原文、对象全名；审计不得只经应用日志留存（落盘与日志分离）；日志外发第三方需批准 | §6.1、§6.2 |
| 8 词表 | `event_type`/`outcome`/`error_class`/`error_code` 由安全侧维护一份、两侧共用、机器门禁校验，落点 `config/audit/event-vocabulary.json`（项目经理裁决，**内容由安全侧交付**）；命名采纳 `end_user`、`outcome`+`error_class`+`error_code`、`sql_ref`，安全侧 `subject`、`decision`+`result`、`query_ref` 作废，`scope` 只作聚合名；机器不变式；`unclassified` 允许但必须计数 `events_unclassified_total` 并有归零计划；数据访问类补 `mask_applied`、`masked_column_count`、`policy_version`。**第八轮对齐**：不变式按 **INV 编号**引用（条数与机器形态一律以词表为准）；校验测试 `tests/test_audit_vocabulary.py` 本机 **9/9 通过**；`config/audit/code-mapping.md` **仍在收尾**（无码错误面按来源填 `outcome`、后端 `CONFLICT` 映射为 `conflict`、HTTP 兜底补规则、**无码 401 兜底在 §6.1 补一行**），**哈希随后报**——按「**待安全侧交付**」写，**不写具体哈希、不写行数**，**入库后做一次引用核对（INV 编号与机器形态照抄、不改写）**。**第九轮（2026-12-27）按安全侧最新答复更新到 `revision` 7**：`error_class` 是六个**类名**——`authz`（`not_authorized` / `not_available` / `forbidden`）、`authn`（`missing_identity` / `unknown_identity` / `credential_invalid`）、`validation`、`state`、`execution`、`unclassified`；**`authn` / `authz` 已在词表内，不是词表外取值**（与 INV-01 `denied ⇔ authz`、INV-02 `unauthenticated ⇔ authn` 一致）；**`unclassified` 的约束**：INV-06 只豁免「`outcome ⇒ error_class`」方向，且 `error_class = unclassified` 仍要求 `outcome` 属于非 success 的 `allowed_outcomes`；**归零计划**：与 `lossy_code` 同类，**试点前计数必须为 0**，过渡期允许存在但必须计数并有归零计划。**词表与校验测试在本分支未入库**（安全侧工作区 `sec-authz-audit`、分支 `jimmylu/sec-authz-audit`，尚未提交），本文只引用、不代写；**本草案自拟的 `error_class` 子类初值表与自拟不变式编号均已删除**（取值与编号一律以词表为准）；新增 `decision_reason` / `decision_class` 两个字段（**`decision_class` 已裁决为独立字段**） | §3.1 `outcome`、`error_class`、`decision_reason`、`decision_class` 与三个新字段行；§3.3 对齐表与词表归属段；§3.4 迁移记录；§3.5；§5.5 自查；§6.2 指标集；§7.3.1 裁决 1、5、6 |
| 9 拒绝类事件覆盖 | 运行时 422、401、403、5xx 都要进审计；拒绝事件可做有界聚合或限流但不得完全不记；建议单列 `guard_pass_backend_rejected_total`。**已裁决（项目经理，2026-12-27）**：**`guard_pass_backend_rejected_total` 采纳为指标**（guard 放行但后端拒绝）；**401 记 `unauthenticated` + `authn`、403 与用 404 掩盖的授权拒绝记 `denied` + `authz`，两者不得混** | §4.3 拒绝行；§6.2 指标集；§7.3.1 裁决 1、4 |
| H6305 命名 | 安全侧新增字段不含黑名单子串；`statement_kind`/`single-select` 改名 `query_shape`/`single`；本草案全部字段名与枚举值自查通过 | §5.5 自查块；§3.4 迁移记录 |
| 10 读 agent 定义进审计（本轮新增） | **读 agent 定义（`agent.get_definition` / `agent.update_definition` 这类）必须进审计**——**实测可复现的越权读取**，会泄露**可信资产 SQL** 与 `column_values`；词表新增事件类型 **`product.resource.read`**（**安全侧已并入 revision 2**），本文只引用、不代写词表内容 | §4.3「补充」块 |
| `action` 撞 H6305（本轮裁决） | **采纳 ①，不采纳 ②**：平台原始 `action` 只留在平台侧事件存储与平台日志，不进入后端审计读出、也不进入任何被 H6305 断言覆盖的序列化输出；跨层只传 `event_type`（受控词表值，INV-10 保证不含黑名单子串）；**不为字段命名放宽黑名单**；将来若要动 H6305，前提是先有字段级白名单（审计读出只序列化枚举出的字段），黑名单保留做值级兜底——属后端规格变更，走 `specs/` 并与 Rust 平台后端工程师会签，不在本次 | §3.1 `action` 行；§5.5 末段；§7.3.1（原第 8 项，已裁决） |

### 7.3 已裁决（项目经理，2026-12-27）与仍待会签

#### 7.3.1 已裁决（项目经理，2026-12-27，原 §7.3 六项）

| 裁决 | 内容 | 落点 |
|---|---|---|
| 1 | **401 与授权子类边界**：**401 记 `outcome = unauthenticated` + `error_class = authn`（身份未认证）；403 与用 404 掩盖的授权拒绝记 `outcome = denied` + `error_class = authz`（已认证但无权）；两者不得混**。**`authn` / `authz` 已在安全侧词表内**（revision 7 的六个类名），与 **INV-01（`denied ⇔ authz`）**、**INV-02（`unauthenticated ⇔ authn`）** 一致；**不是词表外取值** | §3.1 `outcome`、`error_class` 行；§3.5 机器不变式块；§4.3 拒绝行 |
| 2 | **30/180 天不分档**：维持 L1 原文 **30 天**、L0 事件 **180 天**，**试点前复核一次** | §5.2 留存期行；§7.2 第 2 项 |
| 3 | **SSO 审计角色**：**待身份切片（SSO 落地）定义**；草案**只留角色名与权限位占位**，**不写成已定** | §5.2 访问边界行；§7.2 第 2 项 |
| 4 | **`guard_pass_backend_rejected_total` 采纳为指标**（guard 放行但后端拒绝） | §4.3 拒绝行；§6.2 指标集；§7.2 第 9 项 |
| 5 | **`unclassified` 归零计划**：与 `lossy_code` 同类——**试点前 `unclassified` 计数必须为 0**，否则审计不可信；**过渡期允许存在但必须计数并有归零计划**。约束：INV-06 只豁免「`outcome ⇒ error_class`」方向，且 `error_class = unclassified` 仍要求 `outcome` 属于非 success 的 `allowed_outcomes` | §3.1 `error_class` 行；§3.5 机器不变式块；§6.2 指标集 |
| 6 | **`decision_class` 采纳为独立字段**（授权类 vs 校验类的可还原分类，不折叠进 `error_class`）；**平台 `_refusal` 丢弃 `exc.reason` 的修复归属 item 57（含工具路径）**；**后端 `actor` 本轮不改名，用 `actor{kind}`**；**item 41 排期在身份透传之前**（已裁） | §3.1 `decision_class` 行；§4.4 落盘可靠性段；§7.1 裁决 5；§7.3.2 数据架构师第 1 项 |

**原第 8 项（`action` 撞 H6305）** 已在上一轮裁决（采纳 ①，不采纳 ②），落点见 §3.1 `action` 行与 §5.5 末段。

**日志外发第三方需批准**：**保持为约束，不改**（批准流程与留痕方式仍待会签，见 §7.3.2）。

#### 7.3.2 仍待会签

**安全与治理工程师**

1. **日志外发第三方的批准流程与留痕方式**（约束本身已定：日志外发第三方需批准；流程与留痕待定）。
2. `code-mapping.md` 的**哈希与最终内容**（待安全侧交付；**入库后做一次引用核对**：INV 编号与机器形态**照抄、不改写**）。

**数据架构师**

1. 后端 `actor` 列是否改名（**已裁：本轮不改名，用 `actor{kind}`**；是否改名由数据架构师与 Rust 平台后端工程师在身份透传切片评估）。
2. `metric_source` 五取值与 `asset.version` 五元组已由数据架构师裁决（§3.6）；后续如需增删取值，按 §3.4 的版本规则走（**v1 冻结后不得删枚举**）。

---

## 8. 与既有文档的关系

- `docs/decisions/007-process-and-mode-boundaries.md`：决策 3（身份透传、平台只转发不做权限判定）、决策 4（过渡期条款 (a)(b)(c)、退役条件 0—3）、决策 5（后端 YAML 唯一权威、冲突检测另立 ADR）是本草案的边界来源。
- `specs/063-catalog-acceptance/spec.md` H6305：后端脱敏硬约束，本草案 §5.5 是它的实现侧约束。
- **安全侧交付物（未入库，路径待入库）**：审计统一草案（字段模型、迁移路径 S0—S4、治理页合并展示、留存与导出）与授权冻结退役草案（授权冻结与退役判据 C0—C7）。本草案补充可观测侧（结构化日志、指标、correlation 传递路径）与 SQL 文本口径，字段对齐见 §3.3；步 7—8 与其 C2/C7 同批。**本仓库分支内不存在这两个文件，本文不代写、不从别处搬运。**
- **ADR-009（口径冲突检测、提示方式、名称映射与版本协商；数据架构师主笔）**：已落地为草案 `docs/decisions/009-conflict-detection-and-version-negotiation.md`（分支 `jimmylu/docs-adr-009-conflict-detection`，**未推送**；会签前不作为实现或排期依据）。范围＝冲突检测规则 + 提示方式 + 版本协商（含名称映射与显示名）。**决策 7 前置**：**跨层检测**的前置是**跨层合同 v0.1 定稿（含口径只读端点）+ metric_view 作为一类资产进目录**，在此之前**只做平台侧自检**。本草案与冻结门禁草案都不做语义判断：门禁按**字段**冻结，事件层按 `metric_source` **记录**口径来源（§3.6），「谁才是口径」由 ADR-009 判。**本文的留存层 L0/L1/L2 保留；ADR-009 的检测分级已改为不编号的全称「平台侧自检」「跨层检测」，检测分级不使用 L 编号、引用时写全称**（§5.2）。
- 跨层合同 v0.1（尚未成文）：`schema_version` 的 v1 冻结时点、`actor.kind` 的 `principal`/`service` 语义差异、correlation id 的透传头与后端加列方案，都必须在该合同里写清（裁决 1、裁决 4、裁决 5）。
- 平台层规格落点：本文是草案，落地时按 AGENTS.md 的规格体系边界，平台侧改动走 `openspec/changes/`，后端合同改动走 `specs/` 切片，两边互相引用。
- **同批冻结门禁草案 `docs/agent/specs/2026-12-26-metric-definition-freeze-gate-draft.md` §3.8 与 §8.12（项目经理 2026-12-27 第十五轮裁决；安全与治理工程师复核中）**：冻结例外登记的**封闭谓词集与 `expires_at` 兜底**（`path_exists` / `path_absent` / `gate_mode_equals` / `adr_exists` / `all_of` / `any_of`，嵌套不超过两层；带 `expires_when` 必须同时带 `expires_at`、两者取先到者；门禁每次检查求值，未知 / 缺失 / 类型不符 / 求值出错一律失败；`retired` 即过期）、**例外范围白名单两类**（(a) `benchmarks` 现行、(b) owner 裁决的错误映射纠正＝仅 `knowledge_store.synonyms` 与 `instructions` 的单条删除）、**签署记录格式**（`approvals/` 下正好两个文件、`role` 与 `signer` 两个独立字段、`conclusion` 只有 `approved` 通过、`date` 为 ISO 8601 日期、`ref` 指向 change 目录内的 owner 裁决记录文件、PR 描述不算记录）与**引用可解析性语义澄清**（对检查时的仓库状态求值）**都是冻结门禁侧的机器判定**。**本文侧影响仅限**：① **不新增字段、不改枚举取值**（`schema_version` 不变、无迁移记录）；② 运行时写路径拒绝已冻结条目按 **INV-15** 记 `rejected` + `state`（`invalid_state`）（§4.3）；③ **会签记录与例外登记不进事件层、不进任何被 H6305 断言覆盖的序列化输出**；④ **冻结门禁拒绝仍按安全要求 9 进审计**，本轮不改变该口径。**第十五轮定稿（项目经理 2026-12-27，覆盖同日早些时候「两种形式」的说明）**：冻结门禁侧 **`approval_ref` 一律是 change 目录**（三条目录断言不动），**新增「目录内路径引用」断言**管 `approvals[].ref` 与会签记录的 `ref`（repo 相对路径正则、文件真实存在且不是目录、`approvals[].ref` 必须在 `<approval_ref>/approvals/` 下、会签记录 `ref` 必须正好是 `<approval_ref>/owner-decision.md`、内容非空、(b) 类另加 `owner-decision.md` 必须存在）；**例外条目的 `approvals[]` 只留 `role` + `ref`、内联会签副本一律删除**；**`change_ref` 为 `null` 即缺失即失败**（未执行删除的例外不得当作有效例外）；**(a) 类范围改为 `<approval_ref>/benchmark-exceptions.json` 逐题清单**（六条断言，**清单须带顶层 `agents` 字段**）；**§3.2 四条口径（安全与治理工程师已确认）**——question key 只对 `question` 字符串算（agent 名是外层 key、`expected_sql` 是 value，都不进 key）、去首尾空白只用 ASCII 显式集合 U+0020 / U+0009 / U+000A / U+000D / U+000C / U+000B 且不得用 `str.strip()` / `str::trim()`（Unicode 空白与零宽字符算内容）、清单内重复哈希即失败且同一 agent 内题面规范化后相同判基线 key 冲突不得静默覆盖、同步判据五条（清单是允许集、清单里的哈希在基线里不存在不失败）；**数据架构师两项**（`sequence_sha256` 拼接分隔符、`gates.json` key 名对齐时同步改写谓词并重新双签）——**这些都在冻结门禁侧，本文侧无字段/枚举变更，`schema_version` 不变、无迁移记录**。**本文不代写安全侧交付物、不代签会签记录、不改 ADR 正文。**
