# 口径唯一性冻结门禁草案（平台侧过渡期）

> 用途：平台工程侧主笔的**规格草案**，供安全与治理工程师、项目经理、数据架构师会签。**只写文档**：不改代码、不改 workflow、不动任何外部状态。
> 基线：本工作区 `jimmylu/docs-spec-drafts-data` @ `5412fa8`（Merge PR #7）。
> 写法约定：**【事实】**＝本基线代码直接读到，给 `文件:行号`；**【推断】**＝由事实推出、未执行验证；**【待裁决】**＝需要人定；**【已裁决】**＝项目经理 2026-12-26 已定（见 §8.1）；**【已定（安全侧）】**＝安全与治理工程师 2026-12-26 已定（见 §8.2）；**【待会签】**＝仍待安全与治理工程师或数据架构师会签（见 §8.3）。
> 相关文档：`docs/decisions/007-process-and-mode-boundaries.md`（ADR-007 决策 4 过渡期条款 (a)、决策 5）、**安全侧交付物（未入库）**：授权冻结退役草案（安全与治理工程师主笔，授权冻结门禁与退役判据 C0—C7，**路径待入库**；本文只引用其结论，不代写、不搬运）、`/tmp/platform-metricview-gate-report.md` 第 8 节第 5 项。
> 修订记录：2026-12-26 按**项目经理裁决**修订（裁决 7—10 与两条补充落到 §1.2、§1.4、§3.3、§3.4、§5、§8.1）。裁决 1—6 落在同批的 `docs/agent/specs/2026-12-26-cross-layer-event-schema-draft.md` §7.1。**仍待安全与治理工程师、数据架构师会签的项保留为待会签，见 §8.2、§8.3。**
> 修订记录（第二轮）：2026-12-26 吸收**安全与治理工程师对本文的要求**（门禁 mode 两条规则、不重复实现 SqlGuard 断言、基线只存哈希/只读/不从 workspace 加载、失败信息只打 key 与哈希、`approval_ref` 必须可解析、`config/freeze/exceptions.json` 与四类不允许例外、运行时 422 进审计），落到 §3.1、§3.2、§3.3、§3.5、§3.6、新增 §3.8、§6、§8.2。**仍待会签项见 §8.3。** 安全侧后续独立交付 `config/audit/event-vocabulary.json` 与 `config/freeze/authz-surface.json`，本文只引用、不代写内容。
> 修订记录（第三轮）：2026-12-26 按**项目经理第二轮 tier 裁决**修订（A + B 全部阻断、字段级默认 + `trusted_assets` 逐条判定、混合条目整条记 A + `semantic_parts`、tier 变更视为基线变更需双签），落到 §1.1、§1.2、新增 §1.5、§3.2、§3.3、§3.4、§3.6、§3.7、§3.8、新增 §8.4。**未改 `docs/PROJECT.md`**（该文件由项目经理派 worker 处理）。与安全侧一致处保持不变：`config/freeze/` 共用目录、基线只存哈希、`approval_ref` 必须可解析、`exceptions.json` 四类不允许例外、门禁 mode 两条规则。
> 修订记录（第四轮）：2026-12-26 按**数据架构师的 5 项语义裁决与两条必改**修订——裁决 1（`metric_source` 五取值与「冻结按字段 / 口径归属按内容」）落到 §1.2 A 档理由段；裁决 2（`asset.version` 后端权威、`version_source` 三取值、`query_id`/`action` 字段、`error_code` 举例、`sql_ref.asset_ref` 轻量引用）落在同批事件 schema 草案 §2、§3.1、§3.4、新增 §3.6、§4.1、§5.2、§5.3；裁决 3（`instructions` 拆条目三条规则 + `sequence_sha256`）落到 §3.2；裁决 4（B 档与 A 档同批冻结、判据分开；P2 阻断时 A 与 B 同时 block；写入路径补全）落到 §1.2 迁移义务列、§3.3、§3.5、§5；裁决 5（与 ADR-009 的边界）落到 §7、§8.5。**必改一**：`--approve-ref` 示例改为仓库内真实存在的引用（`docs/decisions/` 只有 001—007，`openspec/changes/` 只有 `archive`），落到 §3.4、§3.6。**必改二**：本文与事件 schema 草案引用的两份安全侧草案在本分支不存在，全部改为「安全侧交付物（未入库），路径待入库」，**不代写、不从别处搬运**（本文件第 6 行、§3.3、§6）。新增 §8.5。**双签口径不变**：产品负责人 + 数据架构师（项目经理裁定）。
> 修订记录（第五轮）：2026-12-26 按**项目经理第三轮裁决**修订——`knowledge_store.joins` 与 `knowledge_store.column_values` **纳入按字段整体冻结**（从 C 档升入冻结），C 档收窄为只剩 `tables` / `name` / `description`；tier 判据不变（含来源口径/过滤口径的条目按内容升 A）；落到 §1.1、§1.2（tier 表新增一行 + C 档行收窄 + 新增说明段）、§1.4（记录）、§3.2（基线示例与规范化）、§3.3（拆行）、§3.5（动作表与同动作写入段）、§4 F4、§5、新增 §8.6。**与数据架构师裁决 1 的 `platform_context_only` 分类不冲突**（字段冻结按字段、归属按内容）。**默认 tier 记 B 的命名归属仍待数据架构师与产品负责人确认**（§1.2 末条、§8.6 末段）。
> 修订记录（第六轮）：2026-12-26 按**项目经理第四轮裁决**修订——① C 档收窄后的两处同步核对（§1.2 分档行、§3.3 差异规则行，§8.1 裁决 7 行标注被收窄）；② **例外登记替代整体解冻 B 档**（O13 基准题改造走 `config/freeze/exceptions.json`，`approval_ref = openspec/changes/catalog-metric-view-assets`，范围限 `benchmarks` 且仅限该 change 目录内的题，必带到期，例外不得覆盖「冻结期不得新增含 A 档字段的 agent」）；③ **新增 §1.6 解冻顺序与判据**（四步任一步未完成不得进入下一步；附加判据「不得早于评测集每题口径来源均指向已发布 metric view」；过渡期改造后的基准题标注「期望口径来源：平台侧（过渡期）」；评测不得以平台侧 `sql_expressions` 为口径依据）；④ **60 题集入库要求**（每题必须带口径来源标注，否则入库即成为第二份无版本口径权威）。落到 §1.4（改写为机制与判据，取代第三轮「只做记录」）、新增 §1.6、§3.8、§4、§8.1、§8.6 裁决 3、新增 §8.7。**标注形态仍待定**（`Benchmark` 无口径来源字段，需平台切片；本轮不改代码）。
> 修订记录（第七轮）：2026-12-26 按 **ADR-009（`docs/decisions/009-conflict-detection-and-version-negotiation.md`，草案，数据架构师主笔，分支 `jimmylu/docs-adr-009-conflict-detection` @ `61f60b6`/`092af98`，未推送）核实的两处事实**修订——① **例外登记的前置与硬断言**：`openspec/changes/catalog-metric-view-assets` 目录在仓库内尚未创建，ADR-009 决策 8 已写明「例外登记生效前该目录必须先创建，否则门禁『引用必须可解析』的断言会失败」；§3.4 的机器断言由「正则 + 可解析」一条**拆成「正则形式」与「存在性」两条硬断言**（目录或文件不存在即失败，不只过正则）；落到 §3.4、§3.8。② **定性统一为「草案，尚未实现」**：冻结门禁本身、基线 `config/freeze/metric-definitions.json`、`config/freeze/exceptions.json` 在仓库内**都不存在**（`config/` 目前只有 `users.yaml`；`tests/` 下无冻结检查器），落到新增的「实现状态」块、§0、§3.1 落点表、§3.6 失败信息样例、§5。③ **跨层检测的前置口径对齐**（ADR-009 决策 7）落到同批事件 schema 草案 §3.6、§4.1、§5.2、§8：L2 跨层检测的前置是跨层合同 v0.1 定稿**且** metric_view 进目录，在此之前**只做 L1 平台侧自检**。
> 修订记录（第八轮）：2026-12-26 按**安全与治理工程师的基线更正与三条发现**修订——① **授权调用点基线更正为 16 处**（不是 12 处；12 是入口路径数），键为「文件 + 所在符号 + 被调用者」、**不含行号**，口径用**集合相等**（增减都失败，**减少同样是失败**），落到 §0、§3.3 附加断言、§6 分工边界、§8.2；② **新增 §3.9「扫描类门禁：无法解析的文件必须判失败」**（不得静默跳过，否则漏掉整个文件），并写明解析器版本必须与 `requires-python`（`pyproject.toml:5` `>=3.14`）一致——`src/genie/session/stream.py:144` 的 `except ValueError, KeyError, TypeError:` 是 **PEP 758**，在 3.14 合法、在 ≤3.13 是 SyntaxError；本轮**只读核查结论**是**不是死代码、也不需要修**（被 `loop.py:18`、`chat/service.py:29`、`tests/test_session_stream.py:14` 导入；pytest 通过是因为 uv 环境是 Python 3.14.8，收集 557 个测试无错误）；③ 与 ④（判定原因字段、引用安全侧已交付词表与 INV-11）落在同批事件 schema 草案第五轮。
> 修订记录（第九轮）：2026-12-26 按 **owner 定位裁定与安全侧三项裁决**修订——① **owner 已确认 metric_view 定位**（定义与裁决唯一在后端 metric_view；装配与提示词注入在智能体与平台层；平台不得另建口径定义、不得把后端资产复制成权威），落到 §1.3 新增块，**只改定性、不改判据**；全文检索未发现把该定位写成「待确认 / 待评估 / 待 owner 确认」的表述。② **`action` 撞 H6305：采纳 ①，不采纳 ②**（平台原始 `action` 只留在平台侧事件存储与平台日志，不进后端审计读出、不进任何被 H6305 断言覆盖的序列化输出；跨层只传 `event_type`；不为字段命名放宽黑名单；将来若动 H6305，前提是先有字段级白名单，属后端规格变更、走 `specs/` 并与 Rust 平台后端工程师会签）——落在同批事件 schema 草案 §3.1、§5.5、§7.3；**补充要求**：读 agent 定义（`agent.get_definition` / `agent.update_definition`）必须进审计，词表新增 `product.resource.read`（安全侧已并入 revision 2），草案只引用。③ **`semantic_parts` 取值现在就改**：`select-list` → **`projection-list`**（基线是新建文件、无兼容负担）；**INV-10 定为大小写不敏感**；门禁失败信息只打 key 与哈希——**这条对基线同样适用**；落到 §1.5、§3.2。④ **`approval_ref` 保留两条硬断言、再加两条**：正则排除 archive（`^openspec/changes/(?!archive$)[a-z0-9-]+$`）+ 存在性之外**加标记文件断言**（引用目录必须存在**且含 `.openspec.yaml`**，只有目录不够）+ `ADR-NNN` 必须解析到 `docs/decisions/NNN-*.md`（现状 001—007）+ 例外到期过期即失败；§3.4 机器断言由五条扩为**七条**，落到 §3.4、§3.8、§8.1 裁决 9、§8.2、§8.3 安全侧第 4 项。**`catalog-metric-view-assets` 目录尚未创建：前置未满足前该引用必须判失败，不为让它通过而放宽存在性断言。** ⑤ **事实更正**：ADR-009 已落地为草案（`docs/decisions/009-conflict-detection-and-version-negotiation.md`，分支 `jimmylu/docs-adr-009-conflict-detection` @ `61f60b6`/`092af98`，未推送），§7 与 §8.3 数据架构师第 3 项的「尚未成文 / 剩余待定：ADR-009 成文」改为已落地为草案。
> 修订记录（第十轮）：2026-12-26 按**项目经理第五轮裁决（新增 D 档，采纳选项 1）**修订——**新增 D 档＝按字段冻结、迁移义务待定**，`joins` 与 `column_values` **默认 D**（不再默认记 B）；**D 档阻断口径与 A + B 完全一致**（新增=失败、修改=失败、删除=失败），**tier 只决定迁移义务与审批路径、不决定是否阻断**，**tier 上调与下调同样需双签并在基线 diff 可见**；**D 档的迁移义务与退役判据由 ADR-009 或迁移计划写明**（与 60 题集解冻顺序同一机制；数据架构师会在 ADR-009 的「冻结例外与解冻顺序」一节补这部分，本草案不代写）；**风险说明按事实写**——`column_values` 现状类型**只接受字面值列表**、表达式形态的过滤口径**实际落在 `synonyms`**，因此「`column_values` 可携带过滤口径」目前是**预防性冻结**而非已发生的风险，按字段冻结仍然值得（**类型一改就会变成真口子**），**不得写成既成风险**；**术语表统一为四档**：A 档＝指标语义、B 档＝示例与评测资产、C 档＝只记录、**D 档＝按字段冻结、迁移义务待定**。落到 §1.1、§1.2（术语段、tier 表 D 行、新增「D 档」段）、§1.5、§3.2、§3.3、§3.5、§4 F4、§5、§8.1 裁决 7、§8.4 术语行、§8.6（裁决 1 与末条改为已裁决）、新增 §8.8。**未改 `docs/PROJECT.md`。**
> 修订记录（第十一轮）：2026-12-26 按**项目经理对 D 档的追加裁决**修订——**D 档迁移义务分两档**（**与第五轮原裁决有一处偏离**）：**`joins` 保留 D 档阻断、迁移义务立即生效（与 A 档同）**；**`column_values` 保持迁移义务待定**。依据：`joins` 是**已发生的口径双写**（`agents/sales/agent.yaml:14-16` 决定来源与连接口径），且它描述的关系**后端执行面做不到**（catalog 恰好一张表 `crates/metric-doris/src/policy.rs:299-312`、消费查询拒 JOIN `crates/metric-compiler/src/query.rs:273-278`），**照现在的上下文模型会稳定生成不可执行的 SQL**；`column_values` 是**预防性冻结**（现状类型只接受字面值列表，表达式形态的过滤口径实际落在 `synonyms`）。**表达方式**：tier 术语表仍是 **A / B / C / D 四档（不新增第五档）**，差异在 D 档内部用「**迁移义务：立即 / 待定**」表达；**阻断口径 D 与 A + B 完全一致**（新增=失败、修改=失败、删除=失败），**tier 只决定迁移义务与审批路径**。**引用 ADR-009 决策 8 时按数据架构师的最终文本写**（已落地于分支 `jimmylu/docs-adr-009-conflict-detection` @ `8138345`，未推送）：D 档默认不要求过渡期内迁入 metric view、条目按内容判携带口径即按 A 档承担迁移义务、`joins` 例外迁移义务立即生效、D 档退役判据＝零条目或全部条目按名称 + 版本引用 metric view 之前不得解冻（解冻需双签、tier 变更记录在基线 diff）。**不改 ADR-009 正文。** 落到 §1.2（tier 表 D 行「迁移义务」列、新增「D 档迁移义务分两档」段）、§8.8 裁决 3 与新增裁决 5。**同轮另一处（事件 schema 草案）**：本文的留存层级**保留 L0 / L1 / L2**（安全侧 12 项裁决已按「L1 原文留存」定稿，改动会波及已交付文本与不变式编号）；ADR-009 的检测分级已改为**不编号的全称「平台侧自检」「跨层检测」**（改名由数据架构师在 ADR-009 的提交里做，**本文不改 ADR-009**），事件 schema 草案 §5.2 加一句「检测分级不使用 L 编号，引用时写全称」，其余引用按全称改写。
> 修订记录（第十二轮）：2026-12-26 按**项目经理第七轮裁决（删除视同修改；产品负责人提出）**修订——**对已冻结字段的删除视同修改，过渡期拒绝并审计，不再「删除允许」**（理由：删除基准题会改动 60 题评测基线，删除可信资产会改变口径表达）；**差异规则改为「新增 / 修改 / 删除 一律失败」**，**前几轮所有「删除允许」的表述已统一改掉**（原写法：新增=失败、修改=失败、删除=允许；逐处清单见报告）；**三条删除动作进写入路径清单**（`agent.remove_example` / `agent.remove_trusted_asset` / `agent.remove_benchmark`，`src/genie/actions/agents.py:163`、`:189`、`:208`），`agent.delete`（`:296`）与 `DELETE /api/v1/agent-definitions/{agent_id}`（`src/genie/api/routers/agents.py:95`）按「删除整个 agent＝删除其全部冻结条目」处理，`agent.discard_draft`（`:315`）删草稿不删除已保存定义里的冻结条目、不构成删除冻结字段但仍走同一检查点；**例外登记同样覆盖删除**（范围与到期要求不变，例外仍不得覆盖「冻结期不得新增含 A 档字段的 agent」）；**阶段差异写清**：**冻结期（P0—P3）删除＝失败**、**退役阶段**判据是「冻结字段必须为空」那时删除才是目标；**冻结拒绝必须进审计**（按安全要求 9：422 / 401 / 403 / 5xx 都要进审计，拒绝可做有界聚合或限流但不得完全不记，建议单列 `guard_pass_backend_rejected_total`）。落到 §0、§1.1、§1.2、§3.3、§3.4 机器断言第 5 条、§3.5、§3.6、§3.8、§4、§5、§6、§8.4 裁决 1、§8.8 裁决 2、新增 §8.9。**同轮另一处（事件 schema 草案）**：审计词表不变式按安全侧 **INV-01—INV-13** 引用（`vocabulary_version` 1、`revision` 4、13 条不变式），**删除本草案自拟的编号**；词表与校验测试**未入库**（安全侧工作区 `sec-authz-audit`、分支 `jimmylu/sec-authz-audit`，尚未提交），写成「安全侧交付物（未入库），路径待入库」；`code-mapping.md` 仍在收尾，按「待安全侧交付」写，不写具体哈希或行数。**第十三轮更正**：本条引用的 `revision` 4 与「13 条不变式」**已按安全侧最新答复更新为 `revision` 7、按 INV 编号引用且不再断言条数**；`code-mapping.md` **入库后须做一次引用核对**（INV 编号与机器形态照抄、不改写），见第十三轮修订记录与 §8.10。

> 修订记录（第十三轮）：2026-12-27 按**项目经理对事件 schema §7.3 六项裁决在本文的落点**与**本轮更正**修订——① **`migration_duty` 改为字段级映射**（**不加 per-entry 字段**）：门禁配置里放一份受控映射 `config/freeze/migration_duty_by_field`（`joins = immediate`、`column_values = pending`；A 档条目按内容升 A 后承担 A 的迁移义务），**条目本身不重复记**；映射变更需双签并进基线 diff；例外仍走 `config/freeze/exceptions.json`；**这是实现说明，不是新判据**（tier 术语表仍是 A / B / C / D 四档、阻断口径不变）。理由：D 档迁移义务分两档是**按字段**的事实、不是按条目的事实；逐条记会让几十条条目重复维护同一事实，制造基线 diff 噪声与漂移。② **会签记录判定收紧**：**只有 `conclusion = approved` 算通过**；`pending`、`rejected`、**缺字段**、**未知取值**、**`signer` 为空**、**两位同一 `signer`**，一律**门禁失败**（此前建议的 `{approved, rejected}` 两值集**作废**）。③ **`openspec/changes/catalog-metric-view-assets` 的前置保留为硬断言**（前置未满足即判失败，**不得为让它通过而放宽存在性断言**），并注明产品负责人的 P0 草案目录在本地分支 `jimmylu/spec-catalog-metric-view`（该分支上 `openspec/changes/catalog-metric-view-assets/` 已存在、含 `.openspec.yaml` 等 8 个文件），**需先合入 main**。④ **`code-mapping.md` 的哈希与最终内容等安全侧入库后做一次引用核对**（INV 编号与机器形态**照抄、不改写**），本文保持「待安全侧交付」；安全侧词表引用从 `revision` 4 更新为 **`revision` 7**、**不再断言不变式条数**。⑤ 事件 schema 草案的 `guard_pass_backend_rejected_total` **已裁决采纳**（§7.3.1 裁决 4），本文相应表述改为已采纳。落到 §0、§1.2、§3.1、§3.4（机器断言扩为八条）、§3.5、§3.8、§8.1 裁决 9、§8.2、新增 §8.10。
> 修订记录（第十四轮）：2026-12-27 按**数据架构师对 §8.3 两项的裁决**修订——① **`sequence_sha256` 的规范化边界**：四条确认（去首尾空白；空行不成条；行内改写判为修改且**禁止相似度阈值**；顺序变化按修改、顺序指纹单独存）＋**五条边界**（**行尾先统一再拆行**，`\r\n` 与孤立 `\r` 一律规范化为 `\n` 再拆行，条目 key 与 `sequence_sha256` 的输入都必须是**规范化后的行**；**不可见字符与 Unicode 不做隐式规范化**——不 strip 零宽字符、不做 NFC/NFKC 折叠，改为**检测即阻断**，含非 ASCII 不可见字符或 Unicode 规范化后与原文不同的行按**修改**处理并要求人工确认；**重复行不去重**、顺序指纹按原顺序包含重复行；**`instructions` 没有注释语法**——任何以 `#`、`//`、`--` 开头的行都是内容、不得当注释丢弃，**原「空行与纯注释行不成条」已改掉，只保留「空行不成条」**；顺序指纹的输入是**按原顺序的规范化行序列（不含空行）**，空行与行尾差异因此不改变指纹，这是有意的）。② **`trusted_assets` 逐条判定与人工拆**：默认 B、命中即候选升 A（确认）；判据写成**两层**——**机器初判**（聚合函数或 `GROUP BY`；`SELECT` 项含派生表达式；时间函数或写死的时间区间字面量；`JOIN`/多源/子查询来源；**字面量谓词**）命中任一即候选升 A；**不算指标语义（保持 B）**＝纯参数占位符过滤（`:param`）、排序、行数限制，判据是**是否写死值**；**混合条目整条记 A + 结构化 `semantic_parts: [{kind, locator}]`**（`kind` 闭集 `measure`/`aggregate`/`derived`/`time`/`source`/`filter`，`locator` 必须能在该 SQL 文本中定位：精确子串或 AST 路径）；**门禁校验三件**（声明存在 / 双签记录存在 / `locator` 可定位），任一不满足即失败（**声明不可核对 ≠ 通过**）；**默认从严**——未声明 `semantic_parts` 的混合条目按 A 处理并报「缺声明」，**不得按 B 放行**；**双签流程**（数据架构师拟声明 → 产品负责人会签 → 写入基线 `semantic_parts` 段 → 基线 diff 可见 → 门禁按三件校验；声明变更与删除视同基线更新需双签；A → B 的 tier 变更同样双签且基线 diff 可见）；**判据唯一性**——本条门禁规则是 **ADR-009 决策 1（按内容判定）与决策 8（B 档判据）** 的机器实现，草案**回引 ADR-009、不在门禁里另写一套判据文字**。落到 §0、§1.5、§3.2、§3.3、§3.6、§8.3 数据架构师第 1 与第 2 项、§8.4 裁决 3、§8.5 裁决 3、新增 §8.11。**核验补正**：§1.5 / §3.4 / §8.4 里旧的「不解析 SQL」统一改为「SQL 解析只用于机器初判与 `locator` 可定位性校验，不改变不做自动拆、不判语义的边界」；tier 无声变更统一为「上调与下调同口径」；§3.2 基线示例的 `lines` key 标明为规范化后的行。**本轮不改 ADR-009 正文**。

> 修订记录（第十五轮）：2026-12-27 按**项目经理对冻结例外登记的裁决**修订（**安全与治理工程师复核中；若它要求更严，按其最终答复改写，本轮不预先放宽**）——① **`expires_when` 只能取封闭谓词集**（`path_exists` / `path_absent` / `gate_mode_equals` / `adr_exists` / `all_of` / `any_of`，**嵌套不超过两层**；禁止需要人工判断的措辞、依赖运行时或外部系统状态的条件、自由文本或正则匹配口径内容、读 workspace 目录或基线条目自身字段的条件、引用其它例外条目的条件），**带 `expires_when` 的条目必须同时写 `expires_at` 最迟到期日、两者取先到者**；**门禁每次检查时求值**，谓词未知 / 字段缺失 / 类型不符 / 求值出错**一律门禁失败（例外视为已到期）**；**到期即门禁失败**；**续期只能新登记一条带新 `approval_ref` 与新双签的例外，不得原地改到期**；**口径门禁切到 `retired` 那一刻该例外即过期**，按「过期即失败」判失败并要求先清理条目，**不得在 `retired` 模式下静默忽略例外**；谓词里的**门禁 key 名以 `config/freeze/gates.json` 的实际字段名为准，本文不自造 key 名、标为待与 `gates.json` 对齐**；② **例外范围白名单两类**——(a) `benchmarks`（现行不变）、(b) **owner 裁决的错误映射纠正**（仅 `knowledge_store.synonyms` 与 `instructions` 的**单条删除**，**不得新增、不得改写**，必须引用 owner 裁决记录 + 双签 + 到期），**其它字段仍不在例外范围**；**(b) 类四条硬条件**（owner 裁决记录进 change 目录 `owner-decision.md`：逐字引用 + Orca item 编号 + 日期，会签记录的 `ref` 指向该文件路径，文字引用按「引用必须可解析」不合格；「仅删除」机器判定四条，任一不满足即失败；到期；范围不变——`instructions:27` 的删除**另立一条例外**，不并进 synonyms 那条）；③ **签署记录格式**（change 的 `approvals/` 下**正好两个文件**；`role` 与 `signer` **两个独立字段**，合并成一个字符串会让「两个不同 signer」误通过；`conclusion` 只有 `approved` 通过；`date` 为 ISO 8601 日期；`ref` 指向 change 目录内的 owner 裁决记录文件；**两个不同 `signer`**，产品负责人与数据架构师各一条；**PR 描述不算记录**；**不得只校验文件存在**——多出 / 缺少 / 未知 `role` / 未知取值 / 缺字段一律失败）；④ **具体条目 `freeze-exception-2026-12-26-sales-synonyms-xiaoshoue` 去掉 `expires_when`、只保留 `expires_at = 2027-01-25`**；⑤ **引用可解析性的语义澄清**（门禁的「引用必须可解析」是对**检查时的仓库状态**求值，承载删除的 PR 自带 change 目录与双签记录时合入后引用即可解析，**synonyms 那条不需要等 `openspec/changes/catalog-metric-view-assets`（PR #24）合入**；**该前置硬断言对其它引用它的情况仍然有效，不删**）；⑥ **基线侧字段 `removed_value` 改为 `removed_value_sha256`**（与基线同一规范化），**运行时写路径若再写 `synonyms.销售额` 必须拒绝并写事件，按 INV-15 记 `rejected` + `state`（`invalid_state`）**；⑦ **措辞纪律**：`gate_mode_equals(<口径门禁>, retired)` 表达的是**退役**，**不是**「A / B 档整体解冻完成」（§1.6「解冻 ≠ 退役」），**两者不得写成同一件事**。落到 §0 第 22 行、§1.4 第 1 条、§3.1 落点表、§3.4 机器断言第 7 与第 8 条、§3.8（到期行、O13 到期行、新增四块）、§8.2、§8.3 安全侧第 1 与第 3 项、§8.10 末段、**新增 §8.12**。

