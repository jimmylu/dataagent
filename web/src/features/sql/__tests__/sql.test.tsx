import '@/features/sql/test-env';

import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { useIdentityStore } from '@/app/state/identity';
import type { CodeStep } from '@/lib/api';
import { formatDateTime } from '@/lib/format';
import { errorResponse, jsonResponse } from '@/test/api-stub';
import { codeStep } from '@/test/chat-fixtures';
import { codeBackend } from '@/test/code-backend';
import { renderApp } from '@/test/utils';
import { sqlBackend } from '../test-backend';

const BY_REGION = 'SELECT region, COUNT(*) AS orders FROM sales.orders GROUP BY 1';

function editor(): Promise<HTMLElement> {
  return screen.findByRole('textbox', { name: 'SQL 编辑器' });
}

function editorBox(): HTMLElement {
  return screen.getByRole('textbox', { name: 'SQL 编辑器' });
}

function resultRegion(): HTMLElement {
  return screen.getByRole('region', { name: '查询结果' });
}

function savedRegion(): HTMLElement {
  return screen.getByRole('region', { name: '已保存的查询' });
}

function historyRegion(): HTMLElement {
  return screen.getByRole('region', { name: '执行历史' });
}

function runButton(): HTMLElement {
  return screen.getByRole('button', { name: '运行' });
}

/** 点进编辑器后逐字输入。 */
async function typeSql(user: ReturnType<typeof userEvent.setup>, sql: string): Promise<void> {
  const box = await editor();
  await user.click(box);
  await user.keyboard(sql);
}

/** 选中编辑器里的全部内容后替换。 */
async function replaceSql(user: ReturnType<typeof userEvent.setup>, sql: string): Promise<void> {
  const box = await editor();
  await user.click(box);
  await user.keyboard('{Control>}a{/Control}');
  await user.keyboard(sql);
}

function completionOptions(): string[] {
  return [...document.querySelectorAll('.cm-tooltip-autocomplete [role="option"]')].map(
    (option) => option.textContent ?? '',
  );
}

function columnValues(table: HTMLElement, index: number): string[] {
  return within(table)
    .getAllByRole('row')
    .slice(1)
    .map((row) => within(row).getAllByRole('cell')[index]?.textContent ?? '');
}

beforeEach(() => {
  useIdentityStore.setState({ userId: 'alice' });
  window.sessionStorage.clear();
});

describe('SQL 工作区：编辑器', () => {
  it('编写 SQL：按 SQL 语法高亮显示', async () => {
    const user = userEvent.setup();
    sqlBackend();
    renderApp({ initialEntries: ['/sql'] });

    const box = await editor();
    await user.click(box);
    await user.keyboard('SELECT 1');

    expect(box).toHaveAttribute('data-language', 'sql');
    expect(box).toHaveTextContent('SELECT 1');
    // 关键字被高亮成独立的标记。
    expect(box.querySelector('.cm-line span')?.textContent).toBe('SELECT');
  });

  it('补全表名：输入表名的一部分，列出当前身份可访问的匹配表', async () => {
    const user = userEvent.setup();
    const backend = sqlBackend();
    renderApp({ initialEntries: ['/sql'] });
    await editor();
    await waitFor(() =>
      expect(backend.stub.count((request) => request.path === '/api/v1/catalog/completion')).toBe(
        1,
      ),
    );

    await typeSql(user, 'SELECT * FROM ord');

    await waitFor(() => expect(completionOptions()).toContain('sales.orders'));
    expect(completionOptions()).not.toContain('sales.customers');
  });

  it('补全列名：输入"表名."之后的内容，列出该表的列', async () => {
    const user = userEvent.setup();
    const backend = sqlBackend();
    renderApp({ initialEntries: ['/sql'] });
    await editor();
    await waitFor(() =>
      expect(backend.stub.count((request) => request.path === '/api/v1/catalog/completion')).toBe(
        1,
      ),
    );

    await typeSql(user, 'SELECT * FROM sales.customers.');

    await waitFor(() => expect(completionOptions().sort()).toEqual(['id', 'name', 'phone']));
  });
});

