import { type ChildProcess, spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdtemp, rm } from 'node:fs/promises';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { expect, type Locator, type Page, test } from '@playwright/test';

/**
 * 仪表盘持久化：编辑过的仪表盘在刷新页面、服务重启后与之前一致。
 *
 * 刷新用 Playwright 启动的后端；重启这一条自己起两个进程（同一份数据目录，前一个停了后一个才起），
 * 因为 Playwright 托管的 webServer 不便在用例中途停掉再起。
 */

const repoRoot = fileURLToPath(new URL('../..', import.meta.url));
const BY_REGION =
  'SELECT region, COUNT(*) AS n FROM sales.customers WHERE region = $region GROUP BY 1 ORDER BY 1';
const WIDGET = '各地区客户数';

type Saved = { method: 'POST' | 'PUT' | 'PATCH'; path: RegExp };

/** 点击并等这次修改在服务端落盘，再做下一步。 */
async function clickAndWaitForSaved(page: Page, button: Locator, saved: Saved): Promise<void> {
  await Promise.all([
    page.waitForResponse((response) => {
      const { pathname } = new URL(response.url());
      return (
        response.request().method() === saved.method && saved.path.test(pathname) && response.ok()
      );
    }),
    button.click(),
  ]);
}

/** 新建一个仪表盘并编辑到组件、布局、筛选都动过，最后应用一个筛选值。 */
async function editADashboard(page: Page, baseURL: string, title: string): Promise<void> {
  await page.goto(`${baseURL}/dashboards`);

  await page.getByRole('button', { name: '新建仪表盘' }).click();
  const created = page.getByRole('dialog', { name: '新建仪表盘' });
  await created.getByLabel('名称').fill(title);
  await clickAndWaitForSaved(page, created.getByRole('button', { name: '创建' }), {
    method: 'POST',
    path: /^\/api\/v1\/dashboards$/,
  });
  await expect(page).toHaveURL(/\/dashboards\?id=/);

  // 筛选要先定义，组件 SQL 里才能引用 $region。
  await page.getByRole('button', { name: '编辑筛选' }).click();
  const filters = page.getByRole('dialog', { name: '编辑筛选' });
  await filters.getByRole('button', { name: '添加筛选' }).click();
  await filters.getByLabel('参数名 1').fill('region');
  await filters.getByLabel('显示名 1').fill('大区');
  await filters.getByLabel('选项 1').fill('east, west');
  await clickAndWaitForSaved(page, filters.getByRole('button', { name: '保存筛选' }), {
    method: 'PUT',
    path: /^\/api\/v1\/dashboards\/[^/]+\/filters$/,
  });
  await expect(filters).toBeHidden();

  await page.getByRole('button', { name: '添加组件' }).click();
  const widget = page.getByRole('dialog', { name: '添加组件' });
  await widget.getByLabel('标题').fill(WIDGET);
  await widget.getByLabel('类型').selectOption('table');
  await widget.getByLabel('SQL').fill(BY_REGION);
  await clickAndWaitForSaved(page, widget.getByRole('button', { name: '保存组件' }), {
    method: 'POST',
    path: /^\/api\/v1\/dashboards\/[^/]+\/widgets$/,
  });
  await expect(widget).toBeHidden();

  // 布局：加宽一格、下移一格（默认是第一格 6×4）。
  await page.getByRole('button', { name: '编辑布局' }).click();
  await clickAndWaitForSaved(page, page.getByRole('button', { name: `加宽 ${WIDGET}` }), {
    method: 'PUT',
    path: /^\/api\/v1\/dashboards\/[^/]+\/layout$/,
  });
  await clickAndWaitForSaved(page, page.getByRole('button', { name: `下移 ${WIDGET}` }), {
    method: 'PUT',
    path: /^\/api\/v1\/dashboards\/[^/]+\/layout$/,
  });
  await page.getByRole('button', { name: '完成编辑' }).click();

  // 应用筛选：地址栏带上筛选值，组件按它取数。
  await Promise.all([
    page.waitForResponse(
      (response) =>
        /^\/api\/v1\/dashboards\/[^/]+\/data$/.test(new URL(response.url()).pathname) &&
        response.request().method() === 'POST' &&
        response.ok(),
    ),
    page.getByLabel('大区').selectOption('east'),
  ]);
}

/** 页面上能看到的全部内容：地址、标题、组件在栅格里的位置、筛选值与结果行。 */
async function snapshot(page: Page, title: string) {
  const widget = page.getByRole('region', { name: WIDGET });
  await expect.poll(() => widget.getByRole('cell').allTextContents()).toEqual(['east', '52']);
  return {
    url: page.url(),
    title: await page.getByRole('heading', { level: 2, name: title }).textContent(),
    placement: await widget.evaluate((element) => [
      element.style.gridColumn,
      element.style.gridRow,
    ]),
    filter: await page.getByLabel('大区').inputValue(),
    cells: await widget.getByRole('cell').allTextContents(),
  };
}