> 修订记录（第十五轮补充）：2026-12-27 按**项目经理对 `approval_ref` 形式的补充裁定**修订——`approval_ref` **可为 change 目录，或该目录内的 owner 裁决记录文件**，**两种形式都必须可解析**：**目录形式**＝目录须存在且含 `.openspec.yaml`；**目录内文件形式**＝**文件须存在、位于该目录内，且该目录本身也必须存在且含 `.openspec.yaml`**；正则相应放宽为两种形式（文件形式**只允许该目录下的单层文件名、不得含 `..`、不得再嵌套子目录**，具体形态以安全侧最终口径为准）；登记方的显式目录字段 **`approval_ref_change_dir` 保留**，**门禁两种都接受**；**两种形式的硬校验都不削弱**。**与 (b) 类硬条件 1 的对应关系**：硬条件 1 要求会签记录的 `ref` 指向 change 目录内的 `owner-decision.md`，本条把「目录内文件形式」纳入 §3.4 的可解析形式，**使该硬条件与 §3.4 的目录断言不再互斥**。同时按登记条目（分支 `jimmylu/remove-sales-synonym-mapping` @ `6f997bc`，未合入 main）的现状更正 §3.8 的事实段：`ref` 已指向 `owner-decision.md`、`removed_value` 已改 `removed_value_sha256`、`instructions:27` 已另立一条 (b) 类例外（只登记未执行）；**到期写法存在两处口径**（本轮裁决原文「去掉 `expires_when`、只保留 `expires_at = 2027-01-25`」 vs 登记条目与产品负责人签署条件的「`expires_when = gate_mode_equals(<口径门禁>, retired)` + `expires_at` 兜底」）——**两种都满足硬要求，待项目经理确认，本草案不代裁**。落到 §3.4 双签条目与机器断言第 1、2、3 条（含显式目录字段子条）、第 8 条、§3.8（(b) 类硬条件 (a)/(b) 行、签署记录格式块、已登记条目块）、§8.2、§8.3 安全侧第 4 项、§8.12 裁决 4、5、8 与剩余待定、§0 第 23 行。

---

## 0. 结论速览

| # | 结论 | 性质 |
|---|---|---|
| 1 | 同一「净销售额 = amount - discount」在 `agents/sales/agent.yaml` 的六类位置重复；`validate_agent` 只对后三类跑 SqlGuard，前三类无任何语义校验 | 事实 |
| 2 | 前三类（`synonyms`/`sql_expressions`/`instructions`）直接进提示词（`src/genie/semantic/context.py:61-67,89-90`），新增一条即改变生成 SQL 的语义 | 事实 |
| 3 | 冻结门禁的机器形态建议为「条目级基线快照 + 差异检查」：**新增 / 修改 / 删除 一律失败（第七轮裁决：删除视同修改）**；基线条目必须带审批引用，否则无法防止无声改基线 | 建议 |
| 4 | 基线与检查器必须落在 CI python 路径过滤内（`src/`、`tests/`、`agents/`、`config/` 四个前缀之一），否则纯文档/纯基线改动不会触发任何门禁 | 事实 + 约束 |
| 5 | 只做 git 侧基线不够：运行时经 Agent 构建器写 `agents/<id>/agent.yaml`（`src/genie/agents/store.py:97-104`）会绕过 git，必须在写路径加同一检查 | 事实 + 建议 |
| 6 | 退役判据必须可机器判定，且与安全侧授权冻结共用一个退役开关，避免出现「口径已解冻、授权仍冻结」的半冻结状态 | 建议 |
| 7 | 明确不做：不解析自然语言口径与 SQL 是否一致（属 ADR-007 决策 5 的冲突检测 ADR，归数据架构师） | 边界 |
| 8 | 已按项目经理 2026-12-26 裁决修订：C 档不阻断、P1 观察期判据、基线更新双签与 `approval_ref` 形式、A 档新增 agent 的阻断与例外、评测与冻结的关系；已裁决项见 §8.1 | 已裁决 |
| 9 | 已吸收安全与治理工程师 2026-12-26 对本文的要求：门禁 mode 改为两条规则、不重复实现 SqlGuard 断言（引用授权门禁**调用点白名单，本轮更正为 16 处**）、基线只存哈希且只读且不从 workspace 加载、失败信息只打 key 与哈希、`approval_ref` 必须可解析、例外登记 `config/freeze/exceptions.json`（带到期，四类不允许例外）、运行时 422 进审计；已定项见 §8.2 | 已定（安全侧） |
| 10 | 已按项目经理第二轮 tier 裁决修订：tier 只决定迁移义务与审批路径、**A + B 全部阻断**；字段级默认（A/B）与 `trusted_assets` 逐条判定（默认 B、含度量/聚合/派生口径/时间口径升 A）；混合条目整条记 A + **结构化 `semantic_parts: [{kind, locator}]` 声明**、**门禁校验三件（声明存在 / 双签记录存在 / `locator` 可定位）**、**默认从严**（未声明按 A 处理并报「缺声明」）、门禁不做自动拆、人工拆由数据架构师负责并双签；**`trusted_assets` 两层判据与机器初判见 §1.5、§8.11**；tier 变更视为基线变更需双签且在基线 diff 可见；已裁决项见 §8.4 | 已裁决 |
| 11 | 已按数据架构师 2026-12-26 的 5 项语义裁决与两条必改修订：冻结按字段、口径归属按内容（ADR-009）；A 档迁移目标 metric view、**B 档同批冻结但不迁 metric view**；`instructions` 拆条目规则（**空行不成条、`instructions` 无注释语法**、行内改写即修改且**禁止相似度阈值**、顺序单独指纹 `sequence_sha256`；**第十四轮补五条规范化边界**）；写入路径补全到全部 `agent.*` 动作、HTTP 路由与**草稿写路径**；与 ADR-009 的边界；`--approve-ref` 示例改为真实存在的引用；两份安全侧草案改为「未入库、路径待入库」。已裁决项见 §8.5 | 已裁决（数据架构师） |
| 12 | 已按项目经理第三轮裁决修订：`joins` 与 `column_values` **纳入按字段整体冻结**（不新增、不修改），从 C 档升入冻结，A + B 同批阻断口径不变；**C 档收窄为只剩 `tables` / `name` / `description`**；tier 判据不变（含来源口径/过滤口径的条目按内容升 A）；写入路径（动作与草稿写路径）同步点名。**与 `platform_context_only` 分类不冲突**：字段冻结按字段、口径归属按内容。已裁决项见 §8.6 | 已裁决 |
| 13 | 已按项目经理第四轮裁决修订：**例外登记替代整体解冻 B 档**（O13 走 `config/freeze/exceptions.json`，范围限 `benchmarks` 且仅限该 change 目录内的题，必带到期）；**解冻顺序四步**（metric_view 进目录 → A 档逐条迁 metric view → 基准题 `expected_sql` 引用 metric view 的 `revision`+`publication` → A/B 整体解冻），任一步未完成不得进入下一步；**附加判据**不得早于「评测集每题口径来源均指向已发布 metric view」；过渡期改造后的基准题标注「期望口径来源：平台侧（过渡期）」；60 题集入库每题必须带口径来源标注。已裁决项见 §8.7 | 已裁决 |
| 14 | **实现状态：草案，尚未实现**（与 ADR-009 统一标注）。冻结门禁本身、基线 `config/freeze/metric-definitions.json`、例外登记 `config/freeze/exceptions.json`、模式开关 `config/freeze/gates.json` **在仓库内都不存在**（`config/` 目前只有 `users.yaml`；`tests/` 下无冻结检查器）。本文所有「失败」「阻断」「422」都是**待实现后的预期行为**，不是当前已生效的行为。`approval_ref` 的可解析性由**正则 + 存在性 + 标记文件三条硬断言**组成（目录或文件不存在即失败、不含 `.openspec.yaml` 即失败，不只过正则） | 事实 + 约束 |
| 15 | **授权调用点基线更正为 16 处**（不是 12 处；12 是入口路径数）；键为「文件 + 所在符号 + 被调用者」、**不含行号**（避免行号漂移导致误失败）；口径用**集合相等**——增减都失败，**减少同样是失败**（减少意味着有路径不再过 guard）。**扫描类门禁（冻结检查、基线比对、调用点集合）遇到无法解析的文件必须判失败，不得静默跳过**；解析器版本必须 ≥ `requires-python`（`>=3.14`），否则会把 PEP 758 语法的合法文件误判为无法解析。见 §3.3、§3.9、§6、§8.2 | 已定（安全侧） |
| 16 | 已按 **owner 定位裁定与安全侧三项裁决**修订：owner 已确认 **metric_view 定位**（定义与裁决唯一在后端；装配与提示词注入在智能体与平台层；平台不得另建口径定义、不得把后端资产复制成权威），只改定性不改判据（§1.3）；`semantic_parts` 取值**现在就改**为 `projection-list`（基线新建、无兼容负担）、**INV-10 大小写不敏感**、失败信息只打 key 与哈希对基线同样适用（§1.5、§3.2）；`approval_ref` **保留两条硬断言再加两条**——正则排除 archive、存在性之外加 **`.openspec.yaml` 标记文件**断言、`ADR-NNN` 必须解析到 `docs/decisions/NNN-*.md`（现状 001—007）、例外到期过期即失败；§3.4 机器断言扩为**七条**（§3.4、§3.8、§8.1、§8.2、§8.3）。ADR-009 已落地为草案（§7、§8.3）。`action` 撞 H6305 采纳 ① 落在同批事件 schema 草案 | 已裁决（owner + 安全侧） |
| 17 | 已按**项目经理第五轮裁决**修订：**新增 D 档＝按字段冻结、迁移义务待定**，`joins` 与 `column_values` **默认 D**（不再默认记 B）；**D 档阻断口径与 A + B 完全一致**（新增=失败、修改=失败、删除=失败），tier 只决定迁移义务与审批路径、不决定是否阻断，**tier 上调与下调同样需双签并在基线 diff 可见**；D 档迁移义务与退役判据由 ADR-009 或迁移计划写明（本草案不代写）；**风险按事实写**——`column_values` 的过滤口径目前是**预防性冻结**（现状类型只接受字面值列表，表达式形态落在 `synonyms`），**不是既成风险**；**术语表统一为四档**（A 指标语义 / B 示例与评测资产 / C 只记录 / **D 按字段冻结、迁移义务待定**）。见 §1.1、§1.2、§1.5、§3.2、§3.3、§3.5、§4 F4、§5、§8.8 | 已裁决 |
| 18 | 已按**项目经理对 D 档的追加裁决**修订：**D 档迁移义务分两档**——**`joins` 迁移义务立即生效（与 A 档同）**、**`column_values` 迁移义务待定**；tier 术语表仍是 **A / B / C / D 四档（不新增第五档）**，差异在 D 档内部用「**迁移义务：立即 / 待定**」表达；**阻断口径 D 与 A + B 完全一致**（新增=失败、修改=失败、删除=失败）。依据：`joins` 是已发生的口径双写且后端执行面做不到（`agents/sales/agent.yaml:14-16`；`crates/metric-doris/src/policy.rs:299-312`；`crates/metric-compiler/src/query.rs:273-278`），`column_values` 是预防性冻结。ADR-009 决策 8 的 D 档迁移义务与退役判据按数据架构师最终文本引用（分支 `jimmylu/docs-adr-009-conflict-detection` @ `8138345`，未推送），**不改 ADR-009 正文**。见 §1.2、§8.8 裁决 5 | 已裁决 |
| 19 | 已按**项目经理第七轮裁决**修订：**对已冻结字段的删除视同修改，过渡期拒绝并审计，不再「删除允许」**；**差异规则改为「新增 / 修改 / 删除 一律失败」**（前几轮所有「删除允许」表述已统一改掉）；**三条删除动作进写入路径清单**（`agent.remove_example` / `agent.remove_trusted_asset` / `agent.remove_benchmark`），`agent.delete` 与 `DELETE /api/v1/agent-definitions/{agent_id}` 按删除全部冻结条目处理，`agent.discard_draft` 删草稿不构成删除冻结字段但仍走同一检查点；**例外登记同样覆盖删除**（范围与到期要求不变，例外仍不得覆盖「冻结期不得新增含 A 档字段的 agent」）；**阶段差异**：冻结期（P0—P3）删除＝失败，退役阶段判据「冻结字段必须为空」那时删除才是目标；**冻结拒绝必须进审计**（安全要求 9）。见 §0、§1.1、§1.2、§3.3、§3.4、§3.5、§3.6、§3.8、§4、§5、§6、§8.9 | 已裁决 |
| 20 | 已按**本轮实现说明裁决与安全侧更正**修订：**`migration_duty` 改为字段级映射** `config/freeze/migration_duty_by_field`（`joins = immediate`、`column_values = pending`），**不加 per-entry 字段**、条目不重复记；映射变更需双签并进基线 diff，例外仍走 `config/freeze/exceptions.json`；**这是实现说明、不是新判据**（四档术语与阻断口径不变）。**会签记录判定收紧**：只有 `conclusion = approved` 算通过，`pending` / `rejected` / 缺字段 / 未知取值 / `signer` 为空 / 两位同一 `signer` 一律门禁失败。**`openspec/changes/catalog-metric-view-assets` 前置保留为硬断言**（前置未满足即判失败），P0 草案目录在本地分支 `jimmylu/spec-catalog-metric-view`、**需先合入 main**。`code-mapping.md` 入库后做一次引用核对（INV 编号与机器形态照抄、不改写）。见 §1.2、§3.1、§3.4、§3.8、§8.1、§8.2、§8.10 | 已裁决 |
| 21 | 已按**数据架构师 2026-12-27 的两项裁决**修订：① **`sequence_sha256` 规范化边界**——行尾先统一再拆行（`\r\n` 与孤立 `\r` → `\n`），条目 key 与指纹输入都必须是规范化后的行；**不可见字符与 Unicode 不做隐式规范化、检测即阻断**（按修改处理并要求人工确认）；**重复行不去重**、顺序指纹按原顺序包含重复行；**`instructions` 没有注释语法**（`#` / `//` / `--` 开头的行都是内容，**原「空行与纯注释行不成条」已改掉**）；顺序指纹输入＝按原顺序的规范化行序列（不含空行），空行与行尾差异不改变指纹是有意的。② **`trusted_assets` 两层判据与结构化 `semantic_parts`**——机器初判命中即候选升 A（聚合 / `GROUP BY`、派生表达式、时间函数或写死时间区间、`JOIN`/多源/子查询、**字面量谓词**），纯参数占位符过滤、排序、行数限制保持 B（判据是**是否写死值**）；混合条目整条记 A + `semantic_parts: [{kind, locator}]`，**门禁校验三件**（声明存在 / 双签记录存在 / `locator` 可定位）任一不满足即失败，**默认从严**（未声明按 A 处理并报「缺声明」，不得按 B 放行）；**判据唯一性**：回引 ADR-009 决策 1 与决策 8，不在门禁里另写判据文字。见 §1.5、§3.2、§3.3、§3.6、§8.3、§8.11 | 已裁决（数据架构师） |

| 22 | 已按**项目经理 2026-12-27 对冻结例外登记的裁决**修订（**安全与治理工程师复核中**）：① **`expires_when` 只能取封闭谓词集**（`path_exists` / `path_absent` / `gate_mode_equals` / `adr_exists` / `all_of` / `any_of`，**嵌套不超过两层**）且**带 `expires_when` 必须同时写 `expires_at` 最迟到期日、两者取先到者**；**门禁每次检查时求值**，谓词未知 / 字段缺失 / 类型不符 / 求值出错**一律门禁失败（例外视为已到期）**；**到期即门禁失败**；**续期只能新登记带新 `approval_ref` 与新双签的例外，不得原地改到期**；**切到 `retired` 那一刻该例外即过期**、按「过期即失败」判失败并要求先清理条目，**不得在 `retired` 模式下静默忽略例外**；谓词里的**门禁 key 名以 `gates.json` 实际字段名为准，本文不自造 key 名、待与 `gates.json` 对齐**。② **例外范围白名单两类**：(a) `benchmarks`（现行不变）；(b) **owner 裁决的错误映射纠正**——仅 `knowledge_store.sonyms` 与 `instructions` 的**单条删除**（**不得新增、不得改写**），必须引用 owner 裁决记录 + 双签 + 到期；**其它字段仍不在例外范围**；**(b) 类四条硬条件**（`owner-decision.md` 逐字引用 + Orca item 编号 + 日期且会签 `ref` 指向该文件路径；「仅删除」机器判定四条任一不满足即失败；到期；范围不变——`instructions:27` 的删除另立一条例外）。③ **签署记录格式**：`approvals/` 下**正好两个文件**、`role` 与 `signer` **两个独立字段**、`conclusion` 只有 `approved` 通过、`date` 为 ISO 8601 日期、`ref` 指向 change 目录内的 owner 裁决记录文件、**两个不同 `signer`**、**PR 描述不算记录**、**不得只校验文件存在**。④ **具体条目 `freeze-exception-2026-12-26-sales-synonyms-xiaoshoue` 只保留 `expires_at = 2027-01-25`、不写 `expires_when`**。⑤ **引用可解析性语义澄清**：对**检查时的仓库状态**求值，承载删除的 PR 自带 change 目录与双签记录时合入后引用即可解析，**synonyms 那条不需要等 `catalog-metric-view-assets`（PR #24）合入**；**该前置硬断言对其它引用它的情况仍然有效，不删**。⑥ **基线侧字段改为 `removed_value_sha256`**（与基线同一规范化），运行时写路径再写 `synonyms.销售额` 必须拒绝并写事件，**按 INV-15 记 `rejected` + `state`（`invalid_state`）**。⑦ **措辞纪律**：`gate_mode_equals(<口径门禁>, retired)` 表达的是**退役**、**不是**「A / B 档整体解冻完成」（§1.6「解冻 ≠ 退役」）。见 §1.4、§3.1、§3.4 第 7 与第 8 条、§3.8、§8.2、§8.3、§8.12 | 已裁决（项目经理；安全侧复核中） |

| 23 | **第十五轮补充（项目经理裁定）：`approval_ref` 两种形式都必须可解析**——`approval_ref` 可为 **change 目录**，或**该目录内的 owner 裁决记录文件**；**目录形式**：目录须存在且含 `.openspec.yaml`；**目录内文件形式**：**文件须存在、位于该目录内，且该目录本身也必须存在且含 `.openspec.yaml`**；正则放宽为两种形式（文件形式**只允许该目录下的单层文件名、不得含 `..`、不得再嵌套子目录**；具体形态以安全侧最终口径为准）；显式目录字段 **`approval_ref_change_dir` 保留**，**门禁两种都接受**；**两种形式的硬校验都不削弱**。**与 (b) 类硬条件 1 的对应关系**：硬条件 1 要求会签记录的 `ref` 指向 change 目录内的 `owner-decision.md`，本条使它与 §3.4 的目录断言**不再互斥**。同时按登记条目现状（分支 `jimmylu/remove-sales-synonym-mapping` @ `6f997bc`，未合入 main）更正事实：`ref` 已指向 `owner-decision.md`、`removed_value` 已改 `removed_value_sha256`、`instructions:27` 已另立一条 (b) 类例外（只登记未执行）；**到期写法两处口径待项目经理确认**（本轮裁决原文「去掉 `expires_when`、只保留 `expires_at = 2027-01-25`」 vs 登记条目与产品负责人签署条件的「`expires_when = gate_mode_equals(<口径门禁>, retired)` + `expires_at` 兜底」），**两种都满足硬要求，本草案不代裁**。见 §3.4 第 1、2、3、8 条、§3.8、§8.2、§8.3、§8.12 裁决 8 | 已裁决（项目经理；安全侧复核中） |

**实现状态（ADR-009 统一标注：草案，尚未实现）**

| 组件 | 仓库内状态 | 定性 |
|---|---|---|
| 冻结门禁（检查器 `tests/test_metric_definition_freeze.py`） | **不存在** | **草案，尚未实现** |
| 基线 `config/freeze/metric-definitions.json` | **不存在**（`config/` 目前只有 `users.yaml`） | **待实现** |
| 例外登记 `config/freeze/exceptions.json` | **本分支不存在**（已在分支 `jimmylu/remove-sales-synonym-mapping` 登记一条 `freeze-exception-2026-12-26-sales-synonyms-xiaoshoue`，**未合入 main**） | **待实现**（门禁未实现，无检查器读该文件） |
| 模式开关 `config/freeze/gates.json` | **不存在** | **待实现** |
| `openspec/changes/catalog-metric-view-assets`（O13 例外的 `approval_ref` 目标） | **本分支尚未创建**（`openspec/changes/` 目前只有 `archive`；产品负责人的 P0 草案目录在本地分支 `jimmylu/spec-catalog-metric-view`，**需先合入 main**） | **前置未满足**（**保留为硬断言**：前置未满足即判失败） |
| 安全侧 `config/freeze/authz-surface.json`、`config/audit/event-vocabulary.json` | **未入库** | **安全侧交付物，路径待入库** |
| 迁移义务字段级映射 `config/freeze/migration_duty_by_field` | **不存在**（本轮裁决的落点，尚未实现） | **待实现** |

**因此**：本文里所有「失败」「阻断」「422 `METRIC_DEFINITION_FROZEN`」「门禁红」都是**待实现后的预期行为**，**不是当前已生效的行为**；任何地方都不得把它们读成既有事实。

---

## 1. 冻结目标与边界

### 1.1 目标

过渡期内（ADR-007 决策 4 过渡期条款 (a)「冻结现状路径：不新增指标语义、不作为口径权威、仅服务本地演示」），平台侧：

1. **不得新增口径定义**：`knowledge_store.sql_expressions`、`knowledge_store.synonyms`、`instructions` 中的口径规则一律不得新增。
2. **只修 bug、不新增语义**：允许修复明显缺陷（错别字、失效引用、YAML 格式），不允许借修复之名新增或改写口径。
3. **不得放宽现有限制**：不放宽 `validate_agent` 的 SqlGuard 覆盖、不放宽只读校验、不放大 `max_rows`、不放宽策略与序列化约束。

**已裁决（项目经理，2026-12-26，第三轮）**：`knowledge_store.joins` 与 `knowledge_store.column_values` **纳入按字段整体冻结**（不新增、不修改），从 C 档升入冻结；A + B 同批阻断的口径不变（§1.2）。

**已裁决（项目经理，2026-12-26，第二轮 tier 裁决）**：**A + B 全部阻断**（新增=失败、修改=失败、删除=失败；**第五轮新增 D 档后为 A + B + D，阻断口径完全一致**）；**tier 只决定迁移义务与审批路径，不决定门禁是否阻断**，冻结范围不因 tier 变化而放宽（tier 定义见 §1.2、§1.5）。

**已裁决（项目经理，2026-12-26，第五轮：新增 D 档）**：**D 档＝按字段冻结、迁移义务待定**；`joins` 与 `column_values` **默认 D**。**D 档的阻断口径与 A + B 完全一致**（新增=失败、修改=失败、删除=失败）；tier 只决定迁移义务与审批路径，**不决定是否阻断**。**tier 上调与下调同样需双签并在基线 diff 可见**（§8.8）。

### 1.2 冻结范围与 tier（判据：是否决定数字怎么算）

**已裁决（项目经理，2026-12-26，第二轮 tier 裁决 + 第五轮新增 D 档）**：tier 术语**以本草案为准**，**共四档**——**A 档＝指标语义**、**B 档＝示例与评测资产**、**C 档＝只记录**、**D 档＝按字段冻结、迁移义务待定**；A / B / C 三档的判据是「**是否决定数字怎么算**」，D 档按**字段**整体冻结、迁移义务另定。