describe('SQL 工作区：执行查询', () => {
  it('首次进入：结果区域显示引导说明，包括运行按钮与快捷键', async () => {
    sqlBackend();
    renderApp({ initialEntries: ['/sql'] });
    await editor();

    const region = resultRegion();
    expect(within(region).getByText('尚未运行查询')).toBeInTheDocument();
    expect(within(region).getByRole('button', { name: '运行查询' })).toBeInTheDocument();
    expect(region).toHaveTextContent('⌘/Ctrl + Enter');
  });

  it('执行成功：显示列名、结果行、行数与耗时', async () => {
    const user = userEvent.setup();
    const backend = sqlBackend();
    renderApp({ initialEntries: ['/sql'] });

    await typeSql(user, BY_REGION);
    await user.click(runButton());

    const region = resultRegion();
    await within(region).findByRole('cell', { name: 'east' });
    const table = within(region).getByRole('table');
    expect(within(table).getByRole('columnheader', { name: 'region' })).toBeInTheDocument();
    expect(within(table).getByRole('columnheader', { name: 'orders' })).toBeInTheDocument();
    expect(within(table).getByRole('cell', { name: 'east' })).toBeInTheDocument();
    expect(within(table).getByRole('cell', { name: 'west' })).toBeInTheDocument();
    expect(region).toHaveTextContent('共 2 行');
    expect(region).toHaveTextContent('耗时 3 ms');
    expect(
      backend.stub.find((request) => request.path === '/api/v1/queries/execute')?.body,
    ).toEqual({ sql: BY_REGION });
  });

  it('用快捷键运行：⌘/Ctrl + Enter 执行编辑器中的查询', async () => {
    const user = userEvent.setup();
    sqlBackend();
    renderApp({ initialEntries: ['/sql'] });

    await typeSql(user, BY_REGION);
    await user.keyboard('{Control>}{Enter}{/Control}');

    expect(await within(resultRegion()).findByRole('cell', { name: 'east' })).toBeInTheDocument();
  });

  it('运行中：按钮显示进行中，重复运行被忽略', async () => {
    const user = userEvent.setup();
    let release: () => void = () => {};
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    const backend = sqlBackend({
      execute: async () => {
        await gate;
        return undefined;
      },
    });
    renderApp({ initialEntries: ['/sql'] });

    await typeSql(user, BY_REGION);
    await user.click(runButton());

    const running = await screen.findByRole('button', { name: '运行中…' });
    expect(running).toBeDisabled();
    await user.keyboard('{Control>}{Enter}{/Control}');
    await user.click(running);
    expect(backend.stub.count((request) => request.path === '/api/v1/queries/execute')).toBe(1);

    await act(async () => {
      release();
    });
    expect(await within(resultRegion()).findByRole('cell', { name: 'east' })).toBeInTheDocument();
  });

  it('拒绝非只读或多条语句：说明原因，不执行任何语句，不显示结果', async () => {
    const user = userEvent.setup();
    sqlBackend({
      execute: (sql) =>
        /DELETE|;/i.test(sql)
          ? errorResponse(422, 'QUERY_REJECTED', '只允许单条只读查询')
          : undefined,
    });
    renderApp({ initialEntries: ['/sql'] });

    await typeSql(user, 'DELETE FROM sales.orders');
    await user.click(runButton());
    let alert = await within(resultRegion()).findByRole('alert');
    expect(alert).toHaveTextContent('查询被拒绝');
    expect(alert).toHaveTextContent('只允许单条只读查询');
    expect(within(resultRegion()).queryByRole('table')).not.toBeInTheDocument();

    await replaceSql(user, 'SELECT 1; SELECT 2');
    await user.click(runButton());
    alert = await within(resultRegion()).findByRole('alert');
    expect(alert).toHaveTextContent('只允许单条只读查询');
    expect(within(resultRegion()).queryByRole('table')).not.toBeInTheDocument();
  });

  it('拒绝无权表：说明该表不可用', async () => {
    const user = userEvent.setup();
    sqlBackend({
      execute: (sql) =>
        sql.includes('hr.salaries')
          ? errorResponse(403, 'FORBIDDEN', '无权访问表 hr.salaries')
          : undefined,
    });
    renderApp({ initialEntries: ['/sql'] });

    await typeSql(user, 'SELECT * FROM hr.salaries');
    await user.click(runButton());

    const alert = await within(resultRegion()).findByRole('alert');
    expect(alert).toHaveTextContent('无权访问');
    expect(alert).toHaveTextContent('无权访问表 hr.salaries');
    expect(within(resultRegion()).queryByRole('table')).not.toBeInTheDocument();
  });

  it('执行失败：显示数据库返回的错误信息', async () => {
    const user = userEvent.setup();
    sqlBackend({
      execute: (sql) =>
        sql.includes('boom')
          ? errorResponse(500, 'QUERY_FAILED', 'database rejected the query: Parser Error')
          : undefined,
    });
    renderApp({ initialEntries: ['/sql'] });

    await typeSql(user, 'SELECT boom');
    await user.click(runButton());

    const alert = await within(resultRegion()).findByRole('alert');
    expect(alert).toHaveTextContent('数据库报错');
    expect(alert).toHaveTextContent('database rejected the query: Parser Error');
  });

  it('校验错误：显示在 SQL 字段上', async () => {
    const user = userEvent.setup();
    sqlBackend({
      execute: () =>
        errorResponse(422, 'VALIDATION_ERROR', 'request validation failed', [
          {
            loc: ['body', 'sql'],
            message: 'String should have at least 1 character',
            type: 'string_too_short',
          },
        ]),
    });
    renderApp({ initialEntries: ['/sql'] });

    await user.click(await editor());
    await user.keyboard('{Control>}{Enter}{/Control}');

    expect(await screen.findByText('SQL：不能为空')).toBeInTheDocument();
  });
});

