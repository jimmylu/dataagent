> **入库说明（2026-12-27 由协调流程添加，非原始报告内容）**
> - 入库日期：2026-12-27
> - 来源：worker `task_c8a0f72e22de` 的只读定位（临时插桩与临时用例已撤除，未提交、未推送、未开 PR）
> - 基线提交：`5412fa8`（`web/` 与 `fb243e9` 逐字节相同）
> - 关系：结案 `docs/agent/architecture/web-test-flake-report.md` §6 待查第 2、3 条（多余 DELETE 的来源、按键串扰机制）；那份报告已由 PR #29 合入 main（`b910df0`）。
> - 修复去向：PR #20（`03f9bf3`）已合入——`afterEach` 排空在途 user-event 并在有残留时失败，断言收紧为「成功 PUT 数 === 1 且 DELETE 数 === 成功 PUT 数」。
> - 已知勘误（原始报告正文保留不改）：§6 产物清单把 `expected 6 to be 1` 标在 `scratch_final2.log`；实际该断言出现在 `scratch_final.log` 与 `scratch_t1..t3.log`（`[SCRATCH] PUTs=8 DELETEs=6`），`scratch_final2.log` 为 `expected 5 to be 1`（`PUTs=7 DELETEs=5`）。
> - 原始产物：`/tmp/bot7/`（易失，未随仓库保存）；本文件末尾附探针日志摘要。

# `builder.test.tsx:458` 多出来的那一次 `DELETE /api/v1/agent-definitions/sales/draft` 定位报告

调查人：worker `task_c8a0f72e22de`（Orca session `627eaa38-0e2f-4027-9cab-8b09b5d9e539`）
调查时间：2026-12-26 19:47–20:05（Asia/Shanghai）
性质：**只读定位**。临时插桩已全部撤除，结束时 `git status --porcelain` 为空，无提交、无推送、无 PR、未动 main、未动其它分支。

基线说明（按协调人统一口径）：本次分析的目标基线是 `origin/main` = **fb243e9**。工作区所在分支 `jimmylu/fix-builder-test-extra` 的 HEAD 是 `30d3dd7`（本地 `main` 也仍停在 `30d3dd7`）。已核实 `git diff --stat 30d3dd7 origin/main -- web` **为空**，`web/` 在两个提交上逐字节相同，所以本次结论对 fb243e9 与 30d3dd7 等价。未 fetch、未更新本地 main、未推送。

---

## 0. 结论（一句话）

**是测试问题（测试间事件泄漏 / 测试隔离缺陷），不是产品缺陷。** 多出来的那次 DELETE 来自**一次多余的 `editor.save()` 调用**：上一个用例遗留的、仍在派发的 `@testing-library/user-event` 按键链把 `keyup(' ')`（或 `keypress('Enter')`）派发到了**当前用例里已聚焦的「保存」按钮**上，user-event 的行为插件据此补发了一个 `click`，于是 `agent-detail.tsx:149` 的 `onClick={editor.save}` 又跑了一整轮「保存 → PUT 定义 → DELETE 草稿」。真实浏览器里不存在「上一个页面遗留的在途按键链」，因此这个触发条件在产品使用中不可达。

---

## 1. 多出来那次 DELETE 的完整调用链（事实）

调用链（每一环都已在本次调查中实测确认，见 §3）：

```
上一个用例遗留的 user.type 按键链（未 await / 用例超时后仍在派发）
  └─ @testing-library/user-event/dist/cjs/system/keyboard.js:56,75,90
       keyboard 事件派发目标是 getActiveElementOrBody(document)
       —— 即「派发那一刻的 document.activeElement」，不是 user.type(element) 里传入的那个 element
  └─ @testing-library/user-event/dist/cjs/event/behavior/keyup.js:11-16
       keyup 事件 key === ' ' 且 target 是 <button>（isClickableInput）
       → instance.dispatchUIEvent(target, 'click')
     （同型：event/behavior/keypress.js:13-16，key === 'Enter' 且 target 是 <button> → click）
  └─ src/features/agents/agent-detail.tsx:149
       <Button size="sm" disabled={editor.isSaving} onClick={editor.save}>保存</Button>
  └─ src/features/agents/use-agent-editor.ts:384-389
       save: () => { clearServerErrors(); void handleSubmit((valid) => { save.mutate(...) })() }
  └─ src/features/agents/use-agent-editor.ts:207-220  save.mutationFn
       const result = exists ? await updateDefinition(id, definition) : await createDefinition(definition)
       await api.agentDefinitions.deleteDraft(id).catch(() => undefined)      ← 第 218 行，多出来的那次 DELETE 在这里
  └─ src/lib/api/endpoints/agent-definitions.ts:77-83  deleteDraft → client.delete(...)
  └─ src/lib/api/client.ts:70  doFetch(...)  →  src/lib/api/client.ts:54  globalThis.fetch（每次调用现取全局 fetch）
  └─ src/test/api-stub.ts:114  requests.push(request)   ← 被记进「当前用例」的 stub.requests
  └─ src/features/agents/__tests__/builder.test.tsx:458
       expect(stub.count(isDelete(DRAFT_PATH))).toBe(1)
```