**tier 只决定迁移义务与审批路径，不决定门禁是否阻断**：**A + B + D 全部阻断**（新增=失败、修改=失败、删除=失败），**冻结范围不因 tier 变化而放宽**；C 档只记录。

| tier | 判据 | 字段级默认 | 阻断 | 迁移义务（**数据架构师裁决 4**） |
|---|---|---|---|---|
| A（指标语义） | 条目**决定数字怎么算**：度量、聚合、派生口径、时间口径 | `knowledge_store.sql_expressions`、`knowledge_store.synonyms`、`instructions` **默认 A** | 阻断 | **迁移目标是 metric view**（后端 YAML 为口径唯一权威，ADR-007 决策 5）；**是否构成指标语义按内容判定**（口径冲突检测 ADR-009），**冻结按字段执行** |
| B（示例与评测资产） | 条目是示例或评测资产，本身不定义口径，但仍是口径表达 | `example_sql`、`benchmarks` **默认 B**；`trusted_assets` **逐条判定、默认 B**，**含度量/聚合/派生口径/时间口径的条目升 A** | 阻断 | **与 A 档同批冻结、判据分开**：同批冻结但**不迁 metric view**；`trusted_assets` 中含度量/聚合/派生口径/时间口径的部分**按 A 档**（逐条判定，§1.5） |
| **D（按字段冻结、迁移义务待定）**（**项目经理第五轮裁决**，`joins` / `column_values`） | 字段整体不新增、不修改；条目是否构成口径**按内容判** | `knowledge_store.joins`、`knowledge_store.column_values` **整字段冻结**；**默认 tier 记 D**，**含度量/聚合/派生口径/时间口径/来源口径/过滤口径的条目按内容升 A** | **阻断**（**与 A + B 完全一致**：新增=失败、修改=失败、删除=失败） | **D 档内部按字段分两档迁移义务**（**第六轮裁决，与原裁决有一处偏离**）：**`joins`＝迁移义务：立即（与 A 档同）**；**`column_values`＝迁移义务：待定**。**tier 术语表仍是四档，不新增第五档**；差异用「迁移义务：立即 / 待定」表达。**按内容升 A 的条目按 A 档迁移义务（迁 metric view）**。**迁移义务落点为字段级映射 `config/freeze/migration_duty_by_field`（本轮裁决：不加 per-entry 字段，条目不重复记）**；详见本节「D 档」段与 §8.8 裁决 5、§8.10 |
| C（只记录） | 说明性上下文与范围声明，不决定数字怎么算 | **`tables`、`name`、`description`**（**只剩这三类**） | 不阻断、只记录（裁决 7） | 不迁移 |

**A 档理由（数据架构师裁决 1，改写）**：这些字段当前**无任何语义校验**且**直接进提示词**，新增或修改会改变生成 SQL 的语义；**其中是否构成指标语义按内容判定**（口径冲突检测 **ADR-009**），**冻结按字段执行**。

【事实】依据：A 档三类字段当前**无任何语义校验**（`KnowledgeStore` 只是 `dict[str, str]` / `str`，`src/genie/agents/definition.py:23-28,57-66`），且直接进提示词（`src/genie/semantic/context.py:61-67,89-90`）；B 档三类已有 SqlGuard，但 SqlGuard 只管「只读 + 表范围」，不管口径，`trusted_assets` 更是可执行路径（`run_trusted_asset`）。

**冻结按字段、口径归属按内容（裁决 1）**：两条判据**不互相矛盾**——门禁按**字段**冻结（可机器判定），「谁才是口径」按**内容**由 ADR-009 判（不在本门禁范围）。反例：`synonyms.销售额` 与 `sql_expressions.净销售额` **重复定义同一指标**——按字段冻结两者都在 A 档，但归属由 ADR-009 裁决。

**`joins` 与 `column_values` 升入按字段冻结（项目经理，2026-12-26，第三轮裁决）**

- **原则是「按内容判定、不按字段名」**：`synonyms` 可以携带口径表达式，`joins` 决定来源口径，`column_values` 可以携带过滤口径；**漏掉 `joins` 与 `column_values` 等于同样的内容可以换个字段写进去**。
- **【事实】三个字段都能承载口径**（本基线复核）：
  - `synonyms` 的值就是表达式：`华东: "sales.customers.region = 'east'"`、`销售额: 净销售额，即 sales.orders.amount - sales.orders.discount`（`agents/sales/agent.yaml:12-15`）。
  - `joins` 是 `list[Join]`（`left`/`right`，`src/genie/agents/definition.py:18-20`），**决定来源口径**（走哪条关联路径）；进提示词「表间关系」段（`src/genie/semantic/context.py:58-60`）。
  - `column_values` 是 `dict[str, list[str]]`（列 → 字面值列表，`src/genie/agents/definition.py:22-28`），进提示词「取值字典」段（`src/genie/semantic/context.py:73-77`）；`instructions` 第 3 条明确要求「地区、等级、品类按取值字典里的字面值过滤」（`agents/sales/agent.yaml:29`），因此它**决定生成 SQL 的过滤取值范围**＝过滤口径。**注**：现状类型只接受字面值列表，不接受 `status in (1,2)` 这类表达式；表达式形态的过滤口径实际落在 `synonyms`（如上 `华东`）。**冻结按字段整体执行，不依赖该类型细节**。
- **tier 判据不变**（本轮裁决 2）：tier **只决定迁移义务与审批路径，不决定是否阻断**；含**度量 / 聚合 / 派生口径 / 时间口径 / 来源口径 / 过滤口径**的条目**按内容升 A**。
- **C 档收窄为只剩 `tables`、`name`、`description`**（本轮裁决 1）；`joins` 与 `column_values` **不再属于 C 档**。
- **与数据架构师裁决 1 的 `platform_context_only` 分类不冲突**：**字段冻结按字段**（`joins`/`column_values` 整字段不新增、不修改），**口径归属按内容**（事件层 `metric_source` 仍按内容判：纯术语 / 纯关联 / 纯取值字典 → `platform_context_only`；含来源口径或过滤口径 → `platform_metric_expression`）。门禁**不问内容**，事件层**不问字段**；`platform_context_only` 的枚举与定义**不因本轮门禁变化而改动**（见事件 schema 草案 §3.6）。

**D 档（按字段冻结、迁移义务待定）——已裁决（项目经理，2026-12-26，第五轮，采纳选项 1）**

- **为什么不是 B 档**：B 档的退役判据是「**不再作为评测口径依据**」，这条对 `joins` 与 `column_values` **不成立**；把这两个字段塞进 B 档会把 B 的退役判据改模糊。
- **为什么不是 A 档**：A 档需**按内容判定**——只有含**度量 / 聚合 / 派生口径 / 时间口径 / 来源口径 / 过滤口径**的条目才升 A；字段级默认不能直接记 A。
- **多一个档位的代价小于把 B 的退役判据改模糊**（裁决理由）。
- **阻断口径与 A + B 完全一致**（新增=失败、修改=失败、删除=失败）；**tier 只决定迁移义务与审批路径，不决定是否阻断**。
- **tier 上调与下调同样需双签并在基线 diff 可见**（与第二轮 tier 裁决同口径，§3.4 机器断言第 6 条）。
- **D 档的迁移义务与退役判据由 ADR-009 或迁移计划写明**（与 60 题集解冻顺序同一机制）。**本草案不代写。**
- **引用 ADR-009 决策 8（已落地于分支 `jimmylu/docs-adr-009-conflict-detection` @ `8138345`，未推送；本分支 `docs/decisions/` 仍只有 001—007）**：D 档默认**不要求在过渡期内迁入 metric view**；任一条目一旦按内容判据被判定为携带口径（来源与连接口径、取值与过滤口径），即**按 A 档承担迁移义务**；**`joins` 例外：迁移义务立即生效（与 A 档同）**；**D 档退役判据**＝D 档字段在仓库内**零条目**、或其全部条目已**按名称 + 版本引用 metric view** 之前**不得解冻**，解冻需双签、tier 变更记录在基线 diff 中。**本草案按数据架构师的最终文本引用，不改 ADR-009 正文。**
- **风险说明按事实写**：`column_values` 现状类型**只接受字面值列表**（`dict[str, list[str]]`，`src/genie/agents/definition.py:22-28`），**表达式形态的过滤口径实际落在 `synonyms`**（如 `华东: "sales.customers.region = 'east'"`）。因此「`column_values` 可携带过滤口径」目前是**预防性冻结**，**不是已发生的风险**；**按字段冻结仍然值得**——**类型一改就会变成真口子**。**不得把它写成既成风险。**

**D 档迁移义务分两档（项目经理裁决，2026-12-26，第六轮；与第五轮原裁决有一处偏离）**

- **`joins`：保留 D 档阻断，迁移义务立即生效（与 A 档同）。**
- **`column_values`：保持迁移义务待定。**
- **依据（事实）**：`joins` 是**已发生的口径双写**——`agents/sales/agent.yaml:14-16` 决定来源与连接口径；且它描述的关系**后端执行面做不到**：catalog 恰好一张表（`crates/metric-doris/src/policy.rs:299-312`，本基线复核到 `let [table] = request.catalog.tables.as_slice() else { return Err(DENIED); }` 在 `:304`）、消费查询拒 JOIN（`crates/metric-compiler/src/query.rs:273-278`，本基线复核到 `if !from.joins.is_empty() { return Err(unsupported("JOIN")); }` 在 `:276`）；**照现在的上下文模型会稳定生成不可执行的 SQL**。`column_values` 是**预防性冻结**（现状类型只接受字面值列表，表达式形态的过滤口径实际落在 `synonyms`）。
- **表达方式**：**tier 术语表仍是 A / B / C / D 四档（不新增第五档）**；迁移义务差异在 **D 档内部**用「**迁移义务：立即 / 待定**」表达。**阻断口径 D 与 A + B 完全一致**（新增=失败、修改=失败、删除=失败）；**tier 只决定迁移义务与审批路径**。
- **机器可见性（本轮裁决，2026-12-27）**：迁移义务按**字段**声明（`joins` = 立即；`column_values` = 待定），**不加 per-entry `migration_duty` 字段**——落点是门禁配置里的一份受控映射 **`config/freeze/migration_duty_by_field`**（`joins = immediate`、`column_values = pending`；**A 档条目按内容升 A 后承担 A 的迁移义务**），**条目本身不重复记**。理由：D 档迁移义务分两档是**按字段**的事实、不是按条目的事实；逐条记会让几十条条目重复维护同一事实，制造**基线 diff 噪声与漂移**。**映射变更需双签并进基线 diff**（§3.4）；**例外仍走 `config/freeze/exceptions.json`**（§3.8）。**这是实现说明、不是新判据**：tier 术语表仍是 **A / B / C / D 四档**，**阻断口径不变**（新增=失败、修改=失败、删除=失败）。该映射文件**尚未实现**（§0），不得写成既有事实。

### 1.3 与 ADR-007 的关系

- 决策 4 过渡期条款 (a) 已经写了「冻结期内不得在平台侧新增指标定义、聚合口径或语义实现」——本门禁是该条款的**机器化**，不新增任何政策。
- 决策 5 写了「后端 metric view YAML 是口径的唯一权威；平台 knowledge store 只能补充说明性上下文」，并把冲突检测「另立 ADR」。本门禁**不触碰**冲突检测，只保证平台侧条目集合不再增长。

**owner 已确认 metric_view 定位（owner 裁定，2026-12-26）**

- **定义与裁决唯一在后端 metric_view**；
- **装配与提示词注入在智能体与平台层**；
- **平台不得另建口径定义、不得把后端资产复制成权威**。

**本条只改定性、不改判据**：§1.2 的 tier 判据、§1.6 的解冻顺序、§3.3 的差异规则与 §5 的退役判据全部不变；A 档迁移目标仍是 metric view，与该定位一致。原文里把该定位写成「待确认 / 待评估 / 待 owner 确认」的表述**在本草案中未发现**（全文检索无命中），本轮只补上 owner 确认的显式定性。

### 1.4 评测与冻结的关系

**已裁决（项目经理，2026-12-26，两条补充）**：

1. **冻结期内评测不得以平台侧 `sql_expressions` 作为口径依据。** 平台 knowledge store 在冻结期只是说明性上下文（ADR-007 决策 5）；评测题目、期望结果与准确率口径都不得引用或依赖 `knowledge_store.sql_expressions`。评测记录若涉及平台口径，必须标注「过渡期演示、非口径依据」。
2. **试点评测在 `metric-duckdb` 与身份透传落地后开始**（对应 §4 的 F1、F2）；在此之前不启动试点评测。
3. **冻结门禁不能替代试点验收**：门禁只保证平台侧口径条目集合不增长，不判定口径正确性、不判定结果语义；试点验收仍按既有评测与验收流程独立进行。

**已裁决（项目经理，2026-12-26，第四轮；本段是机制与判据，取代第三轮「只做记录」的写法）**

1. **例外登记替代整体解冻 B 档**：冻结期冻结 `example_sql` 与 `benchmarks` 会挡住 P0 草案 **O13** 的基准题改造；该改造**不通过整体解冻 B 档**解决，而是走 `config/freeze/exceptions.json`（§3.8）——`approval_ref = openspec/changes/catalog-metric-view-assets`，**范围限定为 `benchmarks` 字段且仅限该 change 目录内的题**，**必须带到期**（**`expires_at` 必填**；`expires_when` 若用**只能取封闭谓词集且必须同时带 `expires_at` 最迟到期日、两者取先到者**；**到期即门禁失败**，口径见 §3.8）。**例外不得覆盖「冻结期不得新增含 A 档字段的 agent」**。**第十五轮补充（2026-12-27）**：例外**范围白名单只有两类**——(a) `benchmarks`（本条，现行不变）与 (b) **owner 裁决的错误映射纠正**（仅 `knowledge_store.synonyms` 与 `instructions` 的**单条删除**，**不得新增、不得改写**），**其它字段仍不在例外范围**（§3.8）。
2. **解冻顺序与判据**见 §1.6（任一步未完成不得进入下一步）。
3. **过渡期改造后的基准题必须标注「期望口径来源：平台侧（过渡期）」**；**评测不得以平台侧 `sql_expressions` 作为口径依据**（与本节第 1 条一致）。
4. **60 题评测集入库要求**：60 题集目前不在仓库内，**既不受门禁约束也不受基线保护**；入库时**每题必须带口径来源标注**（**metric view 名 + `revision`**，或「**过渡期平台侧口径**」），**否则入库即成为第二份无版本口径权威**。

**标注形态【待定，需平台切片】**：现状 `Benchmark` 只有 `question` 与 `expected_sql`（`src/genie/agents/definition.py:48-50`），**没有口径来源字段**；`agents/sales/agent.yaml:69-123` 的基准题也没有任何来源标注。过渡期标注需要平台切片支持（例如新增 `expected_source` 字段，或 `expected_sql` 内的受控注释前缀）。**本轮不改代码**；在标注字段落地前，门禁**无法机器校验**该标注，属**人工核对项**——这一点必须写进验收清单，不得当作已具备的机器判据。

### 1.5 tier 声明、`semantic_parts` 与审批路径

**tier 声明（基线条目必填）**：

| 字段 | 要求 |
|---|---|
| `tier` | 必填，取值 `A`、`B` 或 **`D`**（C 档字段不进基线条目，只记录）。**`joins` 与 `column_values` 默认 `D`**（第五轮裁决） |
| `tier_source` | 必填：`field-default`（字段级默认）、`per-entry`（`trusted_assets` 逐条判定）、`manual-split`（数据架构师人工拆）、`approved-change`（评审后变更） |
| `semantic_parts` | 混合条目必填；**结构化声明 `[{kind, locator}]`**（`kind` 闭集 `measure` / `aggregate` / `derived` / `time` / `source` / `filter`；`locator` **必须能在该 SQL 文本中定位**：精确子串或 AST 路径），见下 |

**机器校验边界（第十四轮更新）**：门禁校验——① **tier 声明存在且未被无声变更**（**上调与下调同口径**，必须带可解析 `approval_ref` 并双签）；② **混合条目的三件**（`semantic_parts` **声明存在** / **双签记录存在** / **`locator` 可在该 SQL 中定位**），**任一不满足即失败**（**声明不可核对 ≠ 通过**）；③ `trusted_assets` 的**机器初判**命中即**候选升 A**（见下「两层判据」）。门禁**仍不校验语义正确性**——不判断条目是否真的决定数字怎么算、**不做自动拆**、不判断两条 SQL 是否等价；**本轮新增的 SQL 解析只用于「候选升 A 的机器初判」与「`locator` 可定位性校验」，不改变「不做自动拆、不判语义」的边界**。

**`trusted_assets` 逐条判定的两层判据（已裁决，数据架构师，2026-12-27）**

- **默认 B、命中即候选升 A**（确认）。
- **机器初判（门禁可做）**：对 `trusted_assets[].sql` 解析后命中任一即**候选升 A**：
  1. 聚合函数或 `GROUP BY`；
  2. `SELECT` 项含派生表达式（非常量、非纯列引用）；
  3. 时间函数或写死的时间区间字面量；
  4. `JOIN` / 多源 / 子查询来源；
  5. **字面量谓词**（写死的值，如 `status = 'paid'`）。
- **不算指标语义（保持 B）**：纯参数占位符过滤（`:param`）、排序、行数限制。**判据是是否写死值**：写死值参与「哪些行算进来」→ 过滤口径；占位符由调用方给 → 不是口径。
- **判据唯一性**：本条门禁规则是 **ADR-009 决策 1（按内容判定）与决策 8（B 档判据）的机器实现**；本草案**回引 ADR-009、不在门禁里另写一套判据文字**（ADR-009 正文由数据架构师主笔，**本轮不改**）。

**tier 变更视为基线变更**：需**产品负责人与数据架构师双签**，且**在基线 diff 中可见**（`tier` 与 `tier_source` 都是基线字段，改动即出现在 diff 里）。**上调与下调同口径**（第五轮裁决：tier 上调/下调都需双签并在基线 diff 可见）。**`semantic_parts` 声明的变更与删除同样视同基线更新（双签）**；**A → B 的 tier 变更同样双签且在基线 diff 可见**（第十四轮）。

**混合条目（一条里既有指标语义又有过滤/排序）**：

- **整条记 A 档**，`semantic_parts` **声明为主**，结构为 **`semantic_parts: [{kind, locator}]`**：`kind` 取值闭集 `measure` / `aggregate` / `derived` / `time` / `source` / `filter`；`locator` **必须能在该 SQL 文本中定位**（精确子串或 AST 路径）。
- **门禁校验三件**：**声明存在**、**双签记录存在**（`approval_ref` 指向 ADR 编号或 openspec change 目录）、**`locator` 可在该 SQL 中定位**；**任一不满足即失败**（**声明不可核对 ≠ 通过**）。
- **默认从严**：未声明 `semantic_parts` 的混合条目**按 A 处理并报「缺声明」**，**不得按 B 放行**。
- **门禁不自动拆**；允许**数据架构师在 SQL 可静态分离时人工拆**并**双签**（拆法：SELECT 列表/聚合 vs WHERE/ORDER BY/LIMIT）；**拆法由数据架构师负责**，本草案不定义拆分算法；人工拆后 `tier_source: manual-split` + 可解析 `approval_ref`。
- **双签流程**：数据架构师拟声明 → 产品负责人会签 → **写入基线的 `semantic_parts` 段** → **基线 diff 可见** → 门禁按三件校验；**声明变更与删除视同基线更新（双签）**。
- **取值与 H6305 边界**：既有扁平写法（`["projection-list", "aggregate"]` 与 `["where", "order-by", "limit"]`）**已被本轮结构化声明取代**；`select-list` → `projection-list` 的改名背景（黑名单子串 `select`）仍然成立，**新的 `kind` 闭集同样不含 H6305 黑名单子串**（**INV-10 大小写不敏感**仍适用）；`where` / `order-by` / `limit` 这类**不算指标语义**的部分不再需要声明（判据是**是否写死值**）。取值**只存在于 `config/freeze/` 基线**，不进事件层（§3.2）。

### 1.6 解冻顺序与判据（任一步未完成不得进入下一步）

**已裁决（项目经理，2026-12-26，第四轮）**：A / B 档整体解冻按下列四步顺序推进，**任一步未完成不得进入下一步**：

| 步 | 内容 | 判据 |
|---|---|---|
| (1) | **metric_view 作为一类资产进目录**（P0） | 目录可解析出 metric_view 资产；与事件 schema 草案 §3.6「唯一权威 = `backend_published_model` + `asset.version` 齐备」的前置一致 |
| (2) | **A 档口径条目逐条迁为 metric view** | 冻结字段中 A 档条目逐条清空或标记为已迁移，基线 diff 可见 |
| (3) | **基准题 `expected_sql` 改为引用 metric view（`revision` + `publication`）** | `benchmarks` 每题的期望口径来源指向已发布 metric view 的 `revision` + `publication` |
| (4) | **A / B 档整体解冻** | 前三步全部完成 **且** 下方附加判据满足 |

**附加解冻判据（不得早于）**：**不得早于「评测集每题口径来源均指向已发布 metric view」**。该判据依赖口径来源标注字段；标注形态落地前（§1.4「标注形态【待定，需平台切片】」）属**人工核对项**，不得当作已具备的机器判据。

**解冻 ≠ 退役**：A / B 档整体解冻是「不再阻断新增/修改」，**不等于**退役；退役仍按 §4 的 F1—F6 **全部满足**才执行（`mode: retired`，冻结字段必须为空）。

**与例外登记的关系**：解冻前需要动的改造（如 P0 草案 O13 的基准题改造）走 `config/freeze/exceptions.json`（§1.4 第 1 条、§3.8），**不通过提前解冻 B 档**绕过。

---

## 2. 现状事实（复核）

| 事实 | 依据 |
|---|---|
| 同一口径在六类位置重复：`synonyms`（`销售额: 净销售额，即 sales.orders.amount - sales.orders.discount`）、`sql_expressions`（`净销售额: SUM(sales.orders.amount - sales.orders.discount)`）、`instructions`（`金额一律指净销售额（amount - discount）`）、`example_sql`、`trusted_assets`、`benchmarks` | `agents/sales/agent.yaml:13,18,27`（前三类）；`:32-55`（`example_sql`）、`:56-68`（`trusted_assets`）、`:69-123`（`benchmarks`） |
| `validate_agent` 只对 `example_sql`、`benchmarks`、`trusted_assets` 跑 SqlGuard；`synonyms`/`sql_expressions`/`instructions` 不解析、不校验 | `src/genie/agents/definition.py:73-134`（`check()` 的三个循环） |
| 前三类直接进提示词：「业务词」「指标定义」「业务规则」三段 | `src/genie/semantic/context.py:61-67,89-90` |
| 定义可被运行时覆写：`AgentStore.create/update/_write` 写 `agents/<id>/agent.yaml`（原地覆写、原子替换），`AgentFiles.put` 用于撤销/恢复 | `src/genie/agents/store.py:66-104,118-127` |
| 构建器动作可改这些字段：`agent.update_definition`（`FIELDS` 含 `instructions` 与 `knowledge_store`）、`agent.set_knowledge`（`KNOWLEDGE` 含 `synonyms`/`sql_expressions`），先落草稿再 `agent.save` | `src/genie/actions/agents.py:30-35,87-90,217-224`；草稿在 `src/genie/agents/draft.py` |
| 默认 agents 目录就是仓库内 `agents/` | `src/genie/config/settings.py:54` |
| 平台侧唯一 Python 门禁是 `uv run ruff check .` + `uv run pytest`；CI 的 python 路径过滤只覆盖 `src/`、`tests/`、`agents/`、`config/`、`pyproject.toml`、`uv.lock`，`docs/` 与 `openspec/` 不在任何门禁内 | `.github/workflows/ci.yml:57-59`（见报告第 1.2 节） |
| 平台资产无版本：`AgentDefinition` 无 version，`AgentRegistry.put` 原地替换 | `src/genie/agents/definition.py:57-66`；`src/genie/agents/registry.py:28-31` |

---

## 3. 机器可判定的实现形态

### 3.1 落点（必须落在 python 路径过滤内）

| 组件 | 建议路径 | 仓库内状态 | 理由 |
|---|---|---|---|
| 基线快照 | `config/freeze/metric-definitions.json` | **待实现**（不存在） | `config/` 在 python 路径过滤内；`docs/`、`openspec/` 不在任何门禁内，放那里等于没有门禁。**安全侧要求**：基线**只存哈希**（key + `value_sha256`），不存口径明文 |
| 冻结例外登记 | `config/freeze/exceptions.json` | **待实现**（本分支不存在；已在分支 `jimmylu/remove-sales-synonym-mapping` 登记一条，未合入 main） | **安全侧要求**：例外带 `approval_ref` 与到期，过期即门禁失败，治理页可展示。**第十五轮收紧到期口径**：`expires_at` 必填；`expires_when` **只能取封闭谓词集**且**必须同时带 `expires_at` 最迟到期日、两者取先到者**；**每次检查时求值**，未知 / 缺失 / 类型不符 / 求值出错一律门禁失败（§3.8） |
| 检查器 | `tests/test_metric_definition_freeze.py` | **待实现**（`tests/` 下无此文件） | 随 `uv run pytest` 运行，无需改 workflow |
| 运行时写路径检查 | `src/genie/agents/`（`validate_agent` 或 `AgentStore` 写前） | **待实现** | 覆盖构建器与撤销/恢复路径（§3.5） |
| 门禁模式开关 | `config/freeze/gates.json` | **待实现**（不存在） | 与安全侧授权冻结共用（§6） |
| 迁移义务字段级映射 | `config/freeze/migration_duty_by_field` | **待实现**（不存在） | **本轮裁决**：D 档迁移义务按**字段**声明（`joins = immediate`、`column_values = pending`），**不加 per-entry 字段、条目不重复记**；映射变更需双签并进基线 diff（§1.2、§8.10） |