describe('SQL 工作区：结果浏览', () => {
  it('按列排序：点击表头后结果按该列重新排序', async () => {
    const user = userEvent.setup();
    sqlBackend();
    renderApp({ initialEntries: ['/sql'] });

    await typeSql(user, BY_REGION);
    await user.click(runButton());

    await within(resultRegion()).findByRole('cell', { name: 'east' });
    const table = within(resultRegion()).getByRole('table');
    expect(columnValues(table, 1)).toEqual(['52', '31']);
    await user.click(within(table).getByRole('button', { name: 'orders' }));
    expect(columnValues(table, 1)).toEqual(['31', '52']);
  });

  it('达到行数上限：显示已截断的提示与实际返回行数', async () => {
    const user = userEvent.setup();
    const rows = Array.from({ length: 120 }, (_, index) => ({ id: index + 1 }));
    sqlBackend({
      execute: (sql, request) =>
        sql.includes('big')
          ? jsonResponse({
              id: 'h-big',
              sql,
              columns: ['id'],
              rows,
              row_count: 120,
              truncated: true,
              elapsed_ms: 12,
              user_id: request.userId ?? 'alice',
              executed_at: '2026-12-25T02:00:00.000Z',
            })
          : undefined,
    });
    renderApp({ initialEntries: ['/sql'] });

    await typeSql(user, 'SELECT * FROM big');
    await user.click(runButton());

    expect(await within(resultRegion()).findByText(/已截断/)).toHaveTextContent('120 行');
  });

  it('切换身份：结果保留并提示来自之前的身份，重新运行后更新', async () => {
    const user = userEvent.setup();
    const backend = sqlBackend();
    renderApp({ initialEntries: ['/sql'] });

    await typeSql(user, BY_REGION);
    await user.click(runButton());
    await within(resultRegion()).findByRole('cell', { name: 'east' });
    expect(resultRegion()).toHaveTextContent('执行身份 alice');

    act(() => {
      useIdentityStore.setState({ userId: 'bob' });
    });

    expect(
      await within(resultRegion()).findByText(/该结果来自之前的身份 alice/),
    ).toBeInTheDocument();
    expect(within(resultRegion()).getByRole('cell', { name: 'west' })).toBeInTheDocument();
    expect(backend.stub.count((request) => request.path === '/api/v1/queries/execute')).toBe(1);

    await user.click(runButton());

    await waitFor(() => expect(resultRegion()).toHaveTextContent('执行身份 bob'));
    expect(within(resultRegion()).queryByText(/之前的身份/)).not.toBeInTheDocument();
    expect(within(resultRegion()).queryByRole('cell', { name: 'west' })).not.toBeInTheDocument();
    expect(within(resultRegion()).getByRole('cell', { name: 'east' })).toBeInTheDocument();
  });
});

const isDraftPut = (request: { method: string; path: string }): boolean =>
  request.method === 'PUT' && request.path === '/api/v1/queries/draft';

/** 让文档处于“标签页在后台”的状态并派发 visibilitychange，结束后恢复。 */
function whenHidden(run: () => void): void {
  Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => 'hidden' });
  try {
    run();
  } finally {
    Reflect.deleteProperty(document, 'visibilityState');
  }
}

describe('SQL 工作区：草稿', () => {
  it('自动保存尚未触发时离开页面：最后一次输入立即存成草稿，刷新后恢复', async () => {
    const user = userEvent.setup();
    const backend = sqlBackend();
    const first = renderApp({ initialEntries: ['/sql'] });

    await typeSql(user, 'SELECT 42');
    // 还在防抖窗口里，自动保存没有触发。
    expect(backend.stub.count(isDraftPut)).toBe(0);

    window.dispatchEvent(new Event('pagehide'));

    await waitFor(() => expect(backend.stub.count(isDraftPut)).toBe(1));
    const put = backend.stub.find(isDraftPut);
    expect(put?.body).toEqual({ sql: 'SELECT 42' });
    expect(put?.keepalive).toBe(true);

    first.unmount();
    renderApp({ initialEntries: ['/sql'] });

    await waitFor(() => expect(editorBox()).toHaveTextContent('SELECT 42'));
  });

  it('自动保存尚未触发时切到后台：立即存成草稿，回到前台后不再重复保存', async () => {
    const user = userEvent.setup();
    const backend = sqlBackend();
    renderApp({ initialEntries: ['/sql'] });

    await typeSql(user, 'SELECT 7');
    expect(backend.stub.count(isDraftPut)).toBe(0);

    whenHidden(() => document.dispatchEvent(new Event('visibilitychange')));

    await waitFor(() => expect(backend.stub.count(isDraftPut)).toBe(1));
    expect(backend.stub.find(isDraftPut)?.keepalive).toBe(true);
    // 没有新的输入：防抖窗口过去也不再写一次。
    await new Promise((resolve) => setTimeout(resolve, 800));
    expect(backend.stub.count(isDraftPut)).toBe(1);
  });

  it('输入后防抖自动保存为草稿，刷新页面后恢复', async () => {
    const user = userEvent.setup();
    const backend = sqlBackend();
    const first = renderApp({ initialEntries: ['/sql'] });

    await typeSql(user, 'SELECT 42');
    const isPut = (request: { method: string; path: string }): boolean =>
      request.method === 'PUT' && request.path === '/api/v1/queries/draft';
    await waitFor(() => expect(backend.stub.count(isPut)).toBe(1), { timeout: 3000 });
    expect(backend.stub.find(isPut)?.body).toEqual({ sql: 'SELECT 42' });
    expect(await screen.findByText('草稿已保存')).toBeInTheDocument();

    first.unmount();
    renderApp({ initialEntries: ['/sql'] });

    await waitFor(() => expect(editorBox()).toHaveTextContent('SELECT 42'));
  });

  it('打开已保存的查询时，编辑器显示该查询的内容而不是草稿', async () => {
    const user = userEvent.setup();
    const backend = sqlBackend();
    const first = renderApp({ initialEntries: ['/sql'] });
    await typeSql(user, 'SELECT 42');
    await waitFor(
      () =>
        expect(
          backend.stub.count(
            (request) => request.method === 'PUT' && request.path === '/api/v1/queries/draft',
          ),
        ).toBe(1),
      { timeout: 3000 },
    );
    first.unmount();

    renderApp({ initialEntries: ['/sql?query=q-east-customers'] });

    const box = await editor();
    expect(box).toHaveTextContent('SELECT id, name FROM sales.customers');
    expect(box).not.toHaveTextContent('SELECT 42');
  });
});