test('编辑仪表盘后刷新页面：组件、布局与筛选与刷新前一致', async ({ page }) => {
  await editADashboard(page, '', '刷新后仍在');
  const before = await snapshot(page, '刷新后仍在');
  // 布局确实动过：不是新建时的第一格 6×4。
  expect(before.placement).toEqual(['1 / span 7', '2 / span 4']);
  expect(before.filter).toBe('east');

  await page.reload();

  expect(await snapshot(page, '刷新后仍在')).toEqual(before);
});

// --- 服务重启：一个进程停了，同一份数据目录上再起一个 ---------------------------------------

interface Server {
  child: ChildProcess;
  exited: Promise<unknown>;
  log: () => string;
}

function freePort(): Promise<number> {
  return new Promise((resolve, reject) => {
    const probe = createServer();
    probe.once('error', reject);
    probe.listen(0, '127.0.0.1', () => {
      const address = probe.address();
      if (address === null || typeof address === 'string') {
        reject(new Error('没有拿到空闲端口'));
        return;
      }
      probe.close(() => resolve(address.port));
    });
  });
}

function groupAlive(pid: number): boolean {
  try {
    process.kill(-pid, 0);
    return true;
  } catch {
    return false;
  }
}

const delay = (ms: number): Promise<void> => new Promise((resolve) => setTimeout(resolve, ms));

/** 在数据目录 root 上启动后端，等它能应答根路径。 */
async function startServer(root: string, port: number): Promise<Server> {
  // 独立进程组：停止时连同 uv 与 python 一起收到信号，也能等整组退出。
  const child = spawn(
    'uv',
    ['run', 'python', '-m', 'tests.e2e.serve', '--port', String(port), '--root', root],
    { cwd: repoRoot, detached: true, stdio: ['ignore', 'pipe', 'pipe'] },
  );
  let log = '';
  child.stdout?.on('data', (chunk: Buffer) => {
    log += chunk.toString();
  });
  child.stderr?.on('data', (chunk: Buffer) => {
    log += chunk.toString();
  });
  const exited = once(child, 'exit');
  const server = { child, exited, log: () => log };
  const deadline = Date.now() + 90_000;
  while (Date.now() < deadline) {
    if (child.exitCode !== null || child.signalCode !== null) {
      throw new Error(`后端提前退出（${child.exitCode ?? child.signalCode}）：\n${log}`);
    }
    try {
      const response = await fetch(`http://127.0.0.1:${port}/`, {
        signal: AbortSignal.timeout(2000),
      });
      await response.arrayBuffer();
      if (response.ok) {
        return server;
      }
    } catch {
      // 还没起来。
    }
    await delay(250);
  }
  await stopServer(server);
  throw new Error(`后端在 90 秒内没有就绪：\n${log}`);
}

/** 正常停止后端，并等整个进程组退出（数据库文件锁随进程释放）。 */
async function stopServer(server: Server): Promise<void> {
  const pid = server.child.pid;
  if (pid === undefined) {
    return;
  }
  try {
    process.kill(-pid, 'SIGTERM');
  } catch {
    // 已经不在了。
  }
  const deadline = Date.now() + 15_000;
  while (groupAlive(pid) && Date.now() < deadline) {
    await delay(100);
  }
  if (groupAlive(pid)) {
    process.kill(-pid, 'SIGKILL');
  }
  await server.exited;
}

test.describe('仪表盘：服务重启', () => {
  let root: string;
  let port: number;
  let server: Server | undefined;

  test.beforeAll(async () => {
    test.setTimeout(120_000);
    root = await mkdtemp(join(tmpdir(), 'genie-e2e-restart-'));
    port = await freePort();
    server = await startServer(root, port);
  });

  test.afterAll(async () => {
    if (server) {
      await stopServer(server);
    }
    await rm(root, { recursive: true, force: true });
  });

  test('重启服务后打开该仪表盘：内容与重启前一致', async ({ page }) => {
    test.setTimeout(120_000);
    const baseURL = `http://127.0.0.1:${port}`;
    await editADashboard(page, baseURL, '重启后仍在');
    const before = await snapshot(page, '重启后仍在');

    if (!server) {
      throw new Error('后端没有启动');
    }
    await stopServer(server);
    server = await startServer(root, port);

    await page.reload();

    expect(await snapshot(page, '重启后仍在')).toEqual(before);
  });
});
