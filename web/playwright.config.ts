import { fileURLToPath } from 'node:url';
import { defineConfig, devices } from '@playwright/test';

/**
 * 端到端测试配置：用例跑在真实后端上。后端由 `tests/e2e/serve.py` 启动——
 * 规则式假模型（不调用真实模型）、临时目录里的数据，并像 `genie serve` 一样托管 `web/dist`。
 *
 * `pnpm test:e2e` 先构建前端再启动后端；后端就绪后用例才开始。
 * 用例共享同一个后端与同一份数据，所以串行执行。
 * 调试时可用 `GENIE_E2E_SKIP_BUILD=1` 跳过构建（沿用现有的 web/dist）。
 */
const repoRoot = fileURLToPath(new URL('..', import.meta.url));
const port = Number(process.env.GENIE_E2E_PORT ?? 8765);
const baseURL = `http://127.0.0.1:${port}`;
const build = process.env.GENIE_E2E_SKIP_BUILD ? '' : 'pnpm --dir web build && ';

export default defineConfig({
  testDir: './e2e',
  fullyParallel: false,
  workers: 1,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 2 : 0,
  reporter: 'list',
  use: {
    baseURL,
    trace: 'on-first-retry',
  },
  projects: [{ name: 'chromium', use: { ...devices['Desktop Chrome'] } }],
  webServer: {
    command: `${build}uv run python -m tests.e2e.serve --port ${port}`,
    cwd: repoRoot,
    // 根路径由后端返回前端页面：它通了，说明 API 与 web/dist 都已就绪。
    url: baseURL,
    // 每次运行都启动一个新的后端（新的临时数据目录）。沿用旧的后端会让上一轮留下的数据
    // 混进这一轮，所以不复用；上一轮的后端若还占着端口，Playwright 会直接报错而不是静默复用。
    reuseExistingServer: false,
    // 默认 Playwright 在结束时直接 SIGKILL 整个进程组，后端来不及删除临时数据目录。
    // 改成先发 SIGTERM，让后端正常退出并清理；超时才强杀。
    gracefulShutdown: { signal: 'SIGTERM', timeout: 10_000 },
    timeout: 180_000,
  },
});
