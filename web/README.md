# Genie Web

Genie 数据+AI 平台的 Web 前端：React 单页应用，由 `genie serve`（FastAPI）托管，接口走 `/api/v1`。

六个产品面——问数、SQL 工作区、仪表盘、数据目录、Agent 构建器、治理——都能人工操作，也都能交给
Genie Code 操作：面板从任意页面打开，关联当前页面，调用与界面按钮相同的动作，页面随之更新。

## 环境

- Node 22
- pnpm 9

## 命令

```bash
pnpm install        # 安装依赖
pnpm dev            # 开发服务器（http://localhost:5173），/api 代理到后端
pnpm build          # 类型检查 + 生产构建，产物在 web/dist
pnpm preview        # 本地预览 web/dist
pnpm test           # 单元测试（Vitest + Testing Library）
pnpm test:watch     # 监听模式
pnpm lint           # Biome 检查（规范 + 格式）
pnpm format         # Biome 格式化
pnpm test:e2e       # 端到端（Playwright）：先 pnpm build，再启动后端；首次需要 pnpm exec playwright install chromium
```

## 开发代理与构建产物

- `pnpm dev` 把 `/api` 代理到 `http://127.0.0.1:8000`（`genie serve`）。后端不在这个地址时用
  `GENIE_API_TARGET=http://127.0.0.1:9000 pnpm dev` 覆盖。SSE 走同一个代理，流式不经缓冲。
- 接口基路径默认 `/api/v1`，可用 `VITE_API_BASE_URL` 覆盖。
- `pnpm build` 的产物固定为 `web/dist`，资源用根路径（`/assets/...`），由 `genie serve` 直接托管并做单页应用回退。
- `pnpm preview` 同样会把 `/api` 代理到后端。

## 技术选型

| 关注点     | 选型                                                                 |
| ---------- | -------------------------------------------------------------------- |
| 构建与语言 | Vite 8 + React 19 + TypeScript（strict）                             |
| 路由       | TanStack Router：URL 即页面状态（`?session=`、`?id=`、`?table=` 等） |
| 服务端状态 | TanStack Query：缓存与失效，Genie Code 改动资源后按资源键失效        |
| 界面状态   | Zustand：当前身份、面板开关等少量全局状态                            |
| 样式与组件 | Tailwind CSS v4 + shadcn/ui（Radix）                                 |
| 图表与表格 | Recharts；TanStack Table                                             |
| SQL 编辑   | CodeMirror 6（`@uiw/react-codemirror` + `@codemirror/lang-sql`）     |
| Markdown   | react-markdown + remark-gfm                                          |
| 测试       | Vitest + Testing Library；Playwright 跑关键路径                      |
| 规范       | Biome                                                                |

表单（Agent 构建器、治理）用 React 状态加自定义 hook 管理，没有引入 React Hook Form 与 Zod：
字段级校验错误由后端返回（422 的 `details`），前端按字段显示。

## 目录结构

```text
web/
├── e2e/                 Playwright 用例：三条关键路径 + 一条壳的 smoke
├── src/
│   ├── app/             路由树、providers、应用壳、查询 hooks
│   │   ├── shell/       侧边导航、顶部栏、面包屑、身份切换器、命令面板
│   │   ├── state/       Zustand：当前身份、界面状态（面板开关等）
│   │   ├── router.tsx   六个产品面的路由与查询参数校验
│   │   ├── api.ts       带身份的 API 客户端实例
│   │   ├── queries.ts   TanStack Query 的查询键与 hooks
│   │   ├── async-boundary.tsx  加载 / 错误 / 空状态的组合
│   │   └── sse.ts       带身份的 SSE 流
│   ├── pages/           六个产品面的页面
│   ├── features/        领域组件与 hooks
│   │   ├── chat/        会话、消息区、结果表格与图表、加入仪表盘、追问
│   │   ├── sql/         编辑器与补全、运行、结果、历史、保存的查询、草稿
│   │   ├── dashboards/  列表、组件渲染、布局编辑、筛选、刷新
│   │   ├── catalog/     表列表与检索、表详情、样例行、推荐问题
│   │   ├── agents/      定义列表与配置表单、草稿、评测、试用
│   │   ├── governance/  策略编辑、效果预览、审计日志
│   │   └── code/        Genie Code 面板、页面上下文、步骤、资源失效
│   ├── components/
│   │   ├── ui/          基础组件（按钮、输入框、卡片、表格、对话框、命令面板等）
│   │   ├── feedback/    加载占位、错误与重试、空状态
│   │   └── data/        数据表格
│   ├── lib/
│   │   ├── api/         API 客户端、错误体解析、按资源拆分的接口函数与类型
│   │   ├── sse/         类型化 SSE 客户端
│   │   ├── theme.ts     设计 token
│   │   ├── hotkeys.ts   全局快捷键
│   │   └── format.ts    数字与时间格式化
│   ├── styles/          Tailwind 入口与 token 到语义类的映射
│   └── test/            测试工具（renderApp、网络桩、fixtures、setup）
├── biome.json
├── playwright.config.ts
├── tsconfig.json
└── vite.config.ts        Vite 与 Vitest 配置
```

## 页面与 Genie Code