关键点（事实）：`src/test/api-stub.ts:99-123` 的 `installFetch` 每次调用都新建 `requests` 数组并 `vi.stubGlobal('fetch', …)`；`src/lib/api/client.ts:53-54` 的 `doFetch` 每次请求都现取 `globalThis.fetch`。所以「上一个用例遗留的请求」与「当前用例新装的桩」之间不存在隔离：任何在当前用例期间才发起的 `fetch` 都会落进当前用例的 `requests`。本例中多出来的 DELETE 正是**在当前用例期间由一次多余的 `editor.save()` 发起**的，而不是上一个用例的请求漏过来的。

### 1.1 已排除的候选机制（事实）

报告 §3.3(b) 的三个候选里：

- **候选 1「同一用例两次点击保存的 handleSubmit 异步校验乱序」——排除。** 实测 `handleSubmit` 的 `onValid` 拿到的是 resolver 解析时的值快照：第一次保存发出的 PUT 一定带 `sales.missing`（`test-backend.ts:161-165` 的 `validateDefinition` 判 422），`save.mutationFn` 在 `updateDefinition` 抛错时**根本走不到第 218 行的 deleteDraft**。实测第一次保存的 PUT body 为 `["sales.orders","sales.customers","sales.missing"]`，返回 422，无 DELETE。
- **候选 2「前一个用例的在途 save/discard 落到本用例新装的 fetch 桩」——排除（对 `sales/draft` 这条路径）。** `deleteDraft` 在 `src/` 里只有两个调用点（`use-agent-editor.ts:218` 与 `:267`），且 `builder.test.tsx` 中第 458 行**之前**没有任何用例成功保存过 `sales`：`新建后补全定义并保存` 保存的是 `returns`（DELETE `/api/v1/agent-definitions/returns/draft`），`删除：确认后 agent 从列表消失` 发的是 `DELETE /api/v1/agent-definitions/sales`（`DEFINITION_PATH`，不匹配 `DRAFT_PATH`），`必填项为空` 被本地校验拦下不发请求。5 轮单文件全量探针日志（`/tmp/bot7/probe_run{1..5}.log`）证实：第 458 行之前唯一与 sales 相关的 DELETE 是 `DELETE /api/v1/agent-definitions/sales`，**没有** `sales/draft`。
- **候选 3「400ms 防抖 putDraft 与 save 的 busy 判定交错」——排除。** `putDraft` 只发 PUT，不发 DELETE；`use-agent-editor.ts:282-304` 的防抖 effect 在 `busy` 变 true 时会 `clearTimeout`。探针日志里该用例全程没有 `PUT .../sales/draft`。
- 另排除：React StrictMode 双调用（`src/test/utils.tsx:27-34` 的 `renderApp` 与 `src/app/providers.tsx` 都没有 `StrictMode`）；表单 submit 与 onClick 双发（`src/components/ui/button.tsx:48` 默认 `type="button"`，`definition-form.tsx` 里没有 `<form>`）；HTTP 客户端重试（`src/lib/api/client.ts:56-85` 无重试）；React Query mutation 重试（`src/test/utils.tsx:11` `mutations: { retry: false }`）；`discard`（`agent-detail.tsx:215-239` 的对话框按钮本用例没点）。

---

## 2. 判定与依据

### 2.1 事实