### 3.2 基线内容与规范化

基线按 **agent → 冻结字段 → 条目** 组织，条目是「可比较的最小单位」：

```json
{
  "schema": 1,
  "generated_from": "<git sha>",
  "agents": {
    "sales": {
      "knowledge_store.sql_expressions": {
        "净销售额": {
          "value_sha256": "<规范化后的 sha256>",
          "tier": "A",
          "tier_source": "field-default",
          "semantic_parts": null,
          "origin": "baseline-initial",
          "approval_ref": null
        }
      },
      "knowledge_store.synonyms": { "...": "同上（tier 默认 A）" },
      "knowledge_store.joins": { "<left|right 规范化后的 sha256>": { "value_sha256": "<sha256>", "tier": "B", "tier_source": "field-default", "origin": "baseline-initial", "approval_ref": null } },
      "knowledge_store.column_values": { "<列名>": { "value_sha256": "<字面值列表 sha256>", "tier": "B", "tier_source": "field-default", "origin": "baseline-initial", "approval_ref": null } },
      "instructions": {
        "lines": { "<规范化后的行内容 sha256（行号无关）>": { "tier": "A", "tier_source": "field-default", "origin": "baseline-initial", "approval_ref": null } },
        "sequence_sha256": "<按原顺序的规范化行序列（不含空行）拼接后的 sha256；拼接分隔符待定>"
      },
      "example_sql": { "<question sha256>": { "value_sha256": "<sql sha256>", "tier": "B", "tier_source": "field-default", "origin": "baseline-initial", "approval_ref": null } },
      "trusted_assets": {
        "top_customers": {
          "value_sha256": "<sql+params sha256>",
          "tier": "A",
          "tier_source": "per-entry",
          "semantic_parts": [
            {"kind": "aggregate", "locator": "<精确子串或 AST 路径>"},
            {"kind": "measure", "locator": "<精确子串或 AST 路径>"}
          ],
          "origin": "baseline-initial",
          "approval_ref": null
        }
      },
      "benchmarks": { "<question sha256>": { "value_sha256": "<expected_sql sha256>", "tier": "B", "tier_source": "field-default", "origin": "baseline-initial", "approval_ref": null } }
    }
  }
}
```

**tier 字段（第二轮 tier 裁决 + 第五轮新增 D 档）**：`tier`（`A`/`B`/`D`）与 `tier_source` 是**基线条目必填**；`semantic_parts` 在混合条目上必填、声明为主，**结构为 `[{kind, locator}]`**（§1.5）。基线**只存哈希**（安全侧要求），因此 `tier`/`tier_source`/`semantic_parts` 是唯一可读的结构化元信息，评审时看它们与 key，不看原文。**`joins` / `column_values` 的条目默认 `tier: D`、`tier_source: field-default`；含度量/聚合/派生口径/时间口径/来源口径/过滤口径的条目按内容升 A（`tier_source: per-entry`）**——tier 只决定迁移义务与审批路径，**不决定是否阻断**（§1.2）。

**`semantic_parts` 的 H6305 边界与取值（已裁决，安全与治理工程师，2026-12-26；第十四轮按数据架构师裁决改为结构化声明）**

- **边界够**：取值**只存在于 `config/freeze/` 基线**，**不进事件层、不进任何被 H6305 子串黑名单断言覆盖的序列化输出**。
- **结构（第十四轮）**：声明为 **`semantic_parts: [{kind, locator}]`**——`kind` 取值**闭集** `measure` / `aggregate` / `derived` / `time` / `source` / `filter`；`locator` **必须能在该 SQL 文本中定位**（精确子串或 AST 路径）。
- **既有扁平写法已被取代**：原扁平数组（`["projection-list", "aggregate"]` 与 `["where", "order-by", "limit"]`）**不再使用**——`where` / `order-by` / `limit` 这类**不算指标语义**的部分不需要声明（判据是**是否写死值**，§1.5）。
- **黑名单结论不变**：安全侧要求「`select-list`（含黑名单子串 `select`）现在就改为不含黑名单子串的写法、不留『将来进事件层再改』」仍然成立——**新的 `kind` 闭集同样不含 H6305 黑名单子串**（`projection-list` 的改名背景即此）。
- **INV-10 定为大小写不敏感**：黑名单匹配**大小写不敏感**，**不留「小写可以过」的灰色地带**——大写或混合大小写写法同样命中。
- **门禁失败信息只打 key 与哈希、不打口径明文——这条对基线同样适用**（与安全侧对失败信息的要求一致，§3.6）；**「缺声明」「`locator` 不可定位」也只打 key，不打 SQL 原文**。

**安全侧要求（2026-12-26）**：基线**只存哈希**（条目 key + `value_sha256`），**不存口径明文**；基线文件**对服务进程只读**；**不从 workspace 目录加载**（只能来自随代码发布的 `config/freeze/`，避免运行时目录被改写后绕过门禁）；失败信息**只打 key 与哈希**，不打口径原文（§3.6）。

**规范化规则（只做文本层面，不做语义解析）**：

- YAML 解析后取值（不比较原文件字节，因此纯格式改动不触发失败）。
- 字符串：去首尾空白、统一换行 `\n`；**不**改写标识符、字面量与大小写（改写会掩盖真实语义变化）。
- dict：按 key 排序后比较；list：保序比较（示例/基准的顺序影响提示词顺序）。
- `joins`：`list[Join]`（`left`/`right`，`src/genie/agents/definition.py:18-20`）按 **list 保序**比较（顺序即提示词「表间关系」段的顺序，`src/genie/semantic/context.py:58-60`）；`column_values`：`dict[str, list[str]]` 按 **key 排序、值列表保序**比较（值列表顺序即提示词「取值字典」段的字面值顺序，`src/genie/semantic/context.py:73-77`）。
- `instructions`：按行拆成条目集合（新增一行 = 新增条目）。**四条规则（数据架构师裁决 3）＋五条边界（数据架构师裁决，2026-12-27，第十四轮）**：
  1. **空行不成条**——空行既不进条目集合，也不参与顺序指纹。**`instructions` 没有注释语法**：任何以 `#`、`//`、`--` 开头的行**都是内容**，**不得当注释丢弃**（**原「空行与纯注释行不成条」的写法已按第十四轮裁决改掉**）。
  2. **行内改写判为「修改」= 失败**，**禁止实现成相似度阈值**——不允许「相似度高于 X 视为同一条」这类近似比较，近似比较会让改写口径静默通过。
  3. **顺序必须单独指纹**：另存 `sequence_sha256`，**顺序变化按「修改」处理**（顺序影响提示词顺序，进而影响生成 SQL 的语义）。
  4. **顺序指纹的输入是「按原顺序的规范化行序列」（不含空行）**——因此**空行与行尾差异不改变指纹，这是有意的**；**拼接分隔符本轮未裁，仍待数据架构师定**。
  - **边界 ① 行尾先统一再拆行**：`\r\n` 与孤立 `\r` **一律规范化为 `\n` 再拆行**；**条目 key 与 `sequence_sha256` 的输入都必须是规范化后的行**（否则同一行在不同平台算出不同 key）。
  - **边界 ② 不可见字符与 Unicode 不做隐式规范化**：**不 strip 零宽字符、不做 NFC/NFKC 折叠**；改为**检测即阻断**——行内含**非 ASCII 不可见字符**（零宽空格 / 连接符 / BOM / 方向控制符等），或**Unicode 规范化后与原文不同的行**，按**修改**处理并**要求人工确认**。
  - **边界 ③ 重复行不去重**：重复行本身是内容，**去重会掩盖「删掉其中一处」这种修改**；**顺序指纹按原顺序包含重复行**。
  - **边界 ④ `instructions` 无注释语法**（见规则 1）：`#` / `//` / `--` 开头的行都是内容。
  - **边界 ⑤ 顺序指纹输入＝按原顺序的规范化行序列（不含空行）**（见规则 4）。
- **不解析 SQL 语义**、不判断两条 SQL 是否等价（那是冲突检测 ADR 的范围）。

### 3.3 差异检查规则

| 情形 | 判定 | 理由 |
|---|---|---|
| 基线有条目、当前有同 key 且 `value_sha256` 相同 | 通过 | 未变 |
| 基线无、当前有（新增 key / 新增行 / 新增示例） | **失败** | 新增口径。**A + B + D 全部阻断**（第二轮 tier 裁决 + 第五轮 D 档），tier 不改变是否阻断 |
| 基线有、当前有但 `value_sha256` 不同（修改） | **失败** | 可能是 bug 修复，也可能是改口径——机器不判断，交给评审（§3.4）。**A + B + D 全部阻断** |
| 基线有、当前无（**删除**） | **失败** | **已裁决（项目经理，2026-12-26，第七轮；产品负责人提出）**：**对已冻结字段的删除视同修改，过渡期拒绝并审计**——删除基准题会改动 60 题评测基线，删除可信资产会改变口径表达。**阶段差异（不矛盾）**：**冻结期（P0—P3）删除＝失败**；**退役阶段**的判据是「**冻结字段必须为空**」，**那时删除才是目标**（§4 退役动作、§5）。删除同样可由 `config/freeze/exceptions.json` 的例外覆盖（范围与到期要求不变），例外**不得**覆盖「冻结期不得新增含 A 档字段的 agent」（§3.8） |
| 当前 agent 不在基线里，且**含 A 档字段条目**（新 agent） | **失败** | **已裁决（裁决 10）**：冻结期不得新增含 A 档字段（`sql_expressions`/`synonyms`/`instructions`）的 agent。**第三轮裁决补充**：`joins` / `column_values` 中**按内容升 A**（含来源口径或过滤口径）的条目同样触发本行 |
| 当前 agent 不在基线里，且**只含 B 档 / D 档条目** | **失败，需走基线变更审批** | **已裁决（裁决 10 + 第二轮 tier 裁决 + 第五轮 D 档）**：不含 A 档的新增 agent 需**产品负责人批准**，且 B 档与 D 档同样阻断；批准以可解析 `approval_ref` 落到基线条目并双签（§3.4），口头批准不接受。**默认 D 的 `joins` / `column_values` 条目同样落在本行** |
| 条目缺 `tier` 或 `tier_source` | **失败** | tier 声明必填（§1.5） |
| `tier` 相对字段级默认被**下调或上调**（如 A → B、A → D、D → A）且无 `approval_ref` | **失败** | **第二轮 tier 裁决 + 第五轮 D 档**：tier 变更（**上调与下调同口径**）视为基线变更，需双签且在基线 diff 可见；门禁只校验声明存在且未被无声变更，**不校验语义正确性** |
| `instructions` 的 `sequence_sha256` 与基线不同（顺序变化） | **失败** | **数据架构师裁决 3 + 第十四轮边界**：顺序单独指纹，**顺序变化按「修改」处理**（顺序影响提示词顺序）；**空行不成条、不参与顺序指纹；`instructions` 无注释语法；重复行不去重、按原顺序计入；指纹输入是规范化后的行序列（行尾先统一为 `\n` 再拆行）** |
| `instructions` 某一行内容变化（含行内改写） | **失败** | **数据架构师裁决 3**：行内改写即「修改」；**禁止实现成相似度阈值**（近似比较会让改写口径静默通过）；**第十四轮**：行内含非 ASCII 不可见字符或 Unicode 规范化后与原文不同的行同样按「修改」处理并要求人工确认 |
| `instructions` 某一行含**非 ASCII 不可见字符**（零宽空格 / 连接符 / BOM / 方向控制符等），或 **Unicode 规范化后与原文不同** | **失败** | **第十四轮**：**不做隐式规范化**（不 strip 零宽字符、不做 NFC/NFKC 折叠），**检测即阻断**——按「修改」处理并**要求人工确认** |
| 混合条目**缺 `semantic_parts` 声明** / **缺双签记录** / **`locator` 无法在该 SQL 中定位** | **失败** | **第十四轮**：门禁校验三件任一不满足即失败（**声明不可核对 ≠ 通过**）；**默认从严**——未声明的混合条目**按 A 处理并报「缺声明」，不得按 B 放行**（§1.5、§8.11） |
| `trusted_assets[].sql` **机器初判命中**（聚合函数或 `GROUP BY`；`SELECT` 项含派生表达式；时间函数或写死的时间区间字面量；`JOIN` / 多源 / 子查询来源；**字面量谓词**）但条目仍记 B | **失败** | **第十四轮**：命中即**候选升 A**；纯参数占位符过滤（`:param`）、排序、行数限制**保持 B**，判据是**是否写死值**。**判据唯一性**：回引 ADR-009 决策 1 与决策 8，门禁不另写判据文字（§1.5、§8.11） |
| `knowledge_store.joins` / `knowledge_store.column_values` **新增或修改** | **失败** | **已裁决（项目经理，第三轮 + 第五轮 D 档）**：两个字段**纳入按字段整体冻结**（不新增、不修改），**默认 tier 记 D**；**阻断口径与 A + B 完全一致**（新增=失败、修改=失败、删除=失败），tier 不改变是否阻断（§1.2、§8.8） |
| `tables` / `name` / `description` 变化 | 仅记录 | **已裁决（裁决 7 + 第三轮）**：C 档**只剩这三类**，不阻断、只记录 |

**「不得放宽」的附加断言**（与**安全侧交付物（未入库，路径待入库）**的授权冻结退役草案分工：那边管授权执行点，这边管口径）：

- **安全侧要求（2026-12-26，本轮基线更正）**：本门禁**不重复实现**「SqlGuard 调用点不得减少」与「`max_rows` 不得放大」——这两条**引用授权门禁**（`config/freeze/authz-surface.json`，安全侧交付、**未入库**）：
  - **调用点是 16 处**（**不是 12 处**；12 是入口路径数）。基线 `call_sites` 为 **16 条**。
  - **键的形态是「文件 + 所在符号 + 被调用者」，不含行号**——避免行号漂移导致误失败。
  - **口径用集合相等**：当前调用点集合必须**精确等于**基线集合，**增减都失败**；**减少同样是失败**（减少意味着有路径不再过 guard）。
  - 本门禁只断言不与之冲突，不复制同一断言。
  - **本分支无法独立复核这 16 条的键集合**（基线文件未入库），本文只按安全侧基线引用。
- 冻结字段不得新增写入入口（新增 `agent.*` 动作能改 `knowledge_store` / `instructions` 即失败）。

### 3.4 基线生成与更新（禁止无声改基线）

- **生成**：`uv run pytest tests/test_metric_definition_freeze.py --update-freeze-baseline`，把当前 `agents/*/agent.yaml` 写成基线，`origin` 默认 `baseline-initial`，并记录 `generated_from`（当前 HEAD sha）。
- **更新（新增或修改条目）**：必须显式带审批引用，生成的条目 `origin: "approved-change"` + `approval_ref` 非空。**示例引用必须真实存在**（**数据架构师必改一**）：本仓库 `docs/decisions/` 只有 `001`—`007`，`openspec/changes/` 只有 `archive` 目录（不是 change），因此示例统一用 **`--approve-ref ADR-007`**（`docs/decisions/007-process-and-mode-boundaries.md` 真实存在）。原草案里的 `ADR-008` 与 `openspec/changes/metric-freeze-exception` **在本仓库不存在**，写进示例会让「引用必须可解析」的断言直接失败，已删除。真实的口径基线变更必须**先新建**对应 ADR 或 openspec change 目录再引用；示例命令不得当作可执行命令直接跑。
- **已裁决（裁决 9）：双签与 `approval_ref` 形式**——基线更新由**产品负责人与数据架构师双签**（抄送安全与治理工程师）；`approval_ref` **必须是 ADR 编号或 openspec change 引用，不接受口头批准**。**第十五轮补充（项目经理裁定）**：`approval_ref` **可为 change 目录，或该目录内的 owner 裁决记录文件**——**两种形式都必须可解析**（见机器断言第 1、2、3 条），**两种形式的硬校验都不削弱**。**会签记录的机器判定见下方机器断言第 8 条（本轮收紧：只有 `conclusion = approved` 算通过）**。
- **机器判定「无声改基线」**（八条断言，缺一即失败；第 3 条另带一条显式目录字段子条）：
  1. **正则形式（硬断言）**：基线中每个 `origin != "baseline-initial"` 的条目必须有合法 `approval_ref`，形式为 `^ADR-\d{3}$`，或 **openspec change 引用的两种形式之一**（**第十五轮补充，项目经理裁定**）——**目录形式** `^openspec/changes/(?!archive$)[a-z0-9-]+$`；**目录内文件形式** `^openspec/changes/(?!archive$)[a-z0-9-]+/[A-Za-z0-9._-]+$`（**只允许该 change 目录下的单层文件名**：**不得含 `..`**、**不得再嵌套子目录**，避免逃出该 change 目录；例如 `openspec/changes/remove-sales-synonym-mapping/owner-decision.md`）。**两种形式都排除 `archive`**（**已裁决**：`openspec/changes/archive` 不是有效引用，**已归档 change 不得作为新例外依据**）。**正则的具体形态以安全侧最终口径为准**（本条给出的文件形式正则为草案形态）；**只过正则不算通过**，必须同时满足第 2、3 条。
  2. **存在性（硬断言）**：`approval_ref` 指向的**文件或目录必须真实存在**，**不存在即失败**（不接受悬空引用）。**两种形式分别校验**（**第十五轮补充**）：**目录形式**——该目录必须真实存在；**目录内文件形式**——**该文件必须存在、必须位于该 change 目录内，且该目录本身也必须存在**（**文件存在但目录不存在、或文件不在该目录内，一律失败**）。**ADR 引用同理**：`ADR-NNN` 必须能解析到 `docs/decisions/NNN-*.md`（**现状 001—007**）。**本条与第 1 条是两条独立断言，缺一即失败——门禁实现不得只做正则校验**。ADR-009 决策 8 已写明：例外登记生效前 `openspec/changes/catalog-metric-view-assets` 目录必须先创建，否则本断言会失败（§3.8）。
  3. **标记文件（硬断言，已裁决）**：**目录形式**——引用目录必须存在**且含 `.openspec.yaml`**；**目录内文件形式**——**该文件所在的 change 目录必须存在且含 `.openspec.yaml`**（**第十五轮补充**；只有目录不够、只有文件也不够——**空目录或半成品目录不算有效引用**）。安全侧已核对 `openspec/changes/archive/*/` 每个 change 目录都有 `.openspec.yaml`。
     - **显式目录字段 `approval_ref_change_dir`（第十五轮补充，第 3 条子条）**：登记方可显式给出该字段指向 change 目录本身；**门禁两种形式都接受**（`approval_ref` 写目录或写目录内文件均可）。该字段**不是新判据**，只是把目录形式显式化；若同时给出 `approval_ref_change_dir`，门禁校验它与 `approval_ref` 指向的目录一致（**文件形式时即该文件所在目录**），**不一致按「字段不符 → 门禁失败」处理**（失败方向从严，与本轮「未知 / 缺失 / 类型不符一律失败」一致）。
  4. 基线 `generated_from` 必须是当前 HEAD 的祖先（`git merge-base --is-ancestor`），防止基线来自未合并分支。
  5. 阶段 3 起（§5）`--update-freeze-baseline` **不允许任何差异**：出现**新增 / 修改 / 删除**条目时命令直接失败，必须走人工评审 + 审批引用（**第七轮裁决：删除视同修改**，不再有「只允许删除」的例外）。
  6. **tier 变更视为基线变更**（第二轮 tier 裁决）：`tier` / `tier_source` 的改动必须带可解析 `approval_ref` 并由**产品负责人与数据架构师双签**，且在基线 diff 中可见；**无声变更 tier 即失败**（**上调与下调同口径**）。门禁**不校验语义正确性**（第十四轮：SQL 解析只用于候选升 A 的机器初判与 `locator` 可定位性校验，不做语义判断）。
  7. **例外到期（第十五轮收紧，§3.8）**：`expires_at` **必填**；`expires_when` **只能取封闭谓词集**（`path_exists` / `path_absent` / `gate_mode_equals` / `adr_exists` / `all_of` / `any_of`，**嵌套不超过两层**）且**必须同时带 `expires_at` 最迟到期日**；**两者取先到者**；**门禁每次检查时求值**——**谓词未知、字段缺失、类型不符、求值出错一律门禁失败（例外视为已到期）**；**到期即门禁失败**；**口径门禁切到 `retired` 那一刻该例外即过期**，按「过期即失败」判失败并**要求先清理条目**，**不得在 `retired` 模式下静默忽略例外**；**续期只能新登记一条带新 `approval_ref` 与新双签的例外，不得原地改到期**。
  8. **会签记录判定（硬断言，本轮收紧；第十五轮把格式与判定项写全）**：基线变更与例外登记的**双签记录必须机器可读**，且**不得只校验文件存在**——① 记录位于承载该变更/例外的 change 目录 `approvals/` 下，**文件数正好两个**（**多出或缺少一律失败**；「多出 / 缺少」指**记录文件数**，记录里的辅助字段不计入）；② **两个 `role` 正好是产品负责人与数据架构师各一条**（**未知 `role` 一律失败**）；③ **`role` 与 `signer` 必须是两个独立字段**（**不得只用一个合并字段承载两者**，否则「两个不同 signer」的判定会误通过），**`signer` 非空且两者不同**（**`signer` 为空或两位同一 `signer` 一律失败**；`signer` 是否带角色名前缀由登记方与安全侧对齐，门禁不解析 bot 编号）；④ **`date` 为 ISO 8601 日期**；⑤ **只有 `conclusion = approved` 算通过**——`pending`、`rejected`、**缺字段**、**未知取值**一律**门禁失败**；⑥ **`ref` 指向 change 目录内的 owner 裁决记录文件**（**文字引用按「引用必须可解析」不合格**；文件形式按第 1、2、3 条的**目录内文件形式**校验）。**PR 描述不算记录**。此前建议的 `{approved, rejected}` 两值集**作废**（`pending` 必须被判为未通过，未知取值必须失败）。

  **`catalog-metric-view-assets` 的前置**：`openspec/changes/catalog-metric-view-assets` 目录**尚未创建**；**前置未满足前该引用必须判失败，不要为了让它通过而放宽存在性断言**（第 2、3 条）。**本轮注明**：产品负责人的 P0 草案目录在本地分支 `jimmylu/spec-catalog-metric-view`（该分支上 `openspec/changes/catalog-metric-view-assets/` 已存在且含 `.openspec.yaml` 等 8 个文件），**需先合入 main**；**前置保留为硬断言，前置未满足即判失败**。**第十五轮语义澄清（不削弱）**：该前置**只对引用 `catalog-metric-view-assets` 的情况生效**；引用**其它** change 目录的例外按「**对检查时的仓库状态求值**」判定——承载删除的 PR 自带 change 目录与双签记录时，合入后引用即可解析（§3.8「引用可解析性的语义澄清」、§8.12 裁决 5）。**本断言不删、不放宽**。
- **评审面**：基线文件的 diff 就是「本次新增/修改了哪些口径」的评审清单；**已裁决（裁决 9）**：评审人为**产品负责人与数据架构师双签**（抄送安全与治理工程师），在 PR 里只看这一个 diff；口头批准不接受。

### 3.5 运行时写入路径必须同样冻结

只做 git 侧基线会漏掉运行时写入。**数据架构师裁决 4：写入路径必须补全**（原草案只点了 `set_knowledge` / `update_definition` / `save` 三条，漏了 B 档的六个增删动作、`agent.delete`、HTTP 路由与**草稿写路径**）。

**必须同样检查的动作（全部点名）**

| 动作 | 写入位置 | 触及的冻结字段 |
|---|---|---|
| `agent.update_definition`（`src/genie/actions/agents.py:140`） | 草稿（`FIELDS` 整体替换，`:25-34`） | `instructions`、`knowledge_store`、`example_sql`、`trusted_assets`、`benchmarks` + C 档 `name`/`description`/`tables` |
| `agent.set_knowledge`（`:217`） | 草稿（`KNOWLEDGE = ("synonyms", "joins", "sql_expressions", "column_values")`，`:35`） | **四个键全部是冻结字段**：A 档 `synonyms`/`sql_expressions` + **冻结字段 `joins`/`column_values`（默认 D、按内容升 A，第五轮裁决）** |
| `agent.add_example` / **`agent.remove_example`**（`:153`、`:163`） | 草稿 | `example_sql`（B 档）；**`remove_example` 是删除动作＝视同修改，冻结期失败并审计**（第七轮裁决） |
| `agent.add_trusted_asset` / **`agent.remove_trusted_asset`**（`:172`、`:189`） | 草稿 | `trusted_assets`（B 档，逐条判定，§1.5）；**`remove_trusted_asset` 是删除动作＝视同修改，冻结期失败并审计**（第七轮裁决） |
| `agent.add_benchmark` / **`agent.remove_benchmark`**（`:198`、`:208`） | 草稿 | `benchmarks`（B 档）；**`remove_benchmark` 是删除动作＝视同修改，冻结期失败并审计**（第七轮裁决） |
| `agent.save`（`:240`） | `AgentStore.create`/`update` → `AgentStore._write`（`src/genie/agents/store.py:67,76,97-104`）原地覆写 `agents/<id>/agent.yaml`，再 `AgentRegistry.put`（`src/genie/agents/registry.py:28-31`） | 全部冻结字段（可带 `definition` 直接整体覆盖） |
| `agent.delete`（`:296`） | `AgentStore.delete`（`src/genie/agents/store.py:87`）+ `AgentRegistry.remove` | **删除整个 agent＝删除其全部冻结条目＝视同修改，冻结期失败并审计**（第七轮裁决）；必须走同一检查点以免绕过 |
| `agent.discard_draft`（`:315`） | 删草稿 | **删草稿不删除已保存定义里的冻结条目**（草稿优先于已保存定义，丢弃草稿即回到已保存定义），因此**不构成「删除冻结字段」**；但**仍必须走同一检查点**，且**不得用于绕过冻结**（例如先写草稿再丢弃不能把已保存定义改掉） |
| 撤销/恢复 | `AgentFiles.put` / `delete`（`src/genie/agents/store.py:118-123,125`） | 全部冻结字段（撤销恢复会**再写一次** `agent.yaml`） |