describe('SQL 工作区：已保存的查询', () => {
  it('从列表中打开一个已保存的查询：编辑器显示该查询的内容', async () => {
    const user = userEvent.setup();
    sqlBackend();
    const { router } = renderApp({ initialEntries: ['/sql'] });
    await editor();

    await user.click(await within(savedRegion()).findByRole('button', { name: /^月度营收/ }));

    await waitFor(() =>
      expect(router.state.location.search).toEqual({ query: 'q-monthly-revenue' }),
    );
    await waitFor(() =>
      expect(editorBox()).toHaveTextContent("SELECT strftime(order_date, '%Y-%m')"),
    );
  });

  it('地址里的查询不存在：显示未找到', async () => {
    sqlBackend();
    renderApp({ initialEntries: ['/sql?query=missing'] });

    expect(await screen.findByRole('alert')).toHaveTextContent('未找到');
  });

  it('保存为新查询：输入名称后出现在已保存列表中', async () => {
    const user = userEvent.setup();
    const backend = sqlBackend();
    const { router } = renderApp({ initialEntries: ['/sql'] });

    await typeSql(user, 'SELECT 7');
    await user.click(screen.getByRole('button', { name: '保存为新查询' }));
    const dialog = await screen.findByRole('dialog');
    await user.type(within(dialog).getByRole('textbox', { name: '查询名称' }), '新查询');
    await user.click(within(dialog).getByRole('button', { name: '保存' }));

    expect(
      await within(savedRegion()).findByRole('button', { name: /^新查询/ }),
    ).toBeInTheDocument();
    await waitFor(() => expect(router.state.location.search).toEqual({ query: 'q-1' }));
    expect(
      backend.stub.find(
        (request) => request.method === 'POST' && request.path === '/api/v1/queries',
      )?.body,
    ).toEqual({ name: '新查询', sql: 'SELECT 7' });
  });

  it('名称重复：保存被拒绝，页面说明名称重复', async () => {
    const user = userEvent.setup();
    sqlBackend();
    renderApp({ initialEntries: ['/sql'] });

    await typeSql(user, 'SELECT 7');
    await user.click(screen.getByRole('button', { name: '保存为新查询' }));
    const dialog = await screen.findByRole('dialog');
    await user.type(within(dialog).getByRole('textbox', { name: '查询名称' }), '月度营收');
    await user.click(within(dialog).getByRole('button', { name: '保存' }));

    expect(await within(dialog).findByText('名称重复')).toBeInTheDocument();
    expect(within(dialog).getByText('名称已被占用：月度营收')).toBeInTheDocument();
    expect(screen.getByRole('dialog')).toBeInTheDocument();
  });

  it('名称为空：后端的校验错误显示在名称字段上', async () => {
    const user = userEvent.setup();
    sqlBackend({
      fault: (request) =>
        request.method === 'POST' && request.path === '/api/v1/queries'
          ? errorResponse(422, 'VALIDATION_ERROR', 'request validation failed', [
              {
                loc: ['body', 'name'],
                message: 'String should have at least 1 character',
                type: 'string_too_short',
              },
            ])
          : undefined,
    });
    renderApp({ initialEntries: ['/sql'] });

    await typeSql(user, 'SELECT 7');
    await user.click(screen.getByRole('button', { name: '保存为新查询' }));
    const dialog = await screen.findByRole('dialog');
    await user.click(within(dialog).getByRole('button', { name: '保存' }));

    expect(await within(dialog).findByText('名称：不能为空')).toBeInTheDocument();
  });

  it('覆盖保存：已保存的查询更新为当前内容', async () => {
    const user = userEvent.setup();
    const backend = sqlBackend();
    renderApp({ initialEntries: ['/sql?query=q-monthly-revenue'] });
    await editor();

    const item = await within(savedRegion()).findByRole('button', { name: /^月度营收/ });
    const before = item.textContent;
    await replaceSql(user, 'SELECT 1 AS revenue');
    await user.click(screen.getByRole('button', { name: '覆盖保存' }));

    // 列表刷新后重新打开它，编辑器显示更新后的内容。
    await waitFor(() =>
      expect(backend.workspace.queries.find((query) => query.id === 'q-monthly-revenue')?.sql).toBe(
        'SELECT 1 AS revenue',
      ),
    );
    const updated = backend.workspace.queries.find((query) => query.id === 'q-monthly-revenue');
    expect(updated).toBeDefined();
    expect(
      await within(savedRegion()).findByText(formatDateTime(updated?.updated_at ?? '')),
    ).toBeInTheDocument();
    expect(within(savedRegion()).getByRole('button', { name: /^月度营收/ }).textContent).not.toBe(
      before,
    );
    const saved = backend.stub.find(
      (request) => request.method === 'PUT' && request.path === '/api/v1/queries/q-monthly-revenue',
    );
    expect(saved?.body).toEqual({ name: '月度营收', sql: 'SELECT 1 AS revenue' });
    expect(backend.workspace.queries.find((query) => query.id === 'q-monthly-revenue')?.sql).toBe(
      'SELECT 1 AS revenue',
    );
    await user.click(within(savedRegion()).getByRole('button', { name: /^月度营收/ }));
    await waitFor(() => expect(editorBox()).toHaveTextContent('SELECT 1 AS revenue'));
  });

  it('删除查询：确认后从列表中消失', async () => {
    const user = userEvent.setup();
    const backend = sqlBackend();
    const { router } = renderApp({ initialEntries: ['/sql?query=q-monthly-revenue'] });
    await editor();

    await user.click(
      await within(savedRegion()).findByRole('button', { name: '删除查询 月度营收' }),
    );
    await user.click(within(savedRegion()).getByRole('button', { name: '确认删除' }));

    await waitFor(() => expect(within(savedRegion()).getAllByRole('listitem')).toHaveLength(1));
    expect(
      within(savedRegion()).queryByRole('button', { name: /^月度营收/ }),
    ).not.toBeInTheDocument();
    expect(within(savedRegion()).getByRole('button', { name: /^华东客户/ })).toBeInTheDocument();
    expect(
      backend.stub.count(
        (request) =>
          request.method === 'DELETE' && request.path === '/api/v1/queries/q-monthly-revenue',
      ),
    ).toBe(1);
    await waitFor(() => expect(router.state.location.search).toEqual({}));
  });

  it('打开他人保存的查询：编辑器显示内容，不显示覆盖与删除入口', async () => {
    sqlBackend();
    renderApp({ initialEntries: ['/sql?query=q-east-customers'] });

    await editor();
    expect(editorBox()).toHaveTextContent('SELECT id, name FROM sales.customers');

    expect(screen.queryByRole('button', { name: '覆盖保存' })).not.toBeInTheDocument();
    expect(
      within(savedRegion()).queryByRole('button', { name: '删除查询 华东客户' }),
    ).not.toBeInTheDocument();
    expect(screen.getByText('只读 · 由 bob 保存')).toBeInTheDocument();
    const row = within(savedRegion())
      .getByRole('button', { name: /^华东客户/ })
      .closest('li');
    expect(row).toHaveTextContent('只读');
    // 自己的查询照常可以删除。
    expect(
      within(savedRegion()).getByRole('button', { name: '删除查询 月度营收' }),
    ).toBeInTheDocument();
  });

  it('他人保存的查询：保存为新查询时说明不能覆盖', async () => {
    const user = userEvent.setup();
    sqlBackend();
    renderApp({ initialEntries: ['/sql?query=q-east-customers'] });
    await editor();

    await user.click(screen.getByRole('button', { name: '保存为新查询' }));

    const dialog = await screen.findByRole('dialog');
    expect(within(dialog).getByText(/「华东客户」由 bob 保存/)).toBeInTheDocument();
  });

  it('覆盖被拒绝：页面说明只有创建者可以修改', async () => {
    const user = userEvent.setup();
    sqlBackend({
      fault: (request) =>
        request.method === 'PUT' && request.path === '/api/v1/queries/q-monthly-revenue'
          ? errorResponse(403, 'FORBIDDEN', '只有创建者可以修改这个查询')
          : undefined,
    });
    renderApp({ initialEntries: ['/sql?query=q-monthly-revenue'] });
    await editor();

    await replaceSql(user, 'SELECT 2');
    await user.click(screen.getByRole('button', { name: '覆盖保存' }));

    expect(await screen.findByRole('alert')).toHaveTextContent('只有创建者可以修改这个查询');
  });

  it('删除被拒绝：页面说明只有创建者可以删除，查询仍在列表中且仍被选中', async () => {
    const user = userEvent.setup();
    sqlBackend({
      fault: (request) =>
        request.method === 'DELETE' && request.path === '/api/v1/queries/q-monthly-revenue'
          ? errorResponse(403, 'FORBIDDEN', '只有创建者可以删除这个查询')
          : undefined,
    });
    const { router } = renderApp({ initialEntries: ['/sql?query=q-monthly-revenue'] });
    await editor();

    await user.click(
      await within(savedRegion()).findByRole('button', { name: '删除查询 月度营收' }),
    );
    await user.click(within(savedRegion()).getByRole('button', { name: '确认删除' }));

    expect(await within(savedRegion()).findByRole('alert')).toHaveTextContent(
      '只有创建者可以删除这个查询',
    );
    expect(within(savedRegion()).getByRole('button', { name: /^月度营收/ })).toBeInTheDocument();
    expect(router.state.location.search).toEqual({ query: 'q-monthly-revenue' });
  });
});