1. `builder.test.tsx:436-460` 这个用例只有 **两次** `user.click(保存)`（第 445、453 行）。
2. 正常（无饥饿）情况下，探针日志显示恰好 2 次 `editor.save()`、2 次 `PUT /api/v1/agent-definitions/sales`（第一次 422、第二次 200）、**1 次** `DELETE .../sales/draft`。
3. 当上一个用例留下在途 `user.type` 按键链时，同一个用例出现 **7~8 次** `editor.save()`、对应多次 200 的 PUT 与多次 DELETE（实测 5~31 次，取决于遗留按键链里有多少个空格落在「保存」按钮聚焦的窗口里）。用例自身只点两次，多出来的 `editor.save()` **全部**来自 React 的 click 事件派发栈（`dispatchDiscreteEvent` → `dispatchEventForPluginEventSystem` → `executeDispatch` → `use-agent-editor.ts:384` 的 `save`），与用例自己的 `user.click` 走的是同一条栈。
4. 多出来的 `editor.save()` 的节奏与遗留按键链的节奏一致（`userEvent.setup({ delay: 45 })` 时约每 100ms 一次，对应一个空格字符的 keydown+keyup）。
5. `builder.test.tsx` 里第 458 行之前的用例确实存在「会留下在途按键链」的条件：`知识库：增删业务词…`（第 330 行）敲入 `"tier = 'A'"`、`'SUM(amount) / COUNT(*)'`、`'饮料\n零食'`（含空格与 Enter），`可信资产：添加资产…`（第 378 行）敲入 `'SELECT * FROM sales.orders WHERE order_date >= :days'`（含多个空格），`必填项为空…`（第 410 行）最后一步 `user.type(name, '销售分析 v2')`（含一个空格）。这些用例在饥饿下会 `TestTimeoutError`（前一份报告：8/8 与 6/8 轮），超时后 vitest 不 await 该用例的 promise 链就进入下一个用例，按键链继续派发。

### 2.2 推断

- 全量并行运行时 `expected 2 to be 1` 的具体成因：**恰好有一个**遗留的空格/回车落在「保存」按钮处于聚焦且未 `disabled` 的窗口里（`agent-detail.tsx:149` 的 `disabled={editor.isSaving}` 会让 React 跳过在途期间的 onClick，所以只有在保存已完成、按钮重新可用的窗口里才会命中），触发一次额外的成功保存 → 一次额外的 `deleteDraft`。
- 落在第 452 行（取消勾选 `sales.missing`）**之前**的空格不会产生额外 DELETE（PUT 仍带 `sales.missing` → 422），但会额外发一次 PUT 并调用 `clearServerErrors()` 清掉字段错误——这正好解释了同批失败里 `必填项为空` / `aria-invalid` 那类断言读到旧值、以及前一份报告 §3.4 观察到的输入串扰（`.catergeocreynt_orders`）。两者同源。

### 2.3 判定

**测试写法 / 测试隔离问题。** 依据：多出来的那次 DELETE 的触发条件是「上一个用例遗留的在途 user-event 按键链 + 当前用例把保存按钮聚焦」，这两个条件都只存在于测试运行环境。真实使用中不存在跨页面的在途按键链，因此该 DELETE 在产品里不会凭空多出来。

产品侧**没有**因此暴露出的数据损坏：额外的保存是一次幂等的 `PUT /agent-definitions/sales`（`test-backend.ts:276` 的 `Object.assign(existing, definition)`，后端语义同理），额外的 `deleteDraft` 删的是已经被删掉的草稿，且 `use-agent-editor.ts:218` 的 `.catch(() => undefined)` 会吞掉 404。

---

## 3. 复现

### 3.1 单文件自然复现（不制造额外负载）

```sh
cd web && pnpm install --frozen-lockfile     # 一次性，产物被 .gitignore 忽略
cd web && pnpm vitest run src/features/agents/__tests__/builder.test.tsx
```

结果：**5/5 轮 27/27 通过，0 次出现额外 DELETE**（`/tmp/bot7/full_{1..5}.log`，探针 `/tmp/bot7/probe_run{1..5}.log`）。与前一份报告「单文件跑不出现」一致——单文件只有一个 worker，不产生饥饿，也就没有用例超时，也就没有遗留按键链。**自然复现概率 0/5。**

全量并行（`pnpm test`）下的历史复现概率（来自前一份报告 `/tmp/bot7/web-flake-report.md` §2.3）：**8 轮里 2 轮**（run1、run6）出现 `builder.test.tsx:458` 的 `expected 2 to be 1`。本任务按要求**没有**跑全量。

### 3.2 构造复现（确定性，用于确证机制）

临时新建 `web/src/features/agents/__tests__/zz-probe-leak.test.tsx`（**已删除**），两个用例：