**必须同样检查的 HTTP 路由**（`src/genie/api/routers/agents.py`，前缀 `/api/v1/agent-definitions`，`:15`）

| 路由 | 落到动作 | 备注 |
|---|---|---|
| `POST /api/v1/agent-definitions`（`:62`） | `agent.save` | 带 `definition`，可直接整体覆盖 |
| `PUT /api/v1/agent-definitions/{agent_id}`（`:84`） | `agent.save`（`:91`，`only="update"`） | 带 `definition` |
| `DELETE /api/v1/agent-definitions/{agent_id}`（`:95`） | `agent.delete`（`:101`） | **删除整个 agent＝删除其全部冻结条目＝视同修改，冻结期失败并审计**（第七轮裁决） |
| **`PUT /api/v1/agent-definitions/{agent_id}/draft`**（`:114-141`） | **无动作**，直接 `platform.store.put("drafts", …)`（`:131-141`） | **不经注册表、不经 `AgentStore._write`**；见下 |

**草稿写路径必须同样检查（关键）**：`PUT /api/v1/agent-definitions/{agent_id}/draft` 把 `definition` 直接写进 workspace 的 `drafts` 表，**不经过 `AgentRegistry`、也不经过 `AgentStore._write`**；而草稿**优先于**已保存定义（`src/genie/agents/draft.py:46-55` 的 `current()`：先读草稿，没有才读已保存定义）。因此**检查点只放在 `validate_agent` 之后、`_write` 之前是不够的——它覆盖不到草稿写路径**，草稿里可以先写入新增口径再由后续路径带出。**草稿写路径必须执行同一套检查**（草稿同样受冻结约束：过渡期内草稿也不得新增/修改口径条目）。

**前端编辑路径只是产品措施，门禁不能依赖**：前端（`web/`）禁用某些编辑入口、在 UI 上提示「冻结期」都只是产品层措施，**不构成门禁**；任何检查必须落在后端动作与写路径上，因为动作与 HTTP 路由可被直接调用。

**冻结字段与 C 档同动作写入，必须按条目判定（第三轮裁决同步）**：`agent.set_knowledge` 的 `KNOWLEDGE = ("synonyms", "joins", "sql_expressions", "column_values")`（`src/genie/actions/agents.py:35`）**四个键全部是冻结字段**——`synonyms` / `sql_expressions` 默认 A，`joins` / `column_values` **默认 D** 且含度量/聚合/派生口径/时间口径/来源口径/过滤口径的条目按内容升 A（§1.2、§8.8）；`agent.update_definition` 的 `FIELDS`（`:25-34`）同时含冻结字段与 C 档（`name`、`description`、`tables`）。**不能按动作整体放行或整体拒绝**，必须按「字段 → 条目」逐条判定（§3.3），否则要么漏掉口径条目，要么把 C 档的正常记录也拦成失败。**`joins` 与 `column_values` 在动作写路径与草稿写路径（`PUT /api/v1/agent-definitions/{agent_id}/draft`）都必须同样检查**——草稿写路径不经过注册表与 `AgentStore._write`，见上一段。

**因此**：**同一份基线必须随代码发布到运行时可读路径**，并在**上述全部写路径**（含草稿写路径）执行同一套「当前条目 ⊆ 基线条目且值一致」检查，失败返回 `422 METRIC_DEFINITION_FROZEN`，错误体沿用平台统一错误体（`{"error": {"code", "message", "details"}}`，`details` 列出新增/修改的字段路径）。

**安全侧要求（2026-12-26）**：基线**对服务进程只读**，且**不从 workspace 目录加载**（只从随代码发布的 `config/freeze/` 读）；运行时 422 属拒绝类事件，必须进审计（事件 schema 草案 §4.3、安全要求 9）。

**冻结拒绝必须落审计（第七轮裁决 + 安全要求 9）**：**冻结门禁的拒绝（含新增 / 修改 / 删除三类差异）同样进审计**——按安全要求 9 处理：**运行时 422、401、403、5xx 都要进审计**；拒绝事件**可做有界聚合或限流，但不得完全不记**；建议单列 `guard_pass_backend_rejected_total`（**已裁决采纳**，见事件 schema 草案 §7.3.1 裁决 4）。**删除被拒绝也必须落审计**（删除基准题会改动 60 题评测基线、删除可信资产会改变口径表达，拒绝本身是可排障与可追责的事实）。**第十五轮补充（2026-12-27）**：运行时写路径若再写已冻结条目（例如 `synonyms.销售额`），冻结检查必须拒绝并写事件，**按 INV-15 记 `outcome = rejected` + `error_class = state`（`invalid_state`）**——冻结是状态闸门、不是主体授权判定，**主体无写权限才是 `denied` + `authz`**；`invalid_state` 的字段归属与 INV-15 机器形态**以安全侧词表为准，本文不代写、不自造取值**（§3.8、§8.12 裁决 6）。

### 3.6 失败信息样例

**门禁待实现**（`tests/test_metric_definition_freeze.py` 与 `config/freeze/metric-definitions.json` 在仓库内都不存在）。以下是**待实现后的预期输出样例**，**不是当前已发生的失败**。

```text
FAILED tests/test_metric_definition_freeze.py::test_no_new_metric_definitions
口径冻结门禁失败：平台侧新增、修改或删除了 3 条口径定义（基线 config/freeze/metric-definitions.json @ 5412fa8）
  + agents/sales/agent.yaml  knowledge_store.sql_expressions["毛利率"]
      value_sha256 = 9f2c…（基线无此 key）                    [新增]
  ~ agents/sales/agent.yaml  instructions lines["<key>"]
      基线 value_sha256 = 41ab…
      当前 value_sha256 = c07d…                              [修改]
  - agents/sales/agent.yaml  benchmarks["<question-key>"]
      基线 value_sha256 = 5d3e…（当前无此 key）               [删除＝修改]
  ~ agents/sales/agent.yaml  instructions sequence_sha256
      基线 sequence_sha256 = 7c1e…
      当前 sequence_sha256 = 2f88…                           [顺序变化＝修改]
  ! agents/sales/agent.yaml  trusted_assets["top_customers"]  tier A → B（tier_source=field-default）
      缺可解析 approval_ref                                     [tier 无声下调]
  ! agents/sales/agent.yaml  trusted_assets["top_customers"]  混合条目缺 semantic_parts 声明
      （只打 key，不打 SQL 原文）                                  [缺声明＝按 A 处理，不得按 B 放行]
过渡期内平台侧不得新增口径定义、不得改写既有口径、也不得删除已冻结条目（ADR-007 决策 4 过渡期条款 (a)；第七轮裁决：删除视同修改）。
处理方式：
  1) 撤销本次改动（把新增的条目去掉、把修改与删除的条目改回基线值）（推荐）；或
  2) 走评审后更新基线：uv run pytest tests/test_metric_definition_freeze.py \
       --update-freeze-baseline --approve-ref ADR-007
     （示例引用，ADR-007 在本仓库真实存在；真实变更须先新建对应 ADR 或
      openspec change 目录，悬空引用会直接失败）
     并在 PR 中由产品负责人与数据架构师双签基线 diff。
不得通过直接编辑基线文件绕过（每条非初始条目必须带可解析的 approval_ref）。
```

**删除在失败信息里的形态**：删除按「基线有、当前无」判定，标 `[删除＝修改]`；**失败信息只打 key 与哈希、不打口径明文**（安全侧要求，本节末段）。**冻结期（P0—P3）删除＝失败**；**退役阶段**判据是「冻结字段必须为空」，那时删除才是目标（§4、§5）——两者不矛盾。

**安全侧要求（2026-12-26）**：失败信息**只打 key 与哈希**，**不打口径原文**（口径文本属业务语义，且可能含敏感写法）；需要看原文时由有审计角色的人在 PR diff 或 `agent.yaml` 里看。

### 3.7 备选方案与不采用原因

| 备选 | 不采用原因 |
|---|---|
| 对 `agents/**/agent.yaml` 整文件取哈希 | 任何格式改动都会红，修 bug 也必须改基线，噪音大且会诱发「顺手改基线」 |
| 只在 CI 里 `git diff` 人工看 | 不是机器可判定；`docs/` 类改动不触发门禁的教训（报告第 8 节第 8 项）说明「靠人看」在路径过滤下会漏 |
| 只冻结 A 档、不冻 B 档 | 新增 `example_sql`/`trusted_assets` 同样是新增口径表达，且 `trusted_assets` 可执行；**第二轮 tier 裁决已定 A + B 全部阻断**（**第五轮起为 A + B + D**），tier 只决定迁移义务与审批路径 |
| 用 SqlGuard 覆盖 `sql_expressions`/`synonyms` | SqlGuard 只判「单条只读 + 表范围」，判不了口径；且会与「不得放宽/不得收紧现有校验」的冻结原则冲突 |
| 解析自然语言判断是否与 SQL 一致 | 明确不做（§7），属冲突检测 ADR |

### 3.8 冻结例外登记（安全与治理工程师，2026-12-26）

冻结期内的例外**只能**登记在 `config/freeze/exceptions.json`，由门禁读取：

| 字段 | 要求 |
|---|---|
| `approval_ref` | 必填，**必须可解析**（ADR 文件或 openspec change 目录真实存在，不接受悬空引用）；形式沿用裁决 9（ADR 编号或 openspec change 目录，不接受口头批准） |
| 到期 | **必填 `expires_at`（绝对时间）**；`expires_when` **可选但只能取封闭谓词集**（`path_exists` / `path_absent` / `gate_mode_equals` / `adr_exists` / `all_of` / `any_of`，**嵌套不超过两层**），且**带 `expires_when` 的条目必须同时写 `expires_at` 最迟到期日**；**两者取先到者**；**门禁每次检查时求值**，谓词未知 / 字段缺失 / 类型不符 / 求值出错**一律门禁失败（例外视为已到期）**；**到期即门禁失败**；**续期只能新登记带新 `approval_ref` 与新双签的例外，不得原地改到期**（**第十五轮裁决**，见本节下方） |
| 范围 | 必填：适用哪个 agent、哪些字段、哪条规则 |
| 展示 | 治理页可展示例外清单（含到期） |

**四类不允许例外**（安全侧要求）：

1. 平台新增授权执行点；
2. 放宽 fail-closed；
3. 新增直连数据库；
4. 平台新增策略语义或口径定义。

**例外不得覆盖「冻结期不得新增含 A 档字段的 agent」（数据架构师裁决 4）**：`config/freeze/exceptions.json` 只能豁免**已存在 agent 的具体字段/条目**，**不得**豁免「新增含 A 档字段（`sql_expressions`/`synonyms`/`instructions`）的 agent」这条规则——该规则没有例外路径，只能走基线变更双签（§3.4）。（第 4 类「平台新增策略语义或口径定义」不允许例外，本条是它在 agent 粒度上的显式化。）

**例外同样覆盖删除（第七轮裁决）**：删除已冻结条目**视同修改**，因此**例外登记的适用范围同时覆盖删除动作**（`agent.remove_example` / `agent.remove_trusted_asset` / `agent.remove_benchmark`，以及删除整条 `instructions` 行、删除 `knowledge_store` 条目、删除整个 agent）；**范围与到期要求不变**（范围必填、到期必填且过期即门禁失败）；**例外仍不得覆盖「冻结期不得新增含 A 档字段的 agent」**。

**tier 不能用来绕过**（第二轮 tier 裁决 + 第五轮 D 档）：把条目声明为 B 档或 D 档**不构成例外**，也不改变是否阻断——**A + B + D 全部阻断**；tier 变更走的是基线变更双签路径（§3.4），不是 `exceptions.json`。

**已裁决（项目经理，2026-12-27，第十五轮；安全与治理工程师复核中）：例外范围白名单两类**

门禁按「各 change 自己声明的例外范围」判定，但**范围白名单只有两类**；**声明超出白名单即门禁失败**：

| 类 | 范围 | 允许动作 | 必备 |
|---|---|---|---|
| (a) 基准题改造（现行） | 仅 `benchmarks` 字段，且仅限该 change 目录内的题 | 按 O13 现行口径，**不变** | `approval_ref` + 双签 + 到期 |
| (b) owner 裁决的错误映射纠正 | 仅 `knowledge_store.synonyms` 与 `instructions` 的**单条删除** | **只删不改写**（**不得新增、不得改写**） | **owner 裁决记录 + 双签 + 到期**（下方四条硬条件） |

**其它字段仍不在例外范围**：`example_sql`、`trusted_assets`、`knowledge_store.joins`、`knowledge_store.column_values`、`sql_expressions` 一律不在例外范围内；**(a) 类保持现行口径不变**。**本轮不变项**：删除视同修改（§8.9）、A + B + D 全部阻断、tier 术语表四档 A / B / C / D、四类不允许例外、例外不得覆盖「冻结期不得新增含 A 档字段的 agent」。

**(b) 类四条硬条件（缺一即门禁失败）**

| 条件 | 硬条件 | 机器判定 |
|---|---|---|
| (a) | **owner 裁决记录进 change 目录** | change 目录内必须有 `owner-decision.md`：**逐字引用** owner 裁决原文 + **Orca item 编号** + **日期**；会签记录的 `ref` **指向该文件路径**——**文字引用按「引用必须可解析」不合格**。**与 §3.4 的对应关系（第十五轮补充）**：`ref` / `approval_ref` 写**目录内文件形式**（`openspec/changes/<change>/owner-decision.md`）时，按 §3.4 机器断言第 1、2、3 条的**目录内文件形式**校验——**文件须存在、位于该目录内，且该目录本身也必须存在且含 `.openspec.yaml`**；**本条与 §3.4 的目录断言不再互斥，两种形式的硬校验都不削弱** |
| (b) | **「仅删除」机器判定** | 每条例外声明 `(path, field, entry)`；门禁核对四条：① **变更后条目集合 = 变更前 − 声明条目**；② **其余条目哈希与基线一致**；③ **同一变更里其它字段与其它文件无差异**；④ **声明条目变更后不存在**。**任一不满足即失败**。**判定范围待明确（登记方已提出）**：③ 的「其它文件无差异」按声明的 `path` 范围解释，**登记文件本身（`config/freeze/exceptions.json` 与 change 目录）是否计入**须在门禁落地时写明；**在写明前不得放宽对 agent 定义文件的核对** |
| (c) | **到期** | 按本节到期口径：`expires_at` 必填；`expires_when` 只能取封闭谓词集且必须同时带 `expires_at` 最迟到期日、两者取先到者；**到期即门禁失败** |
| (d) | **范围不变** | **一条例外只覆盖它声明的那一条**；**`instructions:27` 的删除另立一条例外，不并进 synonyms 那条** |

**已裁决（项目经理，2026-12-27，第十五轮；安全与治理工程师复核中）：`expires_when` 封闭谓词集与 `expires_at` 兜底**

| 谓词 | 语义 | 约束 |
|---|---|---|
| `path_exists` | 仓库根下的相对路径在**检查时的仓库状态**中存在 | 必须是**仓库根下的相对路径**；**不得含 `..`**、**不得逃出仓库根** |
| `path_absent` | 仓库根下的相对路径在检查时的仓库状态中不存在 | 同上 |
| `gate_mode_equals` | 某门禁在 `config/freeze/gates.json` 的 `mode` 等于给定值 | **gate 不存在即失败**；**门禁 key 名以 `gates.json` 的实际字段名为准**——本文只写「两个 gate 各有一个 `mode` 字段」（§6），**不给 key 名、也不自造 key 名**，**待与 `gates.json` 对齐**；key 名未对齐前按「字段缺失 → 门禁失败」处理 |
| `adr_exists` | `docs/decisions/NNN-*.md` 存在 | 编号形态 `NNN` |
| `all_of` | 子条件全部为真 | **嵌套不超过两层** |
| `any_of` | 子条件任一为真 | **嵌套不超过两层** |

- **封闭谓词集是穷举的**：**不在集内的谓词一律门禁失败**。
- **禁止（写成即门禁失败）**：需要人工判断的措辞；依赖运行时或外部系统状态的条件；自由文本或正则匹配口径内容；读 workspace 目录或基线条目自身字段的条件；引用其它例外条目的条件。
- **`expires_at` 兜底**：带 `expires_when` 的条目**必须同时写 `expires_at` 最迟到期日**，**两者取先到者**（否则条件永不满足就成了永久例外）。
- **判定时机与失败方向**：门禁**每次检查时求值**；**谓词未知、字段缺失、类型不符、求值出错一律门禁失败（例外视为已到期）**；**到期即门禁失败**。
- **`retired` 即过期**：口径门禁**切到 `retired` 那一刻该例外即过期**，按「**过期即失败**」判失败并**要求先清理条目**；**不得在 `retired` 模式下静默忽略例外**。
- **续期**：**只能新登记一条带新 `approval_ref` 与新双签的例外**，**不得原地改到期**。
- **措辞纪律（解冻 ≠ 退役）**：`gate_mode_equals(<口径门禁>, retired)` 表达的是**退役**（`mode: retired`、冻结字段必须为空、§4 的 F1—F6 全部满足），**不是**「A / B 档整体解冻完成」——§1.6 已写明「**解冻 ≠ 退役**」，**两者不得写成同一件事**；签署记录或例外条目里把两者写成同一件事的措辞（例如产品负责人签署原文里的「冻结门禁退役（A/B 档整体解冻完成）」）**必须改写**。

**已裁决（项目经理，2026-12-27，第十五轮；安全与治理工程师复核中）：签署记录格式**

- **位置**：承载该变更/例外的 change 目录的 `approvals/` 下**正好两个文件**（产品负责人、数据架构师各一条）。**PR 描述不算记录。**
- **字段（五个必备，缺一即失败）**：`role`（**独立字段**）、`signer`（**签署人标识，独立字段**）、`conclusion`（**只有 `approved` 通过**）、`date`（**ISO 8601 日期**）、`ref`（**指向 change 目录内的 owner 裁决记录文件路径**）。**硬要求是 `role` 与 `signer` 必须是两个独立字段**——**不得只用一个合并字段承载两者**（否则「两个不同 signer」的判定会误通过）。`signer` 的取值形态（是否带角色名前缀，例如「产品负责人 / bot-6」）**由登记方与安全侧对齐**，门禁只校验 **`signer` 非空且两条记录不同**、不解析 bot 编号。记录里的其它辅助字段（如 `exception_id`、`scope`）**不计入「多出 / 缺少」判定**（「多出 / 缺少」指 `approvals/` 下的**记录文件数**）。
- **门禁判定（不得只校验文件存在）**：① `approvals/` 下**文件数正好两个**（**多出或缺少一律失败**）；② **两个 `role` 正好是产品负责人与数据架构师各一条**（**未知 `role` 一律失败**）；③ **`signer` 非空且两者不同**（**`signer` 为空或两位同一 `signer` 一律失败**）；④ **`date` 为 ISO 8601 日期**；⑤ **`conclusion` 只有 `approved` 通过**（`pending` / `rejected` / **未知取值** / **缺字段** 一律失败）；⑥ **`ref` 指向 change 目录内的 owner 裁决记录文件**（**文字引用按「引用必须可解析」不合格**；文件形式按 §3.4 机器断言第 1、2、3 条的**目录内文件形式**校验）。
- 与 §3.4 机器断言第 8 条同一口径；本轮把记录格式与判定项写全，**不放宽任何一条**。
- **本草案不代签、不代写会签记录。**

**已登记的具体条目（事实，2026-12-27 只读核实）**

| 项 | 值 |
|---|---|
| `id` | `freeze-exception-2026-12-26-sales-synonyms-xiaoshoue` |
| 类别 | **(b) 类**（owner 裁决的错误映射纠正） |
| 范围 | `agents/sales/agent.yaml` 的 `knowledge_store.synonyms.销售额` **单条删除**；**只删不改写** |
| `approval_ref` | **目录内文件形式** `openspec/changes/remove-sales-synonym-mapping/owner-decision.md`；另有显式目录字段 `approval_ref_change_dir = openspec/changes/remove-sales-synonym-mapping`（**门禁两种形式都接受**，§3.4 第 1、2、3 条） |
| 到期 | `expires_at = 2027-01-25`；登记条目另写 `expires_when = gate_mode_equals(metric_definition, retired)`（**`metric_definition` 是暂用 key 名，待与 `gates.json` 对齐**）。**与本轮裁决的冲突见下方「到期写法的两处口径」** |
| 会签状态 | 产品负责人一条 `conclusion = approved`（`ref` 指向本 change 目录的 `owner-decision.md`）；**数据架构师一条仍为 `conclusion = pending`、`signer` 为空**——**按门禁规则当前判失败**；**本草案不代签** |
| 登记位置 | 分支 `jimmylu/remove-sales-synonym-mapping` @ `6f997bc`（例外登记定稿 + `instructions:27` 另立 (b) 类例外、只登记不删除），**未合入 main**；本分支 `config/freeze/exceptions.json` **仍不存在**，§0 实现状态不变 |
| 不得覆盖 | 例外不得覆盖「冻结期不得新增含 A 档字段的 agent」；`instructions:27` 的删除**已另立一条例外** `freeze-exception-2026-12-27-sales-instructions-jine-xiaoshoue`（**只登记、未执行删除**），**不并进本条** |

**登记条目与本轮裁决的对应（2026-12-27 只读核实）**：① `ref` **已改为指向 `owner-decision.md`**（不再是文字引用），`owner-decision.md` 含 owner 裁决**逐字引用** + **Orca item 编号** + **日期**——满足 (b) 类硬条件 (a)；② 登记字段**已改为 `removed_value_sha256`**（与基线同一规范化，不写口径明文）；③ `approval_ref` 写**目录内文件形式**、另带 `approval_ref_change_dir`——**与 §3.4 的目录断言不再互斥**（§3.4 第 1、2、3 条两种形式都校验，**都不削弱**）；④ `instructions:27` **已另立一条 (b) 类例外**（只登记、未执行删除）——满足硬条件 (d)。**仍待对齐的两处**：⑤ 会签记录的 `signer` 写作「产品负责人 / bot-6」（`role` 是独立字段，但 `signer` 带角色名前缀）——`signer` 取值形态由登记方与安全侧对齐，门禁只校验非空且两条不同；⑥ **到期写法**见下条。

**到期写法的两处口径（待项目经理确认；本草案不代裁）**：本轮裁决原文是「该条目**去掉 `expires_when`、只保留 `expires_at = 2027-01-25`**」；登记条目（`6f997bc`）当前写 `expires_when = gate_mode_equals(metric_definition, retired)` **加** `expires_at = 2027-01-25` 兜底、取先到者，且**产品负责人签署原文的条件**是「`expires_when` 写『冻结门禁退役（A/B 档整体解冻完成）』、`expires_at` 兜底 2027-01-25」。**两种写法都满足本节硬要求**（`expires_when` 只能取封闭谓词集 + 必须带 `expires_at` 兜底 + 取先到者 + 每次检查求值），**本草案不代裁该条目最终采用哪一种**。**措辞纪律（不因该冲突而放松）**：签署原文的「冻结门禁退役（A/B 档整体解冻完成）」与谓词表达的**退役**（`mode: retired`、冻结字段必须为空、§4 的 F1—F6 全部满足）**不是同一件事**——§1.6「**解冻 ≠ 退役**」，**两者不得写成同一件事**；`expires_at` 先到时两者结果相同，但谓词合法性（封闭谓词集）与措辞必须分开写。

**基线侧字段与运行时写路径（第十五轮裁决）**

- **删除声明字段**：例外条目声明删除时用 **`removed_value_sha256`**（**与基线同一规范化**），**不写口径明文**（与「基线只存哈希」一致）。
- **运行时写路径**：运行时写路径（`agent.set_knowledge`、`agent.update_definition`、`agent.save`、草稿路由、`add_*` / `remove_*` 等）**若再写 `synonyms.销售额`，冻结检查必须拒绝并写审计事件**；该事件按 **INV-15** 记 **`outcome = rejected` + `error_class = state`**（**`invalid_state`**）——冻结是状态闸门，不是主体授权判定，**主体无写权限才是 `denied` + `authz`**。**`invalid_state` 落在哪个字段、INV-15 的机器形态一律以安全侧词表为准，本草案不代写、不自造取值**；INV-15 目前只在未合入的 `openspec/changes/catalog-metric-view-assets`（分支 `jimmylu/spec-catalog-metric-view` @ `f6a0fb5`）被引用，本分支与 main 上无定义，**入库后做一次引用核对**。