- 页面用 `usePageContext` 登记自己的上下文：页面标识、标题、选中的对象与内容摘要。面板发消息时带上它。
- 面板收到 `state_changed` 事件后，按资源类型让对应查询失效（`features/code/invalidation.ts`），页面自己重新拉取。
- 面板收到完成的步骤后交给页面（`features/code/step-results.ts`）：页面从 `step.result` 里取动作返回的数据，
  例如 SQL 工作区把 `sql.generate` 生成的 SQL 放进编辑器。

## 设计 token 与主题

深色是唯一主题。token 的唯一来源是 `src/lib/theme.ts`：应用启动时 `applyTheme()` 把它们写成 `:root` 上的
CSS 变量，`src/styles/index.css` 再把 Tailwind 的语义类映射到这些变量。组件里只写语义类
（`bg-background`、`border-border`、`text-muted-foreground`、`font-mono`、`h-control`、`h-row`），不写死颜色；
有一条测试会扫描组件与页面源码，确保没有硬编码颜色。数值列用 `numeric` 单元格：右对齐、等宽字体、`tabular-nums`。

## API 客户端

- 所有请求带 `X-User-Id`（当前身份，默认 `alice`，演示身份有 alice / bob / carol / dave）。
- 错误体统一为 `{"error": {"code", "message", "details"}}`，解析成 `ApiError`；401 是身份无效，403 是无权，
  422 的 `details` 是字段级错误。
- 切换身份后 `IdentitySync` 会 `resetQueries()`：取消在途请求、清空缓存并按新身份重新拉取，不残留上一身份的数据。
- 接口函数按资源拆分在 `src/lib/api/endpoints/`，类型在 `src/lib/api/types.ts`，与后端的资源接口一一对应。

## 类型化 SSE 客户端

`src/lib/sse/client.ts`（原生 `fetch` + `ReadableStream`，不依赖 Vercel AI SDK）：

- 按事件名解析 JSON；事件序号优先取 `data.seq`，其次取 `id:` 行；序号跳号时回调 `onSeqGap`。
- 心跳：注释行（`: ...`）与 `event: heartbeat` 只算心跳、不产生事件；超过 `heartbeatTimeoutMs`（默认 30 秒）
  没有收到任何数据就判定连接断开。
- 断开：连接失败或流中途出错抛 `SseError('disconnected')`；流在没有 `done` 事件时结束抛 `SseError('incomplete')`。
  断线不自动续写，由调用方提示重试。
- 取消：`cancel()` 或调用方的 `AbortSignal` 中止后，迭代正常结束、不抛错。
- 非 2xx 响应按统一错误体抛 `ApiError`。

```ts
import { isSseEvent } from '@/lib/sse';
import { openGenieStream } from '@/app/sse';

const stream = openGenieStream(`/chat/sessions/${sessionId}/messages`, {
  method: 'POST',
  body: { question: '上个月销售额' },
});

for await (const event of stream.events) {
  if (isSseEvent(event, 'text')) {
    console.log(event.data.text, event.seq);
  }
  if (event.event === 'done') {
    break; // done 之后迭代也会自动结束
  }
}

// 用户点停止：
stream.cancel();
```

## 测试

**单元测试与组件测试**（`src/**/__tests__/*.test.ts(x)`，共 384 条）：

- 只在网络层打桩：`src/test/api-stub.ts` 的 `installFetch` 替换 `fetch`；`workspace-backend.ts`、`chat-backend.ts`、
  `code-backend.ts` 是按后端契约写的内存实现，各 feature 目录里的 `test-backend.ts` 在它们之上补上该页面需要的行为。
  页面、hooks 与状态逻辑跑的是真实代码。
- `src/test/utils.tsx` 的 `renderApp()` 用内存历史渲染整个应用壳；`src/test/match-media.ts` 控制视口宽度。
- 约定：先写失败的测试，再写实现；每条任务结束都跑 `pnpm test` 与 `pnpm build`。

**端到端**（`e2e/`，4 条）跑在真实后端上：

- 后端由 `tests/e2e/serve.py` 启动：规则式假模型（`tests/e2e/model.py`，不调用真实模型、不需要 API Key）、
  临时目录里的数据（库、agent 定义、策略、工作区），并像 `genie serve` 一样托管 `web/dist`。
- 用例共享同一个后端与同一份数据，所以串行执行；每次运行都启动新的后端，不复用旧的。
- `pnpm test:e2e` 先构建前端再启动后端。调试时可用 `GENIE_E2E_SKIP_BUILD=1` 跳过构建（沿用现有的 `web/dist`），
  `GENIE_E2E_PORT` 换端口。
- 三条关键路径：问数后把结果加入新建的仪表盘；在仪表盘页用 Genie Code 生成组件；在 Agent 构建页用 Genie Code 对话式生成定义。

## 快捷键

| 快捷键          | 作用                                                            |
| --------------- | --------------------------------------------------------------- |
| `⌘K` / `Ctrl+K` | 命令面板：搜索产品面与对象（表、查询、仪表盘、agent），回车跳转 |
| `⌘J` / `Ctrl+J` | 开关右侧 Genie Code 面板                                        |

## 已知限制

- 身份是演示级的：请求头 `X-User-Id` 加本地清单，真实认证不在 MVP 范围。
- 治理页面标注为演示级：任何用户都可编辑策略。
- Genie Code 的对话按用户保存、跨页面延续；它只能通过已登记的动作操作页面。
- 只适配桌面宽度。
- 端到端用规则式假模型，真实模型下的表现由人工验收（见根 README 与 OpenSpec 变更）。