describe('SQL 工作区：执行历史', () => {
  it('查看历史：按时间倒序列出每次执行的 SQL、身份、时间、状态、行数与耗时', async () => {
    const user = userEvent.setup();
    sqlBackend({
      execute: (sql) =>
        sql.startsWith('DELETE')
          ? errorResponse(422, 'QUERY_REJECTED', '只允许单条只读查询')
          : undefined,
    });
    renderApp({ initialEntries: ['/sql'] });

    await typeSql(user, BY_REGION);
    await user.click(runButton());
    await within(resultRegion()).findByRole('cell', { name: 'east' });
    await replaceSql(user, 'DELETE FROM sales.orders');
    await user.click(runButton());
    await within(resultRegion()).findByRole('alert');

    await waitFor(() => expect(within(historyRegion()).getAllByRole('listitem')).toHaveLength(2));
    const items = within(historyRegion()).getAllByRole('listitem');
    expect(items[0]).toHaveTextContent('DELETE FROM sales.orders');
    expect(items[0]).toHaveTextContent('被拒绝');
    expect(items[0]).toHaveTextContent('alice');
    expect(items[0]).toHaveTextContent('0 行');
    expect(items[0]).toHaveTextContent('只允许单条只读查询');
    expect(items[1]).toHaveTextContent(BY_REGION);
    expect(items[1]).toHaveTextContent('成功');
    expect(items[1]).toHaveTextContent('2 行');
    expect(items[1]).toHaveTextContent('3 ms');
    expect(items[1]).toHaveTextContent(/\d{4}-\d{2}-\d{2} \d{2}:\d{2}/);
  });

  it('回填编辑器：点击某条历史后编辑器内容替换为该条 SQL', async () => {
    const user = userEvent.setup();
    sqlBackend();
    renderApp({ initialEntries: ['/sql'] });

    await typeSql(user, 'SELECT 1');
    await user.click(runButton());
    await within(resultRegion()).findByRole('cell', { name: 'east' });
    await replaceSql(user, 'SELECT 2');

    await user.click(await within(historyRegion()).findByRole('button', { name: /SELECT 1/ }));

    await waitFor(() => expect(editorBox()).toHaveTextContent('SELECT 1'));
    expect(editorBox()).not.toHaveTextContent('SELECT 2');
  });

  it('清空历史：确认后历史列表为空', async () => {
    const user = userEvent.setup();
    const backend = sqlBackend();
    renderApp({ initialEntries: ['/sql'] });

    await typeSql(user, 'SELECT 1');
    await user.click(runButton());
    await within(historyRegion()).findAllByRole('listitem');

    await user.click(within(historyRegion()).getByRole('button', { name: '清空历史' }));
    await user.click(within(historyRegion()).getByRole('button', { name: '确认清空' }));

    expect(await within(historyRegion()).findByText('还没有执行记录')).toBeInTheDocument();
    expect(
      backend.stub.count(
        (request) => request.method === 'DELETE' && request.path === '/api/v1/queries/history',
      ),
    ).toBe(1);
  });

  it('切换身份：历史只列出当前身份的执行记录，清空只清自己', async () => {
    const user = userEvent.setup();
    sqlBackend();
    renderApp({ initialEntries: ['/sql'] });

    await typeSql(user, 'SELECT 1');
    await user.click(runButton());
    await within(historyRegion()).findByRole('button', { name: /SELECT 1/ });

    act(() => {
      useIdentityStore.setState({ userId: 'bob' });
    });
    expect(await within(historyRegion()).findByText('还没有执行记录')).toBeInTheDocument();

    act(() => {
      useIdentityStore.setState({ userId: 'alice' });
    });
    await within(historyRegion()).findByRole('button', { name: /SELECT 1/ });

    act(() => {
      useIdentityStore.setState({ userId: 'bob' });
    });
    await within(historyRegion()).findByText('还没有执行记录');
    await replaceSql(user, 'SELECT 2');
    await user.click(runButton());
    await within(historyRegion()).findByRole('button', { name: /SELECT 2/ });
    await user.click(within(historyRegion()).getByRole('button', { name: '清空历史' }));
    await user.click(within(historyRegion()).getByRole('button', { name: '确认清空' }));
    await within(historyRegion()).findByText('还没有执行记录');

    act(() => {
      useIdentityStore.setState({ userId: 'alice' });
    });
    expect(
      await within(historyRegion()).findByRole('button', { name: /SELECT 1/ }),
    ).toBeInTheDocument();
  });
});