- 用例 A：`userEvent.setup({ delay: 45 })`，`void user.type(描述框, 'a b c d e f g h i j k l m n o p q r s t u v')`——**不 await**，模拟「用例超时后按键链仍在派发」；
- 用例 B：`builder.test.tsx:436-460` 的原样场景（未改任何断言）。

命令与输出（`/tmp/bot7/scratch_final2.log`、`/tmp/bot7/probe_scratch_final2.log`）：

```
$ cd web && pnpm vitest run src/features/agents/__tests__/zz-probe-leak.test.tsx
 ❯ src/features/agents/__tests__/zz-probe-leak.test.tsx (2 tests | 1 failed)
   × B：表不存在场景，统计 DELETE
AssertionError: expected 6 to be 1 // Object.is equality
- 1
+ 6
 ❯ src/features/agents/__tests__/zz-probe-leak.test.tsx:65:46
```

探针日志（节选，去掉 `sending` 字段）：

```
[PROBE] #25 +2037ms test=... > B ... editor.save() CALLED        ← 用例自己的第 1 次点击
[PROBE] #28 +2448ms ... REQ PUT /api/v1/agent-definitions/sales ["sales.orders","sales.customers","sales.missing"]   ← 422
[PROBE] #29 +2494ms ... editor.save() CALLED        ← 遗留按键链补发的 click
[PROBE] #32 +2536ms ... REQ PUT /api/v1/agent-definitions/sales ["sales.orders","sales.customers","sales.missing"]   ← 422
[PROBE] #33 +2898ms ... editor.save() CALLED        ← 用例自己的第 2 次点击
[PROBE] #36 +2900ms ... REQ PUT /api/v1/agent-definitions/sales ["sales.orders","sales.customers"]                   ← 200
[PROBE] #38 +2903ms ... REQ DELETE /api/v1/agent-definitions/sales/draft     ← 正常的那 1 次
[PROBE] #43 +2554ms ... editor.save() CALLED        ← 遗留按键链补发的 click（用例只点了 2 次）
[PROBE] #46 +2967ms ... REQ PUT /api/v1/agent-definitions/sales ["sales.orders","sales.customers"]
[PROBE] #48 +2970ms ... REQ DELETE /api/v1/agent-definitions/sales/draft     ← 多出来的那次
```

`editor.save()` 的调用栈（证明是 React 的 click 派发，不是测试直接调用）：

```
at save (src/features/agents/use-agent-editor.ts:384:7)
at executeDispatch (react-dom-client.development.js:20804:9)
at dispatchEventForPluginEventSystem (react-dom-client.development.js:21008:7)
at dispatchEvent (react-dom-client.development.js:26142:11)
at dispatchDiscreteEvent (react-dom-client.development.js:26110:11)
```

`DELETE .../sales/draft` 的调用栈（证明来自 `save.mutationFn`，不是 `discard`）：

```
at Object.delete (src/lib/api/client.ts:96:39)
at Module.deleteDraft (src/lib/api/endpoints/agent-definitions.ts:82:17)
at Object.deleteDraft (src/lib/api/index.ts:349:59)
at Object.mutationFn (src/features/agents/use-agent-editor.ts:218:34)   ← 探针行号对应原始第 218 行
```

构造复现概率：**4/4 轮**都出现额外 DELETE（每轮 `editor.save()` 7~8 次、DELETE 5~6 次；把遗留按键链加长到 65 字符时 DELETE 达到 31 次）。出现次数随遗留按键链里落在「保存」按钮聚焦窗口内的空格数线性增长——这解释了全量运行里只多 1 次的观察值。

### 3.3 插桩方式（已撤除）

- `src/test/api-stub.ts`：`installFetch` 里加 `probeLog`，记录每个请求的序号、相对时间、当前用例名（`expect.getState().currentTestName`）、stub 实例号，DELETE 与 `save()`/`mutate` 额外记录调用栈；用 `appendFileSync` 写到 `/tmp/bot7/probe.log`（vitest 5 默认不把 `console.log` 打到 stdout）。
- `src/features/agents/use-agent-editor.ts`：在 `editor.save()`、`handleSubmit` 的 `onValid`、`save.mutationFn` 入口 / PUT 成功后 / `deleteDraft` 完成后、`discard` 的 `mutationFn` 与 `editor.discard()`、以及服务端同步 effect 的 `reset()` 处加 `probeLog`。
- 撤除方式：`git checkout -- web/src/test/api-stub.ts web/src/features/agents/use-agent-editor.ts`，并删除临时用例文件。

---

## 4. 修复方向建议（**不实施**）