**引用可解析性的语义澄清（不削弱硬断言；项目经理 2026-12-27）**

- 门禁的「**引用必须可解析**」是对**检查时的仓库状态**求值：检查那一刻引用指向的目录/文件必须真实存在（§3.4 机器断言第 1、2、3 条**不变**）。
- 因此**承载删除的 PR 自带 change 目录与双签记录时，合入后引用即可解析**——`freeze-exception-2026-12-26-sales-synonyms-xiaoshoue` 的 `approval_ref = openspec/changes/remove-sales-synonym-mapping` **不需要等 `openspec/changes/catalog-metric-view-assets`（PR #24）合入**。
- **不削弱**：**`catalog-metric-view-assets` 的前置硬断言对其它引用它的情况仍然有效**（(a) 类 O13 基准题例外的 `approval_ref` 仍指向它，前置未满足即判失败，见下方前置段），**该断言不删、不放宽**。

**已裁决（项目经理，2026-12-26，第四轮）：O13 基准题改造走例外登记，不整体解冻 B 档**

| 项 | 值 |
|---|---|
| `approval_ref` | `openspec/changes/catalog-metric-view-assets` |
| 范围 | **仅 `benchmarks` 字段**，且**仅限该 change 目录内的题**；`example_sql`、`trusted_assets`、`instructions`、`knowledge_store` 一律不在范围内 |
| 到期 | **必填**，按本节到期口径：`expires_at` 必填；`expires_when` 若用**只能取封闭谓词集且必须同时带 `expires_at` 最迟到期日、两者取先到者**；**到期即门禁失败** |
| 不得覆盖 | **例外不得覆盖「冻结期不得新增含 A 档字段的 agent」**（见本节上方同条） |
| 不采用的替代方案 | **不整体解冻 B 档**——B 档与 A 档同批冻结、判据分开（§1.2），解冻按 §1.6 的四步顺序推进 |

**前置（ADR-009 决策 8，2026-12-26）**：`openspec/changes/catalog-metric-view-assets` 目录在本仓库**尚未创建**（`openspec/changes/` 目前只有 `archive`）。ADR-009 已写明「**例外登记生效前该目录必须先创建，否则门禁『引用必须可解析』的断言会失败**」。因此：

- **该例外在前置满足前必须判失败**；**不得为了让它通过而放宽存在性断言**（§3.4 机器断言第 2 条）。**本轮注明（2026-12-27）**：产品负责人的 P0 草案目录在本地分支 `jimmylu/spec-catalog-metric-view`（该分支上 `openspec/changes/catalog-metric-view-assets/` 已存在且含 `.openspec.yaml`），**需先合入 main**；**前置保留为硬断言**。**第十五轮语义澄清（不削弱）**：本前置**只对引用 `catalog-metric-view-assets` 的情况生效**（如 (a) 类 O13 例外）；引用**其它** change 目录的例外按「对检查时的仓库状态求值」判定——承载删除的 PR 自带 change 目录与双签记录时，合入后引用即可解析（见本节上方「引用可解析性的语义澄清」）。**本条断言不删、不放宽**。
- 门禁实现必须是**「正则形式 + 存在性 + 标记文件」三条硬断言**（§3.4 机器断言第 1、2、3 条），**不得只过正则**。**已裁决（安全侧，2026-12-26）**：引用目录必须存在**且含 `.openspec.yaml`**（安全侧已核对 `openspec/changes/archive/*/` 每个 change 目录都有）；**只有目录不够——空目录或半成品目录不算有效引用**。
- 正则**排除 `archive`**（§3.4 机器断言第 1 条）：`^openspec/changes/(?!archive$)[a-z0-9-]+$`；`openspec/changes/archive` **不是有效引用**，**已归档 change 不得作为新例外依据**。
- 例外登记文件 `config/freeze/exceptions.json` **在本分支不存在**；**已在分支 `jimmylu/remove-sales-synonym-mapping`（`3e50ecd` / `52edfc5` / `daea16f`，未合入 main）登记一条** `freeze-exception-2026-12-26-sales-synonyms-xiaoshoue`（见本节上方「已登记的具体条目」）。**门禁本身仍是草案、尚未实现**（无检查器读该文件），本节描述的是待实现后的行为。

### 3.9 扫描类门禁：无法解析的文件必须判失败（安全与治理工程师，2026-12-26）

**硬要求**：扫描类门禁（**冻结检查、基线比对、调用点集合**）遇到**无法解析的文件必须失败**，**不得静默跳过**——静默跳过会**漏掉整个文件**，等于该文件的全部条目/调用点都不受约束。

**解析器版本必须与 `requires-python` 一致（本轮只读核查的结论）**

- 【事实】`pyproject.toml:5` 是 `requires-python = ">=3.14"`；`.python-version` 是 `3.14`。
- 【事实】`src/genie/session/stream.py:144` 写作 `except ValueError, KeyError, TypeError:`——这是 **PEP 758**（无括号 `except`），**在 Python 3.14 合法、在 ≤3.13 是 SyntaxError**（`multiple exception types must be parenthesized`）。
- **因此用低于 3.14 的解析器会把合法文件误判为「无法解析」**。门禁实现必须用 `requires-python` 声明的最低版本（或更高）解析。
- **本轮只读核查结论（详见报告）**：`stream.py` **不是死代码**——被 `src/genie/session/loop.py:18`、`src/genie/chat/service.py:29`、`tests/test_session_stream.py:14` 导入（并经 `src/genie/cli.py:19`、`src/genie/chat/__init__.py:1` → `src/genie/api/common.py:22`、`src/genie/api/app.py:37` 传递）；**在声明的解释器下也不需要修**；pytest 通过是因为 uv 环境是 **Python 3.14.8**（`uv run --frozen pytest --collect-only -q` 收集 **557** 个测试、无错误）。

**门禁实现要求**：① 解析器版本 ≥ `requires-python`；② **解析失败判失败，不得跳过**；③ 失败信息必须能区分「**文件无法解析**」与「**条目违规**」两类。

---

## 4. 退役判据（全部满足，可机器判定）

| # | 判据 | 机器判定形态（建议） | 对应 |
|---|---|---|---|
| F1 | 身份透传切片已落地 | 后端审计读出含最终用户身份字段，且存在**非 `#[ignore]`** 的验收测试断言该字段（现状：后端无最终用户身份，`actor` 是目录身份） | ADR-007 决策 4 退役条件 0、决策 3；安全侧 C0 |
| F2 | 后端 `metric-duckdb` 只读执行面通过验收并可经 HTTP 调用 | crate 存在；对应验收测试未被 `#[ignore]`；查询路由存在 | ADR-007 退役条件 1；安全侧 C1 |
| F3 | 平台所有产品面（问数、SQL 工作区、仪表盘、数据目录、Genie Code、评测、CLI）查询都走后端合同，不再直连 DuckDB | `src/genie` 生产路径对 `backends/duckdb_backend` 的引用集合为空（可用导入图或 `rg -l` 断言），仅演示/seed 路径保留 | ADR-007 退役条件 2；安全侧 C5 |
| F4 | 平台侧不再存在指标语义实现或 SQL 生成实现 | 冻结字段条目集合为空：基线为空集且当前定义也为空。**冻结字段 = A + B + D 档，含按字段整体冻结的 `knowledge_store.joins` 与 `knowledge_store.column_values`（第三轮裁决，第五轮记为 D 档）**；C 档（`tables` / `name` / `description`）不参与该判据 | ADR-007 退役条件 3；安全侧 C6 |
| F5 | 平台不再持有查询共享令牌 | `src/`、`config/`、`deploy/` 中 `METRIC_QUERY_TOKEN` 只出现在文档里 | ADR-007 决策 3；安全侧 C0 |
| F6 | 审计统一已落地，数据访问类事件只在后端产生一次 | 平台侧无 `data.*` 事件写入点（与事件 schema 草案 §4.1 的 `authoritative` 规则一致） | 安全侧 C7 |

**退役动作**（可机器判定）：`config/freeze/gates.json` 中本门禁 `mode` 切到 `retired`，检查器由「**不得新增 / 修改 / 删除**」改为「**冻结字段必须为空**」，基线清空；再删除运行时写路径的 422 与豁免逻辑。**任一判据未满足不得退役**（与 ADR-007 决策 4(b) 的前置条件一致）。

**阶段差异（第七轮裁决，必须写清，不得读成矛盾）**：**冻结期（P0—P3）删除＝失败**（删除视同修改，拒绝并审计）；**退役阶段**的判据是「**冻结字段必须为空**」，**那时删除才是目标**——两者是不同阶段的不同规则，冻结期的删除拒绝不阻碍退役阶段把字段清空。

**解冻与退役的区别（项目经理，2026-12-26，第四轮）**：A / B 档**整体解冻**按 §1.6 的四步顺序推进，且**不得早于「评测集每题口径来源均指向已发布 metric view」**；解冻只是「不再阻断新增/修改」，**不代替退役**——退役仍要求 F1—F6 **全部满足**（`mode: retired`，冻结字段必须为空）。

---

## 5. 分阶段启用建议

| 阶段 | 内容 | 门禁行为 | 进入下一阶段的条件 |
|---|---|---|---|
| P0（本文） | 只写文档：冻结范围、基线结构、差异规则、失败信息、退役判据 | 无代码、无门禁 | 会签通过 |
| P1 观察 | 落基线与检查器，`config/freeze/gates.json` 的 `mode: "report"`（**基线、检查器与开关当前都不存在，均为待实现**） | CI 仍绿，报告输出新增/修改条目 | **已裁决（裁决 8）**：观察期**两周或 20 个 PR，取先到者**；期间**只 report 不 block** |
| P2 阻断（git 侧） | `mode: "block"` | `uv run pytest` 红；失败信息按 §3.6 | P1 稳定 |
| P3 阻断 + 运行时 | 运行时写路径 422 `METRIC_DEFINITION_FROZEN`（**新增 / 修改 / 删除 一律拒绝并审计**）；`--update-freeze-baseline` **不允许任何差异**（删除也须走评审 + 审批引用，或由 `config/freeze/exceptions.json` 覆盖）；「不得放宽」附加断言生效 | git 与运行时双阻断 | 与安全侧授权冻结门禁同批（§6） |
| P4 退役 | 判据 F1—F6 全部满足后，`mode: "retired"`，检查器改为「必须为空」 | 冻结字段必须为空 | — |

**顺序理由**：先观察再阻断，避免把过渡期内的正常 bug 修复变成阻塞；运行时阻断必须晚于 git 阻断（否则先改了线上行为却没人看得见基线 diff）。

**当前处于 P0**（本文）：**无代码、无门禁、无基线**——冻结门禁、基线 `config/freeze/metric-definitions.json`、例外登记 `config/freeze/exceptions.json`、模式开关 `config/freeze/gates.json` 在仓库内**都不存在**（见「实现状态」块）。P1 起才落基线与检查器。

**已裁决（裁决 8）**：P1 观察期判据是**两周或 20 个 PR，取先到者**，期间只 report 不 block；进入 P2 的条件即该判据到期（不再要求「连续 N 天无新增」）。

**A 与 B 在 P2 同时阻断（数据架构师裁决 4，必改）**：P1 观察期可以只 report；**进入 P2 阻断时 A 档与 B 档同时 block**——**不存在「B 档在 P2 仍按仅记录运行」的中间态**。原草案「B 档是否同批冻结未定前按仅记录运行」的写法**已删除**：B 档（`example_sql`、`trusted_assets`、`benchmarks`）与 A 档同批冻结、判据分开（§1.2 迁移义务列），tier 只决定迁移义务与审批路径，不决定是否阻断（§8.4 裁决 1）。

**`joins` 与 `column_values` 同批进入 P2 阻断（项目经理第三轮裁决 + 第五轮 D 档）**：这两个字段从 C 档升入按字段整体冻结（**默认 tier 记 D**），**P2 阻断时与 A + B 同批 block**（新增=失败、修改=失败、删除=失败，**D 档阻断口径与 A + B 完全一致**）；P1 观察期同样只 report。C 档**只剩 `tables`、`name`、`description`**，继续只记录。

---

## 6. 与安全侧授权冻结门禁同批启用的接口

**安全侧交付物（未入库，路径待入库）**的授权冻结退役草案提出「导出符号集合 / 调用位置集合 / 直连库 import / `config/users.yaml` 键集合不得增加」的机器门禁，并给出退役判据 C0—C7。两套门禁**同批启用**，共用下列接口（本文只引用其结论，**不代写、不从别处搬运**该文件）：

| 接口 | 约定 |
|---|---|
| 目录 | 共用 `config/freeze/`：`metric-definitions.json`（本门禁）、`authz-surface.json`（安全侧）、`gates.json`（模式开关） |
| 检查器入口 | 同一 pytest 会话（建议 `tests/test_freeze_gates.py` 或同目录两个测试文件），一次 `uv run pytest` 同时覆盖两类冻结；不新增 workflow |
| 模式开关 | `gates.json`：两个 gate 各有一个 `mode` 字段，取值 `report`、`block`、`retired`。**安全侧要求（2026-12-26）改为两条规则**：① 口径门禁**一旦离开观察期就不得回到 `report`**（`report` 只用于两个门禁都未阻断的观察期）；② **允许两个门禁处于不同 `mode`，不要求同一个 PR 切换**——口径 `retired`（字段必须为空）与授权 `block` 并存是**允许的**（更严） |
| 审批引用 | 共用 `approval_ref` 规则（`^ADR-\d{3}$` 或 `^openspec/changes/[a-z0-9-]+$`）与「非初始条目必须带引用」的断言 |
| 基线更新命令 | 共用 `--update-<gate>-baseline` 语义；**阶段 3 起两者都不允许任何差异**（口径侧：新增 / 修改 / 删除 一律失败，删除视同修改，第七轮裁决） |
| 失败信息模板 | 共用同一段骨架（门禁名、基线路径与 sha、条目明细、处理方式、禁止绕过提示），条目明细各自不同 |
| 退役联动 | 两者退役都依赖身份透传切片（F1/C0）；**不要求同一个 PR 切换两个 `mode`**（见模式开关第 ② 条） |

**分工边界**（避免重复断言）：安全侧管授权执行点（`src/genie/policy/` 的文件与导出、`SqlGuard`/`backend.execute` 调用位置集合、直连库 import、`config/users.yaml` 键集合）；本门禁管**口径条目集合**与**冻结字段写入入口**（§3.3 附加断言）。任何一条断言只出现在一处——**SqlGuard 调用点与 `max_rows` 的断言由授权门禁负责**（`config/freeze/authz-surface.json`，安全侧交付、未入库；**调用点 16 处**，键为「文件 + 所在符号 + 被调用者」、**不含行号**，口径用**集合相等**：增减都失败，**减少同样是失败**）。

---

## 7. 明确不做的事

1. **不解析自然语言口径是否与 SQL 一致**：`instructions` 里的「金额一律指净销售额」与 `sql_expressions` 里的 `SUM(amount - discount)` 是否语义一致、是否与后端 metric view YAML 冲突——属 ADR-007 决策 5 的冲突检测 ADR，归数据架构师。
2. **不做跨层比对**：不比较平台 knowledge store 与后端 YAML。
3. **不判断「这次修改是不是真的只修 bug」**：机器只能判定「值变了」；是否属于 bug 修复由评审判断，靠 `approval_ref` 留痕。
4. **不收紧也不放宽现有 SqlGuard 覆盖**：冻结期改校验会同时踩「不得放宽」与「不得改行为」两条；收紧属另一切片。
5. **不代替资产版本化**：`AgentDefinition` 无 version 是另一件事（见事件 schema 草案 §7.1 裁决 6：平台资产版本本轮不补齐，用 `version_source: missing` 显式标注）。
6. **不改代码、不改 workflow**：本草案只定义形态；实现属后续平台切片（`openspec/changes/`）。

**与 ADR-009 的边界（数据架构师裁决 5）**：

- **门禁不做语义判断**，但**检测从 git 内的 `agents/*/agent.yaml` 读明文**（判定当前条目集合与哈希）；**基线只用于冻结判定**，两者不混——基线不是口径权威、不是明文副本（安全侧要求：基线只存哈希）、不参与任何语义比对。
- **ADR-009（口径冲突检测）由数据架构师主笔，已落地为草案**：`docs/decisions/009-conflict-detection-and-version-negotiation.md`（分支 `jimmylu/docs-adr-009-conflict-detection` @ `61f60b6`/`092af98`，**未推送**）。范围＝**冲突检测规则 + 提示方式 + 版本协商**（含**名称映射与显示名**）；前置＝**跨层合同 v0.1 定稿**与 **metric_view 进目录**（ADR-009 决策 7）。本门禁与同批的事件 schema 草案都不做语义判断：门禁按**字段**冻结，事件层按 `metric_source` 记录口径来源（事件 schema 草案 §3.6），「谁才是口径」由 ADR-009 判。

---

## 8. 裁决与会签

§8.1、§8.4、§8.6、§8.7、§8.8、§8.9 是项目经理 2026-12-26 的裁决与落点；**§8.10 是本轮（2026-12-27）的实现说明裁决与安全侧更正**；**§8.11 是数据架构师 2026-12-27 的两项裁决与落点**；**§8.12 是项目经理 2026-12-27 第十五轮对冻结例外登记的裁决与落点（安全与治理工程师复核中）**；§8.2 是安全与治理工程师 2026-12-26 已定项；§8.5 是数据架构师 2026-12-26 的裁决与落点；§8.3 是**仍待会签**的项（**其中已裁决的部分在条目内标注并指向 §8.12**）。正文里标【待裁决】且未出现在 §8.1、§8.2、§8.4、§8.5、§8.6、§8.7、§8.8、§8.9、§8.10、§8.11、§8.12 的条目同样未定，不得当作已定。

### 8.1 已裁决（项目经理，2026-12-26）

| 裁决 | 内容 | 落点 |
|---|---|---|
| 7 | C 档字段不阻断，只记录。**原范围（`tables`/`joins`/`column_values`/`name`/`description`）已被 §8.6 裁决 1 收窄**：C 档**只剩 `tables` / `name` / `description`**；`joins` 与 `column_values` 已升入按字段整体冻结（阻断），**第五轮起默认 tier 记 D**（§8.8） | §1.2 C 档行（已收窄）与 D 档行；§3.3 差异检查表（已拆行） |
| 8 | P1 观察期：两周或 20 个 PR，取先到者；期间只 report 不 block | §5 P1 行与表下的判据段 |
| 9 | 基线更新审批人：产品负责人与数据架构师双签；`approval_ref` 必须是 ADR 编号或 openspec change 目录，不接受口头批准 | §3.4 新增的双签条目、机器断言第 1、2、3 条（**正则形式 + 存在性 + 标记文件三条硬断言**）、评审面条目、**机器断言第 8 条（会签记录判定，本轮收紧）** |
| 10 | 冻结期不得新增含 A 档字段（`sql_expressions`/`synonyms`/`instructions`）的 agent；不含 A 档的新增 agent 需产品负责人批准；~~B 档是否同批冻结由数据架构师定~~（**已被 §8.4 tier 裁决 1 取代：A + B 全部阻断；第五轮起为 A + B + D**） | §1.2 A/B 行；§3.3 新增两行（新 agent 含 A 档 = 失败；只含 B 档 = 失败，需走基线变更审批） |
| 补充 1 | 冻结期内评测不得以平台侧 `sql_expressions` 作为口径依据 | §1.4 第 1 条 |
| 补充 2 | 试点评测在 `metric-duckdb` 与身份透传落地后开始；冻结门禁不能替代试点验收 | §1.4 第 2、3 条 |

裁决 1—6 落在同批的 `docs/agent/specs/2026-12-26-cross-layer-event-schema-draft.md` §7.1。

### 8.2 已定（安全与治理工程师，2026-12-26）

| 安全要求 | 内容 | 落点 |
|---|---|---|
| 门禁 mode 两条规则 | ① 口径门禁一旦离开观察期就**不得回到 `report`**（`report` 只用于两个门禁都未阻断的观察期）；② **允许两个门禁处于不同 `mode`**，不要求同一个 PR 切换，口径 `retired`（字段必须为空）与授权 `block` 并存是允许的（更严） | §6 模式开关行、退役联动行 |
| 不重复实现 SqlGuard 断言 | 「SqlGuard 调用点不得减少」「`max_rows` 不得放大」**不重复实现**，改为引用授权门禁。**本轮基线更正**：调用点是 **16 处**（不是 12 处；12 是入口路径数）；键为「文件 + 所在符号 + 被调用者」、**不含行号**；口径用**集合相等**——**增减都失败，减少同样是失败**（减少意味着有路径不再过 guard） | §3.3 附加断言、§6 分工边界 |
| 基线只存哈希、只读、不从 workspace 加载 | 基线只存 key + `value_sha256`，不存口径明文；对服务进程只读；**不从 workspace 目录加载**（只从随代码发布的 `config/freeze/` 读） | §3.1 落点表、§3.2 段首、§3.5 |
| 失败信息只打 key 与哈希 | 失败信息不打口径原文 | §3.6 失败信息样例与段末 |
| `approval_ref` 必须可解析 | 引用文件或目录必须真实存在，不接受悬空引用；**「正则形式」+「存在性」+「标记文件」三条硬断言**（不只过正则）。**已裁决（本轮安全侧第 3 项）**：① 正则排除 archive，形式 `^openspec/changes/(?!archive$)[a-z0-9-]+$`——`openspec/changes/archive` 不是有效引用，已归档 change 不得作为新例外依据；② 存在性之外**加标记文件断言**：引用目录必须存在**且含 `.openspec.yaml`**，只有目录不够（空目录或半成品目录不算有效引用）；③ `ADR-NNN` 必须能解析到 `docs/decisions/NNN-*.md`（现状 001—007）；④ 例外到期过期即门禁失败（**到期口径已由第十五轮项目经理裁决细化**：`expires_at` 必填、`expires_when` 只能取封闭谓词集且必须同时带 `expires_at` 兜底、两者取先到者、每次检查求值且未知/缺失/报错一律失败，见 §3.8、§8.12；**本条不放宽**）。**第十五轮补充（项目经理裁定）**：`approval_ref` **可为 change 目录，或该目录内的 owner 裁决记录文件**，**两种形式都必须可解析**——目录形式：目录须存在且含 `.openspec.yaml`；目录内文件形式：**文件须存在、位于该目录内，且该目录本身也必须存在且含 `.openspec.yaml`**；正则相应放宽为两种形式（文件形式只允许该目录下的单层文件名、不得含 `..`、不得再嵌套子目录）；登记方的显式目录字段 `approval_ref_change_dir` 保留，**门禁两种都接受**；**两种形式的硬校验都不削弱** | §3.4 机器断言第 1、2、3（含显式目录字段子条）、7 条；§3.8 前置段、到期块与 (b) 类硬条件 (a)；§8.12 裁决 8 |
| 冻结例外登记 | 例外登记在 `config/freeze/exceptions.json`，带 `approval_ref` 与到期，**过期即门禁失败**，治理页可展示；**四类不允许例外**（平台新增授权执行点、放宽 fail-closed、新增直连数据库、平台新增策略语义或口径定义）。**第十五轮补充（项目经理裁决，安全侧复核中）**：**例外范围白名单两类**（(a) `benchmarks` 现行、(b) owner 裁决的错误映射纠正＝仅 `knowledge_store.synonyms` 与 `instructions` 的**单条删除**），**其它字段仍不在例外范围**；**四类不允许例外不变** | §3.1 落点表、§3.8（含新增四块）、§8.12 |
| 运行时 422 进审计 | 冻结门禁的 422 属拒绝类事件，必须进审计（事件 schema 草案 §4.3、安全要求 9） | §3.5 段末 |
| 会签记录判定（本轮收紧） | **只有 `conclusion = approved` 算通过**；`pending`、`rejected`、**缺字段**、**未知取值**、**`signer` 为空**、**两位同一 `signer`** 一律**门禁失败**（此前建议的 `{approved, rejected}` 两值集**作废**）。**第十五轮把格式与判定项写全（项目经理裁决，安全侧复核中）**：`approvals/` 下**文件数正好两个**、**两个 `role` 正好产品负责人与数据架构师各一条**、**`role` 与 `signer` 两个独立字段**（合并写法判失败）、**`signer` 非空且两者不同**、**`date` 为 ISO 8601 日期**、**`ref` 指向 change 目录内的 owner 裁决记录文件**、**PR 描述不算记录**、**不得只校验文件存在**（多出 / 缺少 / 未知 `role` / 未知取值 / 缺字段一律失败） | §3.4 机器断言第 8 条；§3.8 签署记录格式块；§8.1 裁决 9；§8.12 |