describe('SQL 工作区：生成与改写 SQL', () => {
  it('输入自然语言：显示解释并把 SQL 放入编辑器', async () => {
    const user = userEvent.setup();
    const backend = sqlBackend();
    renderApp({ initialEntries: ['/sql'] });
    await editor();

    await user.type(screen.getByRole('textbox', { name: '用自然语言描述要生成的 SQL' }), '订单数');
    await user.click(screen.getByRole('button', { name: '生成 SQL' }));

    expect(await screen.findByText('说明：按要求生成')).toBeInTheDocument();
    await waitFor(() =>
      expect(editorBox()).toHaveTextContent('SELECT COUNT(*) AS n FROM sales.orders -- 订单数'),
    );
    expect(
      backend.stub.find((request) => request.path === '/api/v1/queries/generate')?.body,
    ).toEqual({ instruction: '订单数', sql: '' });
  });

  it('生成失败：后端的校验错误显示在输入框上', async () => {
    const user = userEvent.setup();
    sqlBackend({
      fault: (request) =>
        request.path === '/api/v1/queries/generate'
          ? errorResponse(422, 'VALIDATION_ERROR', 'request validation failed', [
              {
                loc: ['body', 'instruction'],
                message: 'String should have at least 1 character',
                type: 'string_too_short',
              },
            ])
          : undefined,
    });
    renderApp({ initialEntries: ['/sql'] });
    await editor();

    await user.click(screen.getByRole('button', { name: '生成 SQL' }));

    expect(await screen.findByText('要求：不能为空')).toBeInTheDocument();
  });
});

/** Genie Code 在 SQL 页执行的 sql.generate 步骤。 */
function generateStep(status: 'running' | 'done' | 'failed'): CodeStep {
  return codeStep({
    id: 's1',
    action: 'sql.generate',
    page: 'sql',
    params: { instruction: '按地区统计订单' },
    status,
    summary: status === 'done' ? '生成 SQL：按地区统计订单' : '',
    error: status === 'failed' ? '模型没有给出 SQL' : null,
    result: status === 'done' ? { sql: BY_REGION, explanation: '按地区统计订单数。' } : null,
  });
}

/** 打开 Genie Code 面板并发一条消息，等消息流建立。 */
async function askGenieCode(
  user: ReturnType<typeof userEvent.setup>,
  code: ReturnType<typeof codeBackend>,
  text: string,
): Promise<void> {
  await user.click(screen.getByRole('button', { name: 'Genie Code' }));
  const panel = await screen.findByRole('complementary', { name: 'Genie Code 面板' });
  await user.type(
    within(panel).getByRole('textbox', { name: 'Genie Code 消息' }),
    `${text}{Enter}`,
  );
  await waitFor(() =>
    expect(code.stub.count((request) => request.path === '/api/v1/code/messages')).toBe(1),
  );
}