按优先级：

1. **P0——阻断在途按键链跨用例泄漏（治本，覆盖本条与前一份报告 §3.4）**
   - 做法候选：① 在 `web/src/test/setup.ts` 的 `afterEach` 里，在 `cleanup()` 之前等待在途 promise 落定并断言无残留（vitest 没有官方的「取消在途 userEvent」API，只能做到「等待 + 断言无残留」）；② 从源头消除用例超时（配合限制并行度 + 调大 `testTimeout` + `configure({ asyncUtilTimeout })`），让按键链不会在用例结束后继续派发；③ 把 `builder.test.tsx` 里逐字输入的用例改成 `userEvent.setup({ delay: null })` 或 `fireEvent.change`，压缩每个按键的调度等待。
   - 影响面：`web/src/test/setup.ts`、`web/vite.config.ts`、`src/features/agents/__tests__/builder.test.tsx` 等逐字输入用例。
   - 是否需要 owner 批准：**需要**（改全局 setup / 门禁时间预算，影响全部 45 个测试文件）。

2. **P1——让 `builder.test.tsx:458` 的计数断言不依赖「恰好一次点击」**
   - 做法：把 `stub.count(isDelete(DRAFT_PATH))` 与 `stub.count(isPut(DEFINITION_PATH))` 一起断言（例如先断言 PUT 只有 1 次成功、DELETE 与成功 PUT 数相等），或者把断言收紧为「成功保存次数 === DELETE 次数」。这样即使再次发生按键泄漏，失败信息也会直接指向「多了一次保存」而不是「多了一次 DELETE」。
   - 影响面：仅 `builder.test.tsx` 的断言写法，不改产品代码。
   - 是否需要 owner 批准：**需要**（改测试语义；建议与 P0 一起由 web owner 拍板）。

3. **P2（可选，产品侧加固，不是因为本次缺陷）——`agent-detail.tsx:149` 的重复提交保护**
   - 事实：保存按钮只靠 `disabled={editor.isSaving}` 防重，能挡住「在途期间」的第二次激活，挡不住「上一次保存已完成、用户再点一次 / 双击 / Enter+点击」的第二次激活，此时会发出第二个 PUT 与第二个 DELETE。
   - 影响面评估（推断）：第二个 PUT 幂等；第二个 `deleteDraft` 删的是已删除的草稿，`.catch(() => undefined)`（`use-agent-editor.ts:218`）吞掉 404。**不会丢数据、不会多删掉用户后来写的新草稿**（保存期间 `busy` 为 true，防抖自动保存不会触发；`deleteDraft` 在 `onSuccess` 之前 await 完成）。因此这是可加固项，不是缺陷。
   - 做法候选：保存成功后短暂锁按钮，或在 `save()` 里对「表单与已保存内容一致」做短路（`hasUnsaved` 为 false 时不发请求）。
   - 是否需要 owner 批准：**需要**（改产品行为）。

4. **附带观察（推断，本次未验证）**：`save.mutationFn`（`use-agent-editor.ts:207-220`）在 `deleteDraft` 之前没有取消在途的 `putDraft`。若用户在自动保存请求在途时点保存，`deleteDraft` 先完成、在途的 `putDraft` 后完成，服务端会重新留下一份草稿，而 `save.onSuccess`（第 234 行）已把 `agentKeys.draft(id)` 置为 `null`——UI 认为没有草稿、服务端却有一份。**本次没有复现也没有验证这一条**，仅作为后续排查线索列出。

---

## 5. 收尾确认

- `git status --porcelain` → **空**（含 `--untracked-files=all`）。
- `git diff --stat origin/main -- web` → **空**（`web/` 与 fb243e9 逐字节相同）。
- 无提交、无推送、无 PR、未动 main、未动其它分支。
- 唯一的写操作：临时插桩（已 `git checkout` 撤除）、临时用例文件（已删除）、`web/node_modules/`（被 `.gitignore` 忽略）、`/tmp/bot7/` 下的日志与本报告。
- 探针残留检查：`rg -c 'PROBE|probeLog' web/src` → 无命中。

## 6. 产物清单（`/tmp/bot7/`）