**安全侧交付物**：`config/audit/event-vocabulary.json`（引用按安全侧最新答复的 **`revision` 7**；不变式按 **INV 编号**引用、**不断言条数**）、`tests/test_audit_vocabulary.py`（本机 **9/9 通过**，含变异检查）、`config/freeze/authz-surface.json`（调用点 16 条）；`config/audit/code-mapping.md` **仍在收尾**（无码错误面按来源填 `outcome`、后端 `CONFLICT` 映射为 `conflict`、HTTP 兜底补规则），**哈希随后报**——本文按「**待安全侧交付**」写，**不写具体哈希、不写行数**。**这些文件在本分支均未入库**（本地任何分支也未找到；安全侧工作区 `sec-authz-audit`、分支 `jimmylu/sec-authz-audit`，尚未提交），本文只引用，**不代写内容、不从别处搬运**。**`code-mapping.md` 入库后须做一次引用核对：INV 编号与机器形态照抄、不改写**；在此之前本文的引用以安全侧答复文本为准。

### 8.3 仍待会签

**安全与治理工程师**

1. `approval_ref` 的**校验强度**（裁决 9 已定形式：ADR 编号或 openspec change 目录）——**其中「双签留痕是否放在 PR 描述里」已裁决（项目经理，2026-12-27，第十五轮）**：**PR 描述不算记录**，签署记录必须是承载该变更/例外的 change 目录 `approvals/` 下**正好两个文件**（`role` 与 `signer` 两个独立字段、`conclusion` 只有 `approved` 通过、`date` 为 ISO 8601 日期、`ref` 指向 change 目录内的 owner 裁决记录文件、两个不同 `signer`、**不得只校验文件存在**），见 §3.8 签署记录格式块与 §8.12 裁决 3。**剩余待定**：**是否还要求同时引用 `openspec/changes/` 条目**（校验强度其余部分）。
2. 基线只存哈希后，评审面是否需要另附可读的口径清单（例如在 PR 描述里给出 key 与原文对照）。
3. ~~例外登记的 `expires_when` 允许引用哪些可机器判定的条件。~~ → **已裁决（项目经理，2026-12-27，第十五轮；安全与治理工程师复核中）**：**`expires_when` 只能取封闭谓词集**——`path_exists` / `path_absent`（仓库根下的相对路径，**不得含 `..`、不得逃出仓库根**）、`gate_mode_equals`（某门禁在 `gates.json` 的 `mode` 等于给定值，**gate 不存在即失败**；**门禁 key 名以 `gates.json` 实际字段名为准，本文不自造 key 名、待与 `gates.json` 对齐**）、`adr_exists`（`docs/decisions/NNN-*.md` 存在）、`all_of` / `any_of`（**嵌套不超过两层**）；**禁止**需要人工判断的措辞、依赖运行时或外部系统状态的条件、自由文本或正则匹配口径内容、读 workspace 目录或基线条目自身字段的条件、引用其它例外条目的条件。**带 `expires_when` 的条目必须同时写 `expires_at` 最迟到期日、两者取先到者**；**门禁每次检查时求值**，谓词未知 / 字段缺失 / 类型不符 / 求值出错**一律门禁失败（例外视为已到期）**；**到期即门禁失败**；**口径门禁切到 `retired` 那一刻该例外即过期**、按「过期即失败」判失败并要求先清理条目，**不得在 `retired` 模式下静默忽略例外**；**续期只能新登记一条带新 `approval_ref` 与新双签的例外，不得原地改到期**。落到 §3.8（到期行、封闭谓词集块、签署记录格式块）、§3.4 机器断言第 7 条、§8.12 裁决 1。
4. ~~`approval_ref` 可解析性断言中排除 `openspec/changes/archive` 的具体形态~~ → **已裁决（安全与治理工程师，2026-12-26）**：正则形式为 **`^openspec/changes/(?!archive$)[a-z0-9-]+$`**（或等价形式）；`openspec/changes/archive` **不是有效引用**，**已归档 change 不得作为新例外依据**。同时**新增标记文件硬断言**：引用目录必须存在**且含 `.openspec.yaml`**，只有目录不够。落到 §3.4 机器断言第 1、3 条、§3.8 前置段。**第十五轮补充（项目经理裁定，安全侧复核中）**：正则**放宽为两种形式**——**目录形式**（同上）与**目录内文件形式** `^openspec/changes/(?!archive$)[a-z0-9-]+/[A-Za-z0-9._-]+$`（**单层文件名、不得含 `..`、不得再嵌套子目录**）；**两种形式都必须可解析**（文件形式：文件须存在、位于该目录内，且该目录本身也必须存在且含 `.openspec.yaml`）；**排除 `archive` 与标记文件硬断言对两种形式都成立、都不削弱**；文件形式的正则具体形态**以安全侧最终口径为准**。落到 §3.4 机器断言第 1、2、3 条、§8.12 裁决 8。

**数据架构师**

1. ~~`instructions` 按行拆条目的粒度是否合适~~ → **已裁决（§8.5 裁决 3）**：空行不成条；行内改写判为「修改」= 失败，**禁止实现成相似度阈值**；顺序单独指纹 `sequence_sha256`，顺序变化按「修改」处理。→ **第十四轮已裁决（2026-12-27）**：**`sequence_sha256` 的规范化边界**——行尾先统一再拆行（`\r\n` 与孤立 `\r` → `\n`）、条目 key 与指纹输入都必须是规范化后的行；**不可见字符与 Unicode 不做隐式规范化、检测即阻断**（按修改处理并要求人工确认）；**重复行不去重**、顺序指纹按原顺序包含重复行；**`instructions` 没有注释语法**（`#` / `//` / `--` 开头的行都是内容，**原「空行与纯注释行不成条」已改掉，只保留「空行不成条」**）；顺序指纹输入＝按原顺序的规范化行序列（不含空行），空行与行尾差异不改变指纹是有意的。**剩余待定**：**拼接分隔符**（本轮未裁）。落到 §3.2、§3.3、§8.11 裁决 1。
2. **tier 逐条判定与人工拆的判据**（第二轮 tier 裁决已定形态：字段级默认、`trusted_assets` 逐条判定默认 B 且含度量/聚合/派生口径/时间口径升 A、混合条目整条记 A + `semantic_parts` 声明、门禁不解析 SQL 不自动拆）→ **第十四轮已裁决（2026-12-27）**：**判据写成两层**（**机器初判**命中任一即候选升 A；**不算指标语义**＝纯参数占位符过滤、排序、行数限制，判据是**是否写死值**）、**混合条目整条记 A + 结构化 `semantic_parts: [{kind, locator}]`**、**门禁校验三件**（声明存在 / 双签记录存在 / `locator` 可定位，任一不满足即失败）、**默认从严**（未声明按 A 处理并报「缺声明」，不得按 B 放行）、**双签流程**（数据架构师拟声明 → 产品负责人会签 → 写入基线 `semantic_parts` 段 → 基线 diff 可见 → 门禁三件校验；声明变更与删除视同基线更新需双签；A → B 的 tier 变更同样双签且基线 diff 可见）、**判据唯一性**（回引 ADR-009 决策 1 与决策 8，门禁不另写判据文字）。**剩余待定**：**具体拆法（SELECT 列表/聚合 vs WHERE/ORDER BY/LIMIT 的可静态分离判断）仍由数据架构师负责**；`locator` 采用精确子串还是 AST 路径由实现选择。落到 §1.5、§3.2、§3.3、§3.6、§8.4 裁决 3、§8.11 裁决 2。
3. ~~与冲突检测 ADR 的边界确认~~ → **已裁决（§8.5 裁决 5）**：门禁不做语义判断，但检测从 git 内 `agents/*/agent.yaml` 读明文，基线只用于冻结判定，两者不混。~~剩余待定：ADR-009 成文~~ → **事实更正：ADR-009 已落地为草案**（`docs/decisions/009-conflict-detection-and-version-negotiation.md`，分支 `jimmylu/docs-adr-009-conflict-detection` @ `61f60b6`/`092af98`，未推送），范围＝冲突检测规则 + 提示方式 + 版本协商，含名称映射与显示名；前置＝跨层合同 v0.1 定稿与 metric_view 进目录（决策 7）。落到 §7「与 ADR-009 的边界」段。

### 8.4 已裁决（项目经理，2026-12-26，第二轮：tier 判据）

| tier 裁决 | 内容 | 落点 |
|---|---|---|
| 1 | **tier 只决定迁移义务与审批路径，不决定门禁是否阻断**：**A + B 全部阻断**（新增=失败、修改=失败、删除=失败），冻结范围不因 tier 变化而放宽。**第五轮（§8.8）新增 D 档，阻断口径与 A + B 完全一致** | §1.1 目标段末；§1.2 表头段与「阻断」列；§3.3 差异检查表前两行 |
| 2 | **字段级默认 + `trusted_assets` 逐条判定**：`sql_expressions`/`synonyms`/`instructions` 默认 A；`example_sql`/`benchmarks` 默认 B；`trusted_assets` 逐条判定、默认 B，含度量/聚合/派生口径/时间口径的条目升 A。**tier 变更视为基线变更**，需双签并在基线 diff 可见；门禁只校验 tier 声明存在且未被无声下调，不校验语义正确性 | §1.2 tier 表；§1.5；§3.2 基线示例与 tier 字段段；§3.3 tier 两行；§3.4 机器断言第 6 条（**断言扩为七条后的编号**） |
| 3 | **混合条目**：整条记 A 档 + `semantic_parts` 声明为主；**门禁不做自动拆**（第十四轮：新增的 SQL 解析只用于候选升 A 的机器初判与 `locator` 可定位性校验，不改变「不做自动拆、不判语义」的边界）；允许数据架构师在 SQL 可静态分离时人工拆并双签（SELECT 列表/聚合 vs WHERE/ORDER BY/LIMIT），拆法由他负责。**第十四轮补充**：声明改为**结构化 `semantic_parts: [{kind, locator}]`**（`kind` 闭集 `measure` / `aggregate` / `derived` / `time` / `source` / `filter`，`locator` 必须可定位）；**门禁校验三件**（声明存在 / 双签记录存在 / `locator` 可定位）任一不满足即失败；**默认从严**（未声明按 A 处理并报「缺声明」，不得按 B 放行）；**判据唯一性**回引 ADR-009 决策 1 与决策 8 | §1.5 混合条目段；§3.2 基线示例 `trusted_assets.top_customers`；§3.8 段末（tier 不能绕过例外）；§8.3 数据架构师第 2 项 |

**tier 术语以本草案为准**（**第五轮扩为四档**，见 §8.8）：A 档＝指标语义、B 档＝示例与评测资产、C 档＝只记录、**D 档＝按字段冻结、迁移义务待定**；A / B / C 三档的判据是「是否决定数字怎么算」（§1.2）。`docs/PROJECT.md` 只保留判据一句并引用本文件，**不在 PROJECT.md 展开 tier 术语、`semantic_parts` 与审批路径**（该句由数据架构师给定、由项目经理派 worker 修改，本轮不改 `docs/PROJECT.md`）。

### 8.5 已裁决（数据架构师，2026-12-26）

| 裁决 | 内容 | 落点 |
|---|---|---|
| 1 | `metric_source` 改为**五取值**（`backend_published_model` 唯一权威 / `platform_metric_expression` / `platform_context_only` / `platform_freeform_sql` / `unknown`）；`unknown` 不得与 `authoritative: true` 并存、P2 之后作为归零指标；退役后 `platform_metric_expression` 与 `platform_context_only` 必须为 0 事件、出现即告警，但**不得删枚举**（会破坏 `v0-legacy` 解析）；唯一权威 = `backend_published_model` 且 `asset.version` 齐备（至少 `revision` + `publication`），`record_failure` / `register` / `retire` 缺资产列的事件不得用于口径解释；平台任何取值都不得 `authoritative: true`。**分类冲突：冻结按字段（可机器判定），口径归属按内容（ADR-009 裁决）**；A 档理由改为「这些字段当前无任何语义校验且直接进提示词，新增或修改会改变生成 SQL 的语义；其中是否构成指标语义按内容判定（口径冲突检测 ADR-009），冻结按字段执行」；反例 `synonyms.销售额` 与 `sql_expressions.净销售额` 重复定义同一指标 | 事件 schema 草案 §2、§3.1、§3.4、新增 §3.6、§4.1、§5.2、§5.3、§7.3、§8；本文 §1.2 A 档理由段与「冻结按字段、口径归属按内容」段 |
| 2 | `asset.version` 产生方改为**后端权威**，平台恒填 `version_source: missing`、**不得自造版本**；五元组 = `metric.events` 的 `revision` / `publication` / `source_id` / `source_version` / `binding_version`（`source_id` **属版本**，修正原草案三处归类不一致）；新增第三取值 `version_source: backend_partial`（失败与生命周期事件缺资产列），否则「必填 + 禁止静默留空」无法同时满足；字段表补 `query_id` 与 `action`（没有它们 correlation 与执行无法关联）；`error_code` 举例改为后端保留 `metric.events.outcome` 的实际错误码（如 `RESOURCE_LIMIT`），`ROW_LIMIT` / `BYTE_LIMIT` 只在独立查询路径出现；`asset_ref` 明确为**轻量引用**、不得用于 L2 口径解释 | 事件 schema 草案 §2 两行、§3.1（`query_id`、`action`、`asset`、`version_source`、`metric_source`、`authoritative`、`error_code`）、§3.4 迁移记录、新增 §3.6、§4.1、§5.2 L2 行、§5.3 `asset_ref` 行 |
| 3 | `instructions` 拆条目三条规则：① **空行不成条**（**第十四轮更正**：`instructions` **没有注释语法**，`#` / `//` / `--` 开头的行都是内容，**原「空行与纯注释行不成条」已改掉**）；② 行内改写判为「修改」= 失败，**禁止实现成相似度阈值**；③ 顺序必须单独指纹（另存 `sequence_sha256`），顺序变化按「修改」处理。**第十四轮另补五条规范化边界**（行尾先统一再拆行、不可见字符与 Unicode 检测即阻断、重复行不去重、无注释语法、指纹输入＝按原顺序的规范化行序列），见 §3.2、§8.11 裁决 1 | 本文 §3.2 基线示例（`instructions.sequence_sha256`）与规范化规则第 4 条；§3.3 新增两行（顺序变化、行内改写）；§8.3 数据架构师第 1 项改为已裁决 |
| 4 | **B 档与 A 档同批冻结、判据分开**：A 档冻结不新增不修改、**迁移目标 metric view**，是否构成指标语义按内容判；B 档（`example_sql`、`trusted_assets`、`benchmarks`）**同批冻结但不迁 metric view**，`trusted_assets` 中含度量/聚合/派生口径/时间口径的部分**按 A 档**。**必改**：原「未定前按仅记录运行」不能留到 P2——P1 观察期可只 report，**P2 阻断时 A 与 B 同时 block**。**写入路径必须补全**：六个 B 档增删动作、`agent.delete`、`agent.save` 带 definition、`POST`/`PUT /api/v1/agent-definitions`、**草稿写入 `PUT /api/v1/agent-definitions/{agent_id}/draft`**（不经注册表且草稿优先于已保存定义，检查点放在 `_write` 之前覆盖不到，必须在草稿写路径同样检查）、前端编辑路径只是产品措施、门禁不能依赖、C 档与 A 档同动作写入（`KNOWLEDGE` = `synonyms`/`joins`/`sql_expressions`/`column_values`）需补全点名。例外清单必须写明：**例外不得覆盖「冻结期不得新增含 A 档字段的 agent」** | 本文 §1.2 tier 表新增「迁移义务」列；§3.5 整节重写（动作表、HTTP 路由表、草稿写路径、前端措施、C 档与 A 档同动作写入）；§3.8 例外段新增一条；§5 表下新增「A 与 B 在 P2 同时阻断」段；§8.3 数据架构师第 2 项保留（拆法仍由他负责） |
| 5 | **与 ADR-009 的边界**：本文「不做」清单接受；补一条——**门禁不做语义判断，但检测从 git 内的 `agents/*/agent.yaml` 读明文，基线只用于冻结判定，两者不混**。ADR-009 由**数据架构师主笔**（范围：冲突检测规则 + 提示方式 + 版本协商；含名称映射与显示名；前置是跨层合同 v0.1 定稿与 metric_view 进目录） | 本文 §7 新增「与 ADR-009 的边界」段；§8.3 数据架构师第 3 项改为已裁决；事件 schema 草案 §8 新增 ADR-009 条目 |
| 必改一 | 冻结门禁示例里的 `--approve-ref ADR-008` 在本仓库 `docs/decisions/` 不存在（只有 001—007），`openspec/changes/metric-freeze-exception` 也不存在（`openspec/changes/` 只有 `archive`），而 §3.4 要求引用可解析，示例本身会让门禁失败——**改用真实存在的 `ADR-007`** | 本文 §3.4 更新条目、§3.4 机器断言第 1、2、3 条（正则形式 + 存在性 + 标记文件；**`archive` 排除形态已由安全侧裁决为 `^openspec/changes/(?!archive$)[a-z0-9-]+$`**）、§3.6 失败信息样例 |
| 必改二 | 两份草案引用的 `docs/agent/security/audit-unification-draft.md` 与 `authz-freeze-retire-draft.md` **在本分支不存在**——改成「安全侧交付物（未入库）」并注明路径待入库，**不代写、不从别处搬运** | 本文第 6 行相关文档、§3.3 附加断言段首、§6 段首；事件 schema 草案第 6 行、§3.3、§8 |

**双签口径（项目经理裁定，不变）**：产品负责人 + 数据架构师双签。

### 8.6 已裁决（项目经理，2026-12-26，第三轮：`joins` / `column_values` 升入按字段冻结）

| 裁决 | 内容 | 落点 |
|---|---|---|
| 1 | `knowledge_store.joins` 与 `knowledge_store.column_values` **纳入按字段整体冻结**（不新增、不修改），从 C 档升入冻结；**A + B 同批阻断的口径不变**；`tables` / `name` / `description` **仍只记录（C 档）**。理由：原则是「按内容判定、不按字段名」——`synonyms` 可以携带口径表达式，`joins` 决定来源口径，`column_values` 可以携带过滤口径（例如「活跃用户: status in (1,2)」）；**漏掉这两个字段等于同样的内容可以换个字段写进去**。**第五轮（§8.8）起这两个字段默认 tier 记 D（按字段冻结、迁移义务待定），阻断口径与 A + B 完全一致** | §1.1 目标段末新增一条；§1.2 tier 表「按字段整体冻结」行（**第五轮改为 D 档行**）、C 档行收窄为三类；§1.2 新增「`joins` 与 `column_values` 升入按字段冻结」段（含三字段的【事实】依据）与「D 档」段；§3.2 基线示例新增两个字段条目与规范化规则；§3.3 差异检查表拆行；§3.5 动作表与「冻结字段与 C 档同动作写入」段；§4 F4；§5 表下新增段 |
| 2 | **tier 判据不变**：tier 只决定迁移义务与审批路径，**不决定是否阻断**；含**度量 / 聚合 / 派生口径 / 时间口径 / 来源口径 / 过滤口径**的条目**按内容升 A** | §1.2 「`joins` 与 `column_values` 升入按字段冻结」段的 tier 条；§3.2 tier 字段段；§3.3 新增两行的理由列 |
| 3 | ~~记录（只做记录，不改判据）~~ → **已被 §8.7 裁决 1—4 取代**：O13 基准题改造改走 `config/freeze/exceptions.json`（不整体解冻 B 档），解冻顺序与判据写入 §1.6，60 题集入库要求写入 §1.4 第 4 条 | §1.4（已改写为机制与判据）；新增 §1.6；§3.8 新增 O13 例外条目 |

**与数据架构师裁决 1 的 `platform_context_only` 分类不冲突**：字段冻结按字段（`joins` / `column_values` 整字段不新增不修改），口径归属按内容（事件层 `metric_source` 仍按内容判：纯术语 / 纯关联 / 纯取值字典 → `platform_context_only`，含来源口径或过滤口径 → `platform_metric_expression`）。门禁不问内容，事件层不问字段；`platform_context_only` 的枚举与定义不因本轮门禁变化而改动（事件 schema 草案 §3.6）。

~~**仍待确认**：`joins` / `column_values` 的**默认 tier 记 B** 的命名归属~~ → **已裁决（§8.8，项目经理第五轮，采纳选项 1）**：**新增 D 档＝按字段冻结、迁移义务待定**，`joins` 与 `column_values` **默认 D**（不再记 B）。B 档原定义「示例与评测资产」不适用于这两个字段，且 B 档退役判据「不再作为评测口径依据」对它们**不成立**；tier 只决定迁移义务与审批路径、**不决定是否阻断**（D 档阻断口径与 A + B 完全一致）。

### 8.7 已裁决（项目经理，2026-12-26，第四轮：例外登记、解冻顺序与 60 题集口径来源）

| 裁决 | 内容 | 落点 |
|---|---|---|
| 1 | **C 档收窄后的两处同步（必改）**：`joins` 与 `column_values` 升入按字段冻结后，C 档**只剩 `tables` / `name` / `description`**；**分档行与差异规则行必须同步**，否则出现「文档说冻、门禁不拦」 | §1.2 分档表 C 档行；§3.3 差异检查表（`joins`/`column_values` 新增或修改 = 失败；`tables`/`name`/`description` 仅记录）；§8.1 裁决 7 行已标注被收窄 |
| 2 | **例外登记替代整体解冻 B 档**：P0 草案 O13 的基准题改造走 `config/freeze/exceptions.json`，`approval_ref = openspec/changes/catalog-metric-view-assets`，**范围限定为 `benchmarks` 字段且仅限该 change 目录内的题**，**必须带到期时间**；**例外不得覆盖「冻结期不得新增含 A 档字段的 agent」** | §1.4 第 1 条；§3.8 新增 O13 例外条目（含「不整体解冻 B 档」与前置事实） |
| 3 | **解冻顺序与判据（任一步未完成不得进入下一步）**：① metric_view 作为一类资产进目录（P0）→ ② A 档口径条目逐条迁为 metric view → ③ 基准题 `expected_sql` 改为引用 metric view（`revision` + `publication`）→ ④ A / B 档整体解冻。**过渡期改造后的基准题必须标注「期望口径来源：平台侧（过渡期）」**；**评测不得以平台侧 `sql_expressions` 作为口径依据**。**解冻判据补一条：不得早于「评测集每题口径来源均指向已发布 metric view」** | 新增 §1.6；§1.4 第 2、3 条；§4 表下新增「解冻与退役的区别」段 |
| 4 | **60 题集入库要求**：60 题集目前不在仓库内，**既不受门禁约束也不受基线保护**；入库时**每题必须带口径来源标注**（metric view 名 + `revision`，或「过渡期平台侧口径」），**否则入库即成为第二份无版本口径权威** | §1.4 第 4 条 |

**本轮取代关系**：本节裁决 1—4 **取代**第三轮（§8.6 裁决 3）里「O13 基准题改造与 60 题评测集解冻顺序那句只做记录、不改判据」的写法——现在写成**机制与判据**。

**标注形态仍待定**：现状 `Benchmark` 只有 `question` 与 `expected_sql`（`src/genie/agents/definition.py:48-50`），无口径来源字段；标注需平台切片支持，**本轮不改代码**。标注字段落地前，「每题口径来源」类判据属**人工核对项**，不得当作已具备的机器判据（§1.4 末段、§1.6 附加判据）。

### 8.8 已裁决（项目经理，2026-12-26，第五轮：新增 D 档；第六轮追加：迁移义务分两档）

| 裁决 | 内容 | 落点 |
|---|---|---|
| 1 | **新增 D 档＝按字段冻结、迁移义务待定**；`joins` 与 `column_values` **默认 D**（不再默认记 B）。理由：B 档退役判据「不再作为评测口径依据」对这两个字段**不成立**；A 档需**按内容判定**（只有含度量/聚合/派生口径/时间口径/来源口径/过滤口径的条目才升 A）；**多一个档位的代价小于把 B 的退役判据改模糊** | §1.1 新增已裁决条；§1.2 tier 术语段（**四档**）、tier 表 D 行、「D 档」段；§1.5 `tier` 取值与 tier 变更段；§3.2 tier 字段段；§3.3 三行；§3.5 两处；§4 F4；§5 表下段；§8.4 tier 术语行；§8.6 末条（改为已裁决） |
| 2 | **D 档的阻断口径与 A + B 完全一致**（新增=失败、修改=失败、删除=失败）；**tier 只决定迁移义务与审批路径，不决定是否阻断**。**tier 上调与下调同样需双签并在基线 diff 可见** | §1.2 tier 表 D 行「阻断」列与段首；§1.5 tier 变更段；§3.3 tier 变更行（下调或上调）；§3.4 机器断言第 6 条（口径不变） |
| 3 | **D 档的迁移义务与退役判据由 ADR-009 或迁移计划写明**（与 60 题集解冻顺序同一机制）。**本草案不代写。** 按内容升 A 的条目按 A 档迁移义务（迁 metric view）。**第六轮（本节裁决 5）起 D 档内部按字段分两档迁移义务**，并按数据架构师在 ADR-009 决策 8 的最终文本引用（已落地于分支 `jimmylu/docs-adr-009-conflict-detection` @ `8138345`，未推送） | §1.2 tier 表 D 行「迁移义务」列与「D 档」段 |
| 4 | **风险说明按事实写**：`column_values` 现状类型**只接受字面值列表**，表达式形态的过滤口径**实际落在 `synonyms`**，因此「`column_values` 可携带过滤口径」目前是**预防性冻结**而非已发生的风险；**按字段冻结仍然值得，因为类型一改就会变成真口子**。**不得写成既成风险** | §1.2 「D 档」段末条 |
| 5 | **D 档的迁移义务分两档**（**与第五轮原裁决有一处偏离**）：**`joins` 保留 D 档阻断、迁移义务立即生效（与 A 档同）**；**`column_values` 保持迁移义务待定**。依据：`joins` 是**已发生的口径双写**（`agents/sales/agent.yaml:14-16` 决定来源与连接口径），且它描述的关系**后端执行面做不到**（catalog 恰好一张表 `crates/metric-doris/src/policy.rs:299-312`、消费查询拒 JOIN `crates/metric-compiler/src/query.rs:273-278`），**照现在的上下文模型会稳定生成不可执行的 SQL**；`column_values` 是**预防性冻结**（现状类型只接受字面值列表，表达式形态的过滤口径实际落在 `synonyms`）。**表达方式**：tier 术语表仍是 **A / B / C / D 四档（不新增第五档）**，差异在 D 档内部用「**迁移义务：立即 / 待定**」表达；**阻断口径 D 与 A + B 完全一致**（新增=失败、修改=失败、删除=失败），tier 只决定迁移义务与审批路径 | §1.2 tier 表 D 行「迁移义务」列；§1.2「D 档迁移义务分两档」段（含 ADR-009 决策 8 引用） |