describe('SQL 工作区：与 Genie Code 同一批动作', () => {
  it('Genie Code 生成查询：编辑器内容被替换为生成的 SQL', async () => {
    const user = userEvent.setup();
    const backend = sqlBackend();
    const code = codeBackend({ fallback: backend.handler });
    renderApp({ initialEntries: ['/sql'] });
    const box = await editor();
    await user.click(box);
    await user.keyboard('SELECT 1');

    await askGenieCode(user, code, '按地区统计订单');
    code.emit('step', { type: 'step', step: generateStep('running') });
    expect(box).toHaveTextContent('SELECT 1');

    code.emit('step', { type: 'step', step: generateStep('done') });

    await waitFor(() => expect(box).toHaveTextContent(BY_REGION));
    code.finish('completed');
  });

  it('Genie Code 生成查询失败：编辑器内容不变', async () => {
    const user = userEvent.setup();
    const backend = sqlBackend();
    const code = codeBackend({ fallback: backend.handler });
    renderApp({ initialEntries: ['/sql'] });
    const box = await editor();
    await user.click(box);
    await user.keyboard('SELECT 1');

    await askGenieCode(user, code, '按地区统计订单');
    code.emit('step', { type: 'step', step: generateStep('failed') });
    code.finish('completed');

    expect(box).toHaveTextContent('SELECT 1');
    expect(box).not.toHaveTextContent(BY_REGION);
  });

  it('state_changed 的 history 资源：执行历史重新拉取', async () => {
    const user = userEvent.setup();
    const backend = sqlBackend();
    const code = codeBackend({ fallback: backend.handler });
    renderApp({ initialEntries: ['/sql'] });
    await editor();
    await within(historyRegion()).findByText('还没有执行记录');

    // Genie Code 运行了一条查询；页面在收到资源变更事件后把它显示出来。
    backend.workspace.history.unshift({
      id: 'h1',
      sql: 'SELECT 2',
      user_id: 'alice',
      status: 'succeeded',
      row_count: 1,
      elapsed_ms: 3,
      error: null,
      executed_at: '2026-12-25T03:00:00.000000Z',
      created_at: '2026-12-25T03:00:00.000000Z',
      updated_at: '2026-12-25T03:00:00.000000Z',
    });
    await askGenieCode(user, code, '运行 SELECT 2');

    code.emit('state_changed', {
      type: 'state_changed',
      resources: [{ type: 'history', id: 'h1' }],
    });

    expect(await within(historyRegion()).findByText('SELECT 2')).toBeInTheDocument();
    code.finish('completed');
  });

  it('state_changed 的 query 资源：已保存查询列表重新拉取', async () => {
    const user = userEvent.setup();
    const backend = sqlBackend();
    const code = codeBackend({ fallback: backend.handler });
    renderApp({ initialEntries: ['/sql'] });
    await editor();
    await within(savedRegion()).findByRole('button', { name: /^月度营收/ });

    // Genie Code 的保存动作写入了新查询；页面在收到资源变更事件后把它显示出来。
    backend.workspace.queries.unshift({
      id: 'q-new',
      name: '新增查询',
      sql: 'SELECT 1',
      owner: 'alice',
      created_at: '2026-12-25T03:00:00.000000Z',
      updated_at: '2026-12-25T03:00:00.000000Z',
    });
    await user.click(screen.getByRole('button', { name: 'Genie Code' }));
    const panel = await screen.findByRole('complementary', { name: 'Genie Code 面板' });
    await user.type(
      within(panel).getByRole('textbox', { name: 'Genie Code 消息' }),
      '保存一个查询{Enter}',
    );
    await waitFor(() =>
      expect(code.stub.count((request) => request.path === '/api/v1/code/messages')).toBe(1),
    );

    code.emit('state_changed', {
      type: 'state_changed',
      resources: [{ type: 'query', id: 'q-new' }],
    });

    expect(
      await within(savedRegion()).findByRole('button', { name: /^新增查询/ }),
    ).toBeInTheDocument();
    code.finish('completed');
  });
});