| 文件 | 内容 |
|---|---|
| `builder-delete-report.md` | 本报告 |
| `probe_run{1..5}.log` / `full_{1..5}.log` | 单文件 5 轮（27/27 通过，0 次额外 DELETE） |
| `scratch_final2.log` / `probe_scratch_final2.log` | 构造复现（`expected 6 to be 1`）与完整探针日志 |
| `scratch2.log` | 构造复现（`expected 31 to be 1`，遗留按键链加长） |
| `scratch1.log` | 构造复现（多出的 `editor.save()` 落在取消勾选之前 → 打断第 448 行断言） |
| `probe_scratch_final.log` | 构造复现的探针日志（含 DELETE 调用栈） |

---

## 附录：探针日志摘要（入库时从 `/tmp/bot7/` 摘录，非原始报告内容）

原始日志随 `/tmp` 易失；以下为关键片段的逐字摘录，用于核对报告 §1 的机制结论与 §3 的构造复现。

### A.1 遗留按键链进入下一个用例（`impl2/probe_keys.log`，逐字）

```
B keyup key="a" target=BODY active=BODY
B keyup key=" " target=BODY active=BODY
B keyup key="b" target=BUTTON active=BUTTON
B keyup key=" " target=BODY active=BODY
B keyup key="c" target=BUTTON active=BUTTON
```

B 是下一个用例；`target=BUTTON` 即当时已聚焦的「保存」按钮。只有 `key === ' '` 或 `'Enter'` 且 target 是 button 才会被 user-event 的 behavior 插件补发 click，所以这一轮没有触发额外 DELETE（空格落在 BODY 上）——命中靠运气。

### A.2 构造复现（单文件临时用例 `zz-probe-leak.test.tsx`，已删除）

| 日志 | 关键行 | 断言失败 |
|---|---|---|
| `scratch_final.log`、`scratch_t1.log`、`scratch_t2.log`、`scratch_t3.log` | `[SCRATCH] PUTs=8 DELETEs=6` | `AssertionError: expected 6 to be 1` |
| `scratch_final2.log` | `[SCRATCH] PUTs=7 DELETEs=5` | `AssertionError: expected 5 to be 1` |
| `scratch2.log`（遗留按键链加长） | `[SCRATCH] PUTs=33 DELETEs=31` | `AssertionError: expected 31 to be 1` |

用例自身只点两次保存（报告 §2.1），多出的 `editor.save()` 全部来自遗留按键链补发的 click。

### A.3 自然复现（无插桩）

- 单文件 5 轮 `full_1.log` … `full_5.log`：均为 `Test Files  1 passed (1)` / `Tests  27 passed (27)`，0 次额外 DELETE。
- 全量并行 8 轮里该断言失败出现 2 次（`run1.log`、`run6.log`，均为 `AssertionError: expected 2 to be 1`），即 2/8。

### A.4 探针日志里的 `deleteDraft` 调用栈（`probe_run1.log` 摘录）

```
at doFetch (src/lib/api/client.ts:54:55)
at request (src/lib/api/client.ts:70:28)
at Object.delete (src/lib/api/client.ts:96:39)
at Module.deleteDraft (src/lib/api/endpoints/agent-definitions.ts:82:17)
at Object.deleteDraft (src/lib/api/index.ts:349:59)
at Object.mutationFn (src/features/agents/use-agent-editor.ts:274:35)
```

代码块是摘录，不是逐字栈：已去掉绝对路径前缀（`/Users/jimmylu/orca/workspaces/data_agent/goldeye/`）与 vitest / query 内部帧（`probeLog`、`api-stub.ts:142`、`Mock`、`Object.fn`）。

该栈来自「放弃草稿」路径的 `deleteDraft`；报告 §1 引用的保存路径在 `use-agent-editor.ts:218`（未插桩的 main 上逐行核过）。两者调用同一个 `deleteDraft`，本附录只作栈形态佐证，不改变报告结论。

**行号映射**：栈里的 `use-agent-editor.ts:274:35` 是**探针插桩后**的行号，对应未插桩 main 上的 `use-agent-editor.ts:267`（`discard.mutationFn`）。未插桩时 `:274` 是空行，读者去 main 上按 `:274` 核对会落空——报告正文第 143 行对保存路径做了同样的映射（「探针行号对应原始第 218 行」），本附录对放弃草稿路径补上这一句。

**来源用例**：该栈出自另一个用例「Agent 构建器：定义草稿 > 放弃草稿：确认后表单恢复为已保存的定义，取消则保持不变」（`probe_run1.log` 中 `editor.discard() CALLED` 与 `discard.mutationFn ENTER` 两条 PROBE 行），**不是**被解释的那条多余 DELETE 所在的用例（「表不存在：保存被拒绝…」）。