**与前几轮分档表述的一致性**：本节**不改变** §8.4 的 tier 判据（A 档＝指标语义、B 档＝示例与评测资产、C 档＝只记录），也**不改变** §8.6 的「`joins` / `column_values` 按字段整体冻结、C 档只剩 `tables` / `name` / `description`」；只把这两个字段的**默认 tier 由 B 改为 D**、并把术语表扩为四档。**术语表（以本草案为准）**：A 档＝指标语义、B 档＝示例与评测资产、C 档＝只记录、**D 档＝按字段冻结、迁移义务待定**。**第六轮追加（裁决 5）不新增第五档**——迁移义务差异在 D 档内部用「**迁移义务：立即 / 待定**」表达（`joins` 立即、`column_values` 待定），**阻断口径不变**。`docs/PROJECT.md` 仍由项目经理派 worker 处理，**本轮不改**。

### 8.9 已裁决（项目经理，2026-12-26，第七轮：删除视同修改）

| 裁决 | 内容 | 落点 |
|---|---|---|
| 1 | **对已冻结字段的删除视同修改**：过渡期**拒绝并审计**，**不再「删除允许」**。理由：删除基准题会改动 60 题评测基线，删除可信资产会改变口径表达 | §0 第 3 行；§1.1、§1.2 各阻断表述；§3.3 差异检查表删除行；§3.6 失败信息样例；§4 退役动作；§5 P3 行；§6 基线更新命令行 |
| 2 | **差异规则改为「新增 / 修改 / 删除 一律失败」**；**前几轮所有「删除允许」的表述已统一改掉**（原写法：新增=失败、修改=失败、删除=允许；逐处清单见报告） | 全文（§0、§1.1、§1.2、§3.3、§3.4 机器断言第 5 条、§3.5、§4、§5、§6、§8.4 裁决 1、§8.8 裁决 2） |
| 3 | **三条删除动作必须进写入路径清单**：`agent.remove_example`（`src/genie/actions/agents.py:163`）、`agent.remove_trusted_asset`（`:189`）、`agent.remove_benchmark`（`:208`）——三条已在 §3.5 动作表内，本轮把「删除＝视同修改、冻结期失败并审计」写进该表；`agent.delete`（`:296`）与 `DELETE /api/v1/agent-definitions/{agent_id}`（`src/genie/api/routers/agents.py:95`）按「删除整个 agent＝删除其全部冻结条目」同样处理；`agent.discard_draft`（`:315`）删草稿**不删除已保存定义里的冻结条目**，不构成删除冻结字段，但仍必须走同一检查点 | §3.5 动作表与 HTTP 路由表 |
| 4 | **例外登记同样覆盖删除**：范围与到期要求不变；**例外仍不得覆盖「冻结期不得新增含 A 档字段的 agent」** | §3.8 新增「例外同样覆盖删除」段 |
| 5 | **阶段差异必须写清，不得读成矛盾**：**冻结期（P0—P3）删除＝失败**；**退役阶段**判据是「**冻结字段必须为空**」，**那时删除才是目标** | §3.3 删除行；§3.6 末段；§4 退役动作段；§5 P3 / P4 行 |
| 6 | **冻结拒绝必须进审计**：按安全要求 9 处理——**422 / 401 / 403 / 5xx 都要进审计**，拒绝事件**可做有界聚合或限流，但不得完全不记**；建议单列 `guard_pass_backend_rejected_total`（**已裁决采纳**，见事件 schema 草案 §7.3.1 裁决 4）。**删除被拒绝同样落审计** | §3.5 新增「冻结拒绝必须落审计」段 |

**本节不改变**：冻结范围与 tier 判据（§1.2、§8.4、§8.8）、`approval_ref` 的三条硬断言（§3.4）、基线只存哈希与只读（§3.2）、`config/freeze/exceptions.json` 的四类不允许例外（§3.8）、门禁 mode 两条规则（§6）、与安全侧授权门禁的 16 处调用点集合口径（§3.3、§6）。

### 8.10 实现说明裁决与本轮更正（2026-12-27）

| 项 | 内容 | 落点 |
|---|---|---|
| 1 | **`migration_duty` 不加 per-entry 字段，改为字段级映射**：门禁配置里放一份受控映射 `config/freeze/migration_duty_by_field`（`joins = immediate`、`column_values = pending`；A 档条目按内容升 A 后承担 A 的迁移义务），**条目本身不重复记**；映射变更需双签并进基线 diff；例外仍走 `config/freeze/exceptions.json`。理由：D 档迁移义务分两档是**按字段**的事实、不是按条目的事实；逐条记会让几十条条目重复维护同一事实，制造基线 diff 噪声与漂移。**这是实现说明、不是新判据**：tier 术语表仍是 A / B / C / D 四档、阻断口径不变 | §1.2 tier 表 D 行「迁移义务」列与「D 档迁移义务分两档」段的「机器可见性」条；§3.1 落点表新增行；§0 实现状态表新增行 |
| 2 | **会签记录判定收紧**：**只有 `conclusion = approved` 算通过**；`pending`、`rejected`、**缺字段**、**未知取值**、**`signer` 为空**、**两位同一 `signer`**，一律**门禁失败**（此前建议的 `{approved, rejected}` 两值集**作废**） | §3.4 双签条目与机器断言第 8 条（断言由七条扩为**八条**）；§8.1 裁决 9；§8.2 新增行 |
| 3 | **`openspec/changes/catalog-metric-view-assets` 前置保留为硬断言**（前置未满足即判失败，**不得为让它通过而放宽存在性断言**）；注明产品负责人的 P0 草案目录在本地分支 `jimmylu/spec-catalog-metric-view`（该分支上 `openspec/changes/catalog-metric-view-assets/` 已存在且含 `.openspec.yaml` 等 8 个文件），**需先合入 main** | §0 实现状态表；§3.4 前置段；§3.8 前置段 |
| 4 | **`code-mapping.md` 的哈希与最终内容等安全侧入库后做一次引用核对**（INV 编号与机器形态**照抄、不改写**）；本文保持「待安全侧交付」；安全侧词表引用从 `revision` 4 更新为 **`revision` 7**、**不再断言不变式条数** | §8.2 安全侧交付物段；事件 schema 草案 §3.3、§3.4、§3.5、§7.2 |
| 5 | **`guard_pass_backend_rejected_total` 已裁决采纳**（事件 schema 草案 §7.3.1 裁决 4），本文 §3.5 与 §8.9 裁决 6 的「是否采纳」表述已相应改掉 | §3.5 段末；§8.9 裁决 6 |

**本节不改变**：冻结范围与 tier 判据（§1.2、§8.4、§8.8）、`approval_ref` 的三条硬断言（§3.4 第 1—3 条）、基线只存哈希与只读（§3.2）、`config/freeze/exceptions.json` 的四类不允许例外（§3.8）、门禁 mode 两条规则（§6）、与安全侧授权门禁的 16 处调用点集合口径（§3.3、§6）、删除视同修改（§8.9）。**§8.3 的三项本轮不写**（`approval_ref` 校验强度、评审面可读清单、`expires_when` 闭集谓词加 `expires_at` 兜底上限），等项目经理转达安全侧的完整裁决。**第十五轮更正（2026-12-27）**：其中第三项（`expires_when` 封闭谓词集 + `expires_at` 兜底上限）**已由项目经理裁决**，见 §8.3 安全侧第 3 项、§3.8 与 **§8.12**；第一项里「双签留痕是否放在 PR 描述里」也已裁决（**PR 描述不算记录**），**剩余待定**：第一项其余部分（是否另引 `openspec/changes/` 条目）与第二项（评审面可读清单）。

### 8.11 已裁决（数据架构师，2026-12-27，第十四轮：`sequence_sha256` 规范化边界与 `trusted_assets` 机器初判 / `semantic_parts` 校验）

| 裁决 | 内容 | 落点 |
|---|---|---|
| 1 | **`sequence_sha256` 的规范化边界**：四条确认（去首尾空白；空行不成条；行内改写判为修改且**禁止相似度阈值**；顺序变化按修改、顺序指纹单独存）＋五条边界：① **行尾先统一再拆行**（`\r\n` 与孤立 `\r` 一律规范化为 `\n` 再拆行），条目 key 与 `sequence_sha256` 的输入都必须是**规范化后的行**；② **不可见字符与 Unicode 不做隐式规范化**（不 strip 零宽字符、不做 NFC/NFKC 折叠），改为**检测即阻断**——含非 ASCII 不可见字符（零宽空格/连接符/BOM/方向控制符等）或 Unicode 规范化后与原文不同的行，按**修改**处理并要求人工确认；③ **重复行不去重**（重复行本身是内容，去重会掩盖「删掉其中一处」这种修改），顺序指纹按原顺序包含重复行；④ **`instructions` 没有注释语法**——任何以 `#`、`//`、`--` 开头的行都是内容、不得当注释丢弃（**原「空行与纯注释行不成条」已改掉，只保留「空行不成条」**）；⑤ 顺序指纹的输入是**按原顺序的规范化行序列（不含空行）**，空行与行尾差异因此不改变指纹，这是有意的 | §3.2 基线示例与规范化规则（`instructions` 段）；§3.3 差异检查表两行 + 新增「不可见字符 / Unicode」行；§8.3 数据架构师第 1 项；§8.5 裁决 3（标注被本轮改掉的部分）；§0 第 21 行 |
| 2 | **`trusted_assets` 逐条判定与人工拆**：默认 B、命中即候选升 A（确认）。判据写成**两层**——**机器初判（门禁可做）**：对 `trusted_assets[].sql` 解析后命中任一即候选升 A（聚合函数或 `GROUP BY`；`SELECT` 项含派生表达式（非常量、非纯列引用）；时间函数或写死的时间区间字面量；`JOIN` / 多源 / 子查询来源；**字面量谓词**（写死的值，如 `status = 'paid'`））；**不算指标语义（保持 B）**：纯参数占位符过滤（`:param`）、排序、行数限制——判据是**是否写死值**（写死值参与「哪些行算进来」→ 过滤口径；占位符由调用方给 → 不是口径）。**混合条目**：整条记 A + `semantic_parts: [{kind, locator}]`（`kind` 闭集 `measure` / `aggregate` / `derived` / `time` / `source` / `filter`），`locator` 必须能在该 SQL 文本中定位（精确子串或 AST 路径）。**门禁校验三件**：**声明存在**、**双签记录存在**（`approval_ref` 指向 ADR 编号或 openspec change 目录）、**`locator` 可在该 SQL 中定位**；任一不满足即失败（**声明不可核对 ≠ 通过**）。**默认从严**：未声明 `semantic_parts` 的混合条目**按 A 处理并报「缺声明」，不得按 B 放行**。**双签流程**：数据架构师拟声明 → 产品负责人会签 → 写入基线的 `semantic_parts` 段 → 基线 diff 可见 → 门禁按三件校验；**声明变更与删除视同基线更新（双签）**；**A → B 的 tier 变更同样双签且在基线 diff 可见**。**判据唯一性**：本条门禁规则是 **ADR-009 决策 1（按内容判定）与决策 8（B 档判据）的机器实现**，草案**回引 ADR-009、不在门禁里另写一套判据文字** | §1.5（`semantic_parts` 字段行、机器校验边界、混合条目段、新增「两层判据」段）；§3.2（基线示例、tier 字段段、`semantic_parts` 取值段）；§3.3 新增三件校验行；§3.6 失败信息样例补「缺声明」；§8.3 数据架构师第 2 项；§8.4 裁决 3；§0 第 21 行 |

**本节不改变**：tier 术语表与阻断口径（§1.2、§8.4、§8.8）、`approval_ref` 的三条硬断言与第 8 条会签记录判定（§3.4）、基线只存哈希与只读（§3.2）、`config/freeze/exceptions.json` 的四类不允许例外（§3.8）、门禁 mode 两条规则（§6）、删除视同修改（§8.9）、迁移义务字段级映射（§8.10）。**不改 ADR-009 正文**（本轮核实分支 `jimmylu/docs-adr-009-conflict-detection` 最新提交为 `5ff4f9f`，仍未推送；草案按数据架构师裁决文本引用）。

**剩余待定**：顺序指纹的**拼接分隔符**（本轮裁决只定了输入＝按原顺序的规范化行序列、不含空行；分隔符形态未裁）；`locator` 采用**精确子串**还是 **AST 路径**由实现选择（两者都要求可定位，判据不变）；人工拆的具体拆法仍由数据架构师负责（§1.5）。

### 8.12 已裁决（项目经理，2026-12-27，第十五轮：冻结例外的封闭谓词集、`expires_at` 兜底、(b) 类例外、签署记录格式与引用可解析性语义）

**安全与治理工程师复核中**：本节由项目经理 2026-12-27 裁定，**安全侧复核中**；**若它要求更严（例如 (b) 类须安全侧第三签、或限定「删除后该键在仓库内零条目」），按其最终答复改写，本轮不预先放宽**。

| 裁决 | 内容 | 落点 |
|---|---|---|
| 1 | **`expires_when` 只能取封闭谓词集 + `expires_at` 兜底**：`path_exists` / `path_absent`（仓库根下的相对路径，**不得含 `..`、不得逃出仓库根**）、`gate_mode_equals`（某门禁在 `config/freeze/gates.json` 的 `mode` 等于给定值，**gate 不存在即失败**；**门禁 key 名以 `gates.json` 实际字段名为准，本文不自造 key 名、待与 `gates.json` 对齐**）、`adr_exists`（`docs/decisions/NNN-*.md` 存在）、`all_of` / `any_of`（**嵌套不超过两层**）；**禁止**需要人工判断的措辞、依赖运行时或外部系统状态的条件、自由文本或正则匹配口径内容、读 workspace 目录或基线条目自身字段的条件、引用其它例外条目的条件。**带 `expires_when` 的条目必须同时写 `expires_at` 最迟到期日、两者取先到者**（否则条件永不满足就成了永久例外）。**门禁每次检查时求值**；**谓词未知、字段缺失、类型不符、求值出错一律门禁失败（例外视为已到期）**；**到期即门禁失败**；**口径门禁切到 `retired` 那一刻该例外即过期**，按「过期即失败」判失败并**要求先清理条目**，**不得在 `retired` 模式下静默忽略例外**；**续期只能新登记一条带新 `approval_ref` 与新双签的例外，不得原地改到期** | §3.8 字段表「到期」行、§3.8「`expires_when` 封闭谓词集与 `expires_at` 兜底」块、§3.8 O13 表「到期」行；§3.4 机器断言第 7 条；§3.1 落点表；§1.4 第 1 条；§8.2「`approval_ref` 必须可解析」行；§8.3 安全侧第 3 项（**改为已裁决**）；§8.10 末段更正；§0 第 22 行 |
| 2 | **例外范围白名单两类 + (b) 类四条硬条件**：(a) `benchmarks`（现行不变）；(b) **owner 裁决的错误映射纠正**——仅 `knowledge_store.synonyms` 与 `instructions` 的**单条删除**（**不得新增、不得改写**），必须引用 owner 裁决记录 + 双签 + 到期；**其它字段仍不在例外范围**（`example_sql` / `trusted_assets` / `knowledge_store.joins` / `knowledge_store.column_values` / `sql_expressions`）。**(b) 类四条硬条件**：(a) **owner 裁决记录进 change 目录**——`owner-decision.md` **逐字引用** + **Orca item 编号** + **日期**，会签记录的 `ref` **指向该文件路径**（**文字引用按「引用必须可解析」不合格**）；(b) **「仅删除」机器判定**——每条例外声明 `(path, field, entry)`，门禁核对**变更后条目集合 = 变更前 − 声明条目**、**其余条目哈希与基线一致**、**同一变更里其它字段与其它文件无差异**、**声明条目变更后不存在**，**任一不满足即失败**；(c) **到期**（按裁决 1）；(d) **范围不变**——**`instructions:27` 的删除另立一条例外，不并进 synonyms 那条** | §3.8「例外范围白名单两类」块与「(b) 类四条硬条件」表；§3.8 O13 表（(a) 类不变）；§1.4 第 1 条；§8.2「冻结例外登记」行；§0 第 22 行 |
| 3 | **签署记录格式**：承载该变更/例外的 change 目录 `approvals/` 下**正好两个文件**（产品负责人、数据架构师各一条）；字段 **`role`（独立字段）/ `signer`（签署人标识，独立字段）/ `conclusion`（只有 `approved` 通过）/ `date`（ISO 8601 日期）/ `ref`（指向 change 目录内的 owner 裁决记录文件）**，**缺一即失败**；**`role` 与 `signer` 必须是两个独立字段**（合并成一个字符串会让「两个不同 signer」误通过，**合并写法判失败**）；**门禁判定**＝文件数正好两个、两个 `role` 正好产品负责人/数据架构师各一条、`signer` 非空且两者不同、`date` 为 ISO 8601 日期、`conclusion` 只有 `approved` 通过、`ref` 指向 change 目录内的 owner 裁决记录文件；**多出 / 缺少 / 未知 `role` / 未知取值 / 缺字段一律失败，不得只校验文件存在**；**PR 描述不算记录** | §3.8「签署记录格式」块；§3.4 机器断言第 8 条；§8.2「会签记录判定」行；§8.3 安全侧第 1 项（**双签留痕部分改为已裁决**）；§0 第 22 行 |
| 4 | **具体条目 `freeze-exception-2026-12-26-sales-synonyms-xiaoshoue`**：范围＝`agents/sales/agent.yaml` 的 `knowledge_store.synonyms.销售额` **单条删除**（(b) 类，只删不改写）；登记在分支 `jimmylu/remove-sales-synonym-mapping` @ `6f997bc`（**未合入 main**）；`approval_ref` 写**目录内文件形式** `openspec/changes/remove-sales-synonym-mapping/owner-decision.md`，另带 `approval_ref_change_dir`；**到期写法有两处口径待项目经理确认**——本轮裁决原文是「**去掉 `expires_when`、只保留 `expires_at = 2027-01-25`**」，登记条目当前写 `expires_when = gate_mode_equals(metric_definition, retired)`（**暂用 key 名**）**加** `expires_at = 2027-01-25` 兜底、取先到者，且产品负责人签署原文的条件是「`expires_when` 写『冻结门禁退役（A/B 档整体解冻完成）』、`expires_at` 兜底」；**两种写法都满足本节硬要求，本草案不代裁**。**本草案不代签、不代改已登记文件** | §3.8「已登记的具体条目」表、「登记条目与本轮裁决的对应」段与「到期写法的两处口径」段；§3.1 落点表；§0 实现状态表 |
| 5 | **引用可解析性的语义澄清（不削弱硬断言）**：门禁的「引用必须可解析」是对**检查时的仓库状态**求值；**承载删除的 PR 自带 change 目录与双签记录时，合入后引用即可解析**——**synonyms 那条不需要等 `openspec/changes/catalog-metric-view-assets`（PR #24）合入**；**`catalog-metric-view-assets` 的前置硬断言对其它引用它的情况仍然有效，不删、不放宽** | §3.8「引用可解析性的语义澄清」块；§3.8 前置段第 1 条；§3.4 前置段口径不变 |
| 8 | **`approval_ref` 两种形式都必须可解析（第十五轮补充）**：`approval_ref` **可为 change 目录，或该目录内的 owner 裁决记录文件**——**目录形式**：目录须存在且含 `.openspec.yaml`；**目录内文件形式**：**文件须存在、位于该目录内，且该目录本身也必须存在且含 `.openspec.yaml`**；正则相应放宽为两种形式（文件形式**只允许该目录下的单层文件名、不得含 `..`、不得再嵌套子目录**；具体形态以安全侧最终口径为准）；登记方的显式目录字段 **`approval_ref_change_dir` 保留**，**门禁两种都接受**（同时给出时须与 `approval_ref` 指向的目录一致，不一致即失败）；**两种形式的硬校验都不削弱**。**与 (b) 类硬条件 1 的对应关系**：(b) 类硬条件 1 要求会签记录的 `ref` 指向 change 目录内的 `owner-decision.md`——本条把「目录内文件形式」纳入 §3.4 的可解析形式，**使该硬条件与 §3.4 的目录断言不再互斥**（此前只有目录形式时，指向目录内文件的 `ref` / `approval_ref` 会被判失败），**且不削弱任何一条硬校验** | §3.4 双签条目与机器断言第 1、2、3 条（含显式目录字段子条）；§3.8 (b) 类硬条件 (a) 行、签署记录格式块；§8.2「`approval_ref` 必须可解析」行；§8.3 安全侧第 4 项；§0 第 23 行 |
| 6 | **基线侧字段与运行时写路径**：删除声明字段由 `removed_value` 改为 **`removed_value_sha256`（与基线同一规范化）**、不写口径明文；**运行时写路径若再写 `synonyms.销售额` 必须拒绝并写事件，按 INV-15 记 `rejected` + `state`（`invalid_state`）**——冻结是状态闸门、不是主体授权判定，**主体无写权限才是 `denied` + `authz`**；`invalid_state` 的字段归属与 INV-15 机器形态**以安全侧词表为准，本草案不代写、不自造取值**（INV-15 目前只在未合入的 `openspec/changes/catalog-metric-view-assets` @ `f6a0fb5` 被引用，入库后做引用核对） | §3.8「基线侧字段与运行时写路径」块；§3.5 段末；同批事件 schema 草案 §4.3 拒绝行 |
| 7 | **措辞纪律（解冻 ≠ 退役）**：`gate_mode_equals(<口径门禁>, retired)` 表达的是**退役**（`mode: retired`、冻结字段必须为空、§4 的 F1—F6 全部满足），**不是**「A / B 档整体解冻完成」——§1.6 已写明「解冻 ≠ 退役」，**两者不得写成同一件事**；把两者写成同一件事的措辞（例如产品负责人签署原文里的「冻结门禁退役（A/B 档整体解冻完成）」）**必须改写** | §3.8「`expires_when` 封闭谓词集与 `expires_at` 兜底」块的措辞纪律条；§1.6「解冻 ≠ 退役」段（口径不变） |

**本节不改变**：tier 术语表四档 A / B / C / D 与判据（§1.2、§8.4、§8.8）、阻断口径（A + B + D 全部阻断，新增 / 修改 / 删除一律失败）、**删除视同修改（§8.9）**、`approval_ref` 的三条硬断言（§3.4 第 1—3 条）与第 8 条会签记录判定、基线只存哈希与只读（§3.2）、`config/freeze/exceptions.json` 的四类不允许例外（§3.8）、**例外不得覆盖「冻结期不得新增含 A 档字段的 agent」**、门禁 mode 两条规则（§6）、与安全侧授权门禁的 16 处调用点集合口径（§3.3、§6）、迁移义务字段级映射（§8.10）。**不改 `docs/PROJECT.md`、不改 ADR 正文、不改代码、不改 workflow、不代写安全侧交付物、不代签会签记录。**

**剩余待定**：① §8.3 安全侧第 1 项剩余部分（**是否还要求同时引用 `openspec/changes/` 条目**）与第 2 项（评审面是否另附可读口径清单）；② (b) 类是否需要安全侧第三签或更严形式（**安全侧复核中**）；③ **`gates.json` 的门禁 key 名**（谓词 `gate_mode_equals` 的 key 名**待与 `gates.json` 对齐**，本文不自造；登记条目里的 `metric_definition` 是**暂用 key 名**）；④ **具体条目的到期写法二选一**（本轮裁决原文「去掉 `expires_when`、只保留 `expires_at`」 vs 登记条目与产品负责人签署条件的「`expires_when = gate_mode_equals(<口径门禁>, retired)` + `expires_at` 兜底」）——**两种都满足硬要求，待项目经理确认**；⑤ 会签记录 `signer` 的取值形态（是否带角色名前缀，登记条目写作「产品负责人 / bot-6」）由登记方与安全侧对齐，门禁只校验非空且两条不同；⑥ (b) 类硬条件 (b)③「同一变更里其它字段与其它文件无差异」的**判定范围**（登记文件本身是否计入）须在门禁落地时写明，**写明前不得放宽对 agent 定义文件的核对**；⑦ **目录内文件形式的正则具体形态**以安全侧最终口径为准；⑧ 数据架构师一条会签仍为 `pending`（**不代签**）；⑨ §8.11 剩余待定（顺序指纹拼接分隔符、`locator` 形态、人工拆拆法）不变。