describe('SQL 工作区：把结果留在仪表盘上', () => {
  const isKeep = (request: { method: string; path: string }): boolean =>
    request.method === 'POST' && request.path.startsWith('/api/v1/queries/dashboards');

  async function runAndOpenDialog(user: ReturnType<typeof userEvent.setup>): Promise<HTMLElement> {
    await user.click(runButton());
    await within(resultRegion()).findByRole('cell', { name: 'east' });
    await user.click(within(resultRegion()).getByRole('button', { name: '加入仪表盘' }));
    return screen.findByRole('dialog', { name: '加入仪表盘' });
  }

  it('加入已有仪表盘：带入提交的查询、标题与建议的图表类型', async () => {
    const user = userEvent.setup();
    // 后端返回的 sql 是按当前身份改写后的语句；组件要带用户提交的那条，
    // 这样别的身份打开时按自己的行过滤与列掩码重新计算。
    const rewritten =
      "SELECT region, COUNT(*) AS orders FROM (SELECT * FROM sales.orders WHERE region = 'east') AS orders GROUP BY 1";
    const backend = sqlBackend({
      execute: () =>
        jsonResponse({
          id: 'h-1',
          sql: rewritten,
          columns: ['region', 'orders'],
          rows: [
            { region: 'east', orders: 52 },
            { region: 'west', orders: 31 },
          ],
          row_count: 2,
          truncated: false,
          elapsed_ms: 3,
          user_id: 'alice',
          executed_at: '2026-12-25T03:00:00.000000Z',
        }),
    });
    renderApp({ initialEntries: ['/sql'] });
    await typeSql(user, BY_REGION);

    const dialog = await runAndOpenDialog(user);
    expect(within(dialog).getByLabelText('组件标题')).toHaveValue('查询结果');
    expect(within(dialog).getByLabelText('组件类型')).toHaveValue('bar');
    expect(await within(dialog).findByLabelText('仪表盘')).toHaveValue('sample-sales-overview');
    await user.click(within(dialog).getByRole('button', { name: '加入' }));

    const kept = await screen.findByRole('link', { name: /销售总览/ });
    expect(kept).toHaveAttribute('href', expect.stringContaining('sample-sales-overview'));
    const posted = backend.stub.find(isKeep);
    expect(posted?.path).toBe('/api/v1/queries/dashboards/sample-sales-overview/widgets');
    expect(posted?.body).toEqual({
      title: '查询结果',
      type: 'bar',
      sql: BY_REGION,
      mapping: { x: 'region', y: 'orders' },
    });
  });

  it('新建仪表盘并加入：提交新名称，创建成功后直接打开该仪表盘', async () => {
    const user = userEvent.setup();
    const backend = sqlBackend();
    const { router } = renderApp({ initialEntries: ['/sql'] });
    await typeSql(user, BY_REGION);

    const dialog = await runAndOpenDialog(user);
    await user.click(await within(dialog).findByRole('radio', { name: '新建仪表盘' }));
    await user.type(within(dialog).getByLabelText('仪表盘名称'), '客户洞察');
    await user.click(within(dialog).getByRole('button', { name: '加入' }));

    // 打开的是桩里刚建出来的那个仪表盘；编号是全局递增的，不一定是 dash-1。
    await waitFor(() => expect(router.state.location.pathname).toBe('/dashboards'));
    const created = backend.workspace.dashboards[0];
    expect(created?.title).toBe('客户洞察');
    expect(router.state.location.search).toEqual({ id: created?.id });
    expect(screen.queryByRole('dialog', { name: '加入仪表盘' })).not.toBeInTheDocument();
    const posted = backend.stub.find(isKeep);
    expect(posted?.path).toBe('/api/v1/queries/dashboards');
    expect(posted?.body).toEqual({
      dashboard_title: '客户洞察',
      title: '查询结果',
      type: 'bar',
      sql: BY_REGION,
      mapping: { x: 'region', y: 'orders' },
    });
  });

  it('打开已保存的查询后运行：组件标题默认是查询名称', async () => {
    const user = userEvent.setup();
    const backend = sqlBackend();
    renderApp({ initialEntries: ['/sql?query=q-monthly-revenue'] });
    await editor();
    await waitFor(() =>
      expect(editorBox()).toHaveTextContent("SELECT strftime(order_date, '%Y-%m')"),
    );

    const dialog = await runAndOpenDialog(user);
    expect(within(dialog).getByLabelText('组件标题')).toHaveValue('月度营收');
    await user.click(within(dialog).getByRole('button', { name: '加入' }));

    await screen.findByRole('link', { name: /销售总览/ });
    expect(backend.stub.find(isKeep)?.body).toMatchObject({
      title: '月度营收',
      sql: "SELECT strftime(order_date, '%Y-%m') AS month, SUM(amount) AS revenue FROM sales.orders GROUP BY 1",
    });
  });

  it('取消：不创建任何组件', async () => {
    const user = userEvent.setup();
    const backend = sqlBackend();
    renderApp({ initialEntries: ['/sql'] });
    await typeSql(user, BY_REGION);

    const dialog = await runAndOpenDialog(user);
    await within(dialog).findByRole('radio', { name: '加入已有仪表盘' });
    await user.click(within(dialog).getByRole('button', { name: '取消' }));

    await waitFor(() =>
      expect(screen.queryByRole('dialog', { name: '加入仪表盘' })).not.toBeInTheDocument(),
    );
    expect(backend.stub.count(isKeep)).toBe(0);
    expect(within(resultRegion()).getByRole('cell', { name: 'east' })).toBeInTheDocument();
  });

  it('被拒绝时说明原因，对话框保持打开，没有仪表盘链接', async () => {
    const user = userEvent.setup();
    const backend = sqlBackend({
      fault: (request) =>
        isKeep(request) ? errorResponse(422, 'INVALID_QUERY', '组件查询必须是只读查询') : undefined,
    });
    renderApp({ initialEntries: ['/sql'] });
    await typeSql(user, BY_REGION);

    const dialog = await runAndOpenDialog(user);
    await within(dialog).findByRole('radio', { name: '加入已有仪表盘' });
    await user.click(within(dialog).getByRole('button', { name: '加入' }));

    expect(await within(dialog).findByRole('alert')).toHaveTextContent('组件查询必须是只读查询');
    expect(within(dialog).getByRole('button', { name: '加入' })).toBeInTheDocument();
    expect(screen.queryByRole('link', { name: /销售总览/ })).not.toBeInTheDocument();
    expect(backend.stub.count(isKeep)).toBe(1);
  });

  it('还没有结果或查询被拒绝时不提供加入仪表盘', async () => {
    const user = userEvent.setup();
    sqlBackend({
      execute: (sql) =>
        /DELETE/i.test(sql)
          ? errorResponse(422, 'QUERY_REJECTED', '只允许单条只读查询')
          : undefined,
    });
    renderApp({ initialEntries: ['/sql'] });
    await editor();
    expect(
      within(resultRegion()).queryByRole('button', { name: '加入仪表盘' }),
    ).not.toBeInTheDocument();

    await typeSql(user, 'DELETE FROM sales.orders');
    await user.click(runButton());

    expect(await within(resultRegion()).findByRole('alert')).toHaveTextContent('查询被拒绝');
    expect(
      within(resultRegion()).queryByRole('button', { name: '加入仪表盘' }),
    ).not.toBeInTheDocument();
  });
});
