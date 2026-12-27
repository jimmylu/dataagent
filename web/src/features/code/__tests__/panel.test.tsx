import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { useIdentityStore } from '@/app/state/identity';
import type { ActionDescription, CodeEvent, CodeStep, CodeTurn } from '@/lib/api';
import { errorResponse, jsonResponse } from '@/test/api-stub';
import { codeStep, codeTurn } from '@/test/chat-fixtures';
import { codeBackend } from '@/test/code-backend';
import { actionDescription } from '@/test/code-fixtures';
import { renderApp } from '@/test/utils';
import { firstOf, workspaceHandler } from '@/test/workspace-backend';

const ACTIONS: Record<string, ActionDescription[]> = {
  dashboards: [
    actionDescription({ name: 'dashboard.rename', description: '重命名仪表盘' }),
    actionDescription({
      name: 'dashboard.delete',
      description: '删除仪表盘',
      destructive: true,
    }),
  ],
  common: [
    actionDescription({
      name: 'catalog.search',
      page: 'common',
      description: '检索数据目录',
      mutates: false,
    }),
  ],
  sql: [
    actionDescription({
      name: 'sql.generate',
      page: 'sql',
      description: '生成只读 SQL',
      mutates: false,
    }),
  ],
};

/** Genie Code 的接口加上它所在页面要拉的工作区数据。 */
function backend(options: Parameters<typeof codeBackend>[0] = {}) {
  return codeBackend({ fallback: firstOf(workspaceHandler().handler), ...options });
}

function stepEvent(turnId: string, seq: number, step: CodeStep): CodeEvent {
  return { seq, message_id: turnId, type: 'step', step };
}

function runningStep(): CodeStep {
  return codeStep({
    id: 's1',
    action: 'dashboard.rename',
    page: 'dashboards',
    params: { dashboard_id: 'd1', title: '新名字' },
    status: 'running',
  });
}

function doneStep(): CodeStep {
  return codeStep({
    id: 's1',
    action: 'dashboard.rename',
    page: 'dashboards',
    params: { dashboard_id: 'd1', title: '新名字' },
    status: 'done',
    summary: '重命名为 新名字',
    affected: [{ type: 'dashboard', id: 'd1' }],
    changes: [{ kind: 'dashboards', id: 'd1', tag: 's1' }],
    undoable: true,
  });
}

function pendingStep(): CodeStep {
  return codeStep({
    id: 's1',
    action: 'dashboard.delete',
    page: 'dashboards',
    params: { dashboard_id: 'd1' },
    destructive: true,
    status: 'pending_confirmation',
    affected: [{ type: 'dashboard', id: 'd1' }],
    changes: [{ kind: 'dashboards', id: 'd1', tag: 's1' }],
  });
}

/** 一轮已完成的对话，事件日志里有步骤，步骤的最终状态放在 `steps` 里。 */
function turnWithStep(step: CodeStep, text = '处理一下'): CodeTurn {
  return codeTurn({
    id: 't1',
    text,
    page: 'dashboards',
    status: 'completed',
    events: [{ seq: 1, message_id: 't1', type: 'text', text: '好的' }, stepEvent('t1', 2, step)],
    steps: [step],
  });
}

async function openPanel(user: ReturnType<typeof userEvent.setup>): Promise<HTMLElement> {
  await user.click(await screen.findByRole('button', { name: 'Genie Code' }));
  return screen.findByRole('complementary', { name: 'Genie Code 面板' });
}

function panel(): HTMLElement {
  return screen.getByRole('complementary', { name: 'Genie Code 面板' });
}

function messageBox(scope: HTMLElement = panel()): HTMLElement {
  return within(scope).getByRole('textbox', { name: 'Genie Code 消息' });
}

async function send(user: ReturnType<typeof userEvent.setup>, text: string): Promise<void> {
  await user.type(messageBox(), `${text}{Enter}`);
}

describe('Genie Code：面板', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('从页面打开：显示关联页面；收起后主内容不受影响', async () => {
    const user = userEvent.setup();
    backend({ actions: ACTIONS });
    renderApp({ initialEntries: ['/dashboards'] });

    expect(
      screen.queryByRole('complementary', { name: 'Genie Code 面板' }),
    ).not.toBeInTheDocument();

    const opened = await openPanel(user);
    expect(within(opened).getByText('仪表盘')).toBeInTheDocument();

    await user.click(within(opened).getByRole('button', { name: '关闭 Genie Code' }));

    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Genie Code' })).toHaveAttribute(
        'aria-pressed',
        'false',
      ),
    );
    expect(
      screen.queryByRole('complementary', { name: 'Genie Code 面板' }),
    ).not.toBeInTheDocument();
    expect(screen.getByRole('heading', { level: 1, name: '仪表盘' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /^销售总览/ })).toBeInTheDocument();
  });

  it('切换页面不中断对话：对话保持不变，关联页面更新', async () => {
    const user = userEvent.setup();
    backend({
      actions: ACTIONS,
      turns: [
        codeTurn({
          id: 't1',
          text: '把销售总览改名',
          page: 'dashboards',
          events: [{ seq: 1, message_id: 't1', type: 'text', text: '好的，已经改名' }],
        }),
      ],
    });
    renderApp({ initialEntries: ['/dashboards'] });
    await openPanel(user);
    expect(await within(panel()).findByText('好的，已经改名')).toBeInTheDocument();

    const nav = await screen.findByRole('navigation', { name: '主导航' });
    await user.click(within(nav).getByRole('link', { name: 'SQL 工作区' }));

    await waitFor(() => expect(within(panel()).getByText('SQL 工作区')).toBeInTheDocument());
    expect(within(panel()).getByText('好的，已经改名')).toBeInTheDocument();
    expect(within(panel()).getByText('把销售总览改名')).toBeInTheDocument();
  });

  it('发送消息：带上当前页面上下文，回答增量显示，一轮结束后输入框恢复', async () => {
    const user = userEvent.setup();
    const code = backend({ actions: ACTIONS });
    renderApp({ initialEntries: ['/dashboards'] });
    const opened = await openPanel(user);
    await screen.findByRole('button', { name: /^销售总览/ });

    await send(user, '把销售总览改名');

    await waitFor(() =>
      expect(code.stub.find((request) => request.path === '/api/v1/code/messages')).toBeDefined(),
    );
    const body = code.stub.find((request) => request.path === '/api/v1/code/messages')?.body as {
      text: string;
      context: { page: string };
    };
    expect(body.text).toBe('把销售总览改名');
    expect(body.context.page).toBe('dashboards');
    expect(messageBox(opened)).toBeDisabled();

    code.emit('text', { type: 'text', text: '好的，' });
    expect(await within(opened).findByText('好的，')).toBeInTheDocument();

    code.emit('text', { type: 'text', text: '我来改名' });
    expect(await within(opened).findByText('好的，我来改名')).toBeInTheDocument();

    code.finish('completed');

    await waitFor(() => expect(messageBox()).toBeEnabled());
    // 服务端的副本到达后内容仍在。
    await waitFor(() => expect(within(panel()).getByText('好的，我来改名')).toBeInTheDocument());
  });

  it('生成过程中切换身份：进行中的一轮被停止，后续内容不再出现', async () => {
    const user = userEvent.setup();
    // 每个身份有自己的对话：bob 的对话是空的。
    const code = codeBackend({
      fallback: firstOf(workspaceHandler().handler),
      fault: (request) =>
        request.userId === 'bob' && request.path === '/api/v1/code/conversation'
          ? jsonResponse({
              id: 'conv-bob',
              owner: 'bob',
              created_at: '2026-12-24T00:00:00.000Z',
              updated_at: '2026-12-24T00:00:00.000Z',
              messages: [],
            })
          : undefined,
    });
    renderApp({ initialEntries: ['/dashboards'] });
    const opened = await openPanel(user);
    await send(user, '把销售总览改名');

    code.emit('text', { type: 'text', text: '好的，' });
    expect(await within(opened).findByText('好的，')).toBeInTheDocument();

    act(() => {
      useIdentityStore.getState().setUserId('bob');
    });

    code.emit('text', { type: 'text', text: '后续内容' });
    code.finish('completed');

    expect(await within(opened).findByText('还没有对话')).toBeInTheDocument();
    expect(within(opened).queryByText('后续内容')).not.toBeInTheDocument();
    expect(within(opened).queryByText('好的，')).not.toBeInTheDocument();
  });

  it('步骤实时出现：先进行中，完成后显示动作名称、入参摘要与结果摘要', async () => {
    const user = userEvent.setup();
    const code = backend({ actions: ACTIONS });
    renderApp({ initialEntries: ['/dashboards'] });
    const opened = await openPanel(user);
    await send(user, '把销售总览改名');

    code.emit('step', { type: 'step', step: runningStep() });
    expect(await within(opened).findByText('dashboard.rename')).toBeInTheDocument();
    expect(within(opened).getByText('进行中')).toBeInTheDocument();
    expect(within(opened).getByText(/dashboard_id/)).toBeInTheDocument();
    expect(within(opened).queryByText(/重命名为 新名字/)).not.toBeInTheDocument();

    code.emit('step', { type: 'step', step: doneStep() });
    await waitFor(() => expect(within(opened).getByText('已完成')).toBeInTheDocument());
    expect(within(opened).getByText(/重命名为 新名字/)).toBeInTheDocument();
    expect(within(opened).queryByText('进行中')).not.toBeInTheDocument();

    code.finish('completed');
    await waitFor(() => expect(within(panel()).getByText('已完成')).toBeInTheDocument());
  });

  it('动作失败：步骤显示错误信息，之后仍可继续对话', async () => {
    const user = userEvent.setup();
    const code = backend({ actions: ACTIONS });
    renderApp({ initialEntries: ['/dashboards'] });
    const opened = await openPanel(user);
    await send(user, '把销售总览改名');

    code.emit('step', {
      type: 'step',
      step: codeStep({
        id: 's1',
        action: 'dashboard.rename',
        page: 'dashboards',
        params: { dashboard_id: 'd1', title: '新名字' },
        status: 'failed',
        error: '当前身份无权修改该仪表盘',
      }),
    });
    code.finish('completed');

    expect(await within(opened).findByText('当前身份无权修改该仪表盘')).toBeInTheDocument();
    expect(within(opened).getByText('失败')).toBeInTheDocument();
    await waitFor(() => expect(messageBox()).toBeEnabled());

    await send(user, '再试一次');
    await waitFor(() =>
      expect(
        code.stub.count(
          (request) => request.method === 'POST' && request.path === '/api/v1/code/messages',
        ),
      ).toBe(2),
    );
    code.finish('completed');
  });

  it('不在本页面的动作：步骤说明动作不可用', async () => {
    const user = userEvent.setup();
    backend({
      actions: ACTIONS,
      turns: [
        turnWithStep(
          codeStep({
            id: 's1',
            action: 'agent__save',
            page: '',
            params: { id: 'sales', name: '销售' },
            status: 'failed',
            error: '动作不可用：agent__save 不在本页面的动作范围内',
          }),
        ),
      ],
    });
    renderApp({ initialEntries: ['/dashboards'] });
    const opened = await openPanel(user);

    expect(
      await within(opened).findByText('动作不可用：agent__save 不在本页面的动作范围内'),
    ).toBeInTheDocument();
  });

  it('待确认步骤：确认后才执行', async () => {
    const user = userEvent.setup();
    const code = backend({ actions: ACTIONS, turns: [turnWithStep(pendingStep(), '删掉它')] });
    renderApp({ initialEntries: ['/dashboards'] });
    const opened = await openPanel(user);

    expect(await within(opened).findByText('待确认')).toBeInTheDocument();
    expect(within(opened).getByText('删除类')).toBeInTheDocument();

    await user.click(within(opened).getByRole('button', { name: '确认' }));

    await waitFor(() =>
      expect(
        code.stub.find((request) => request.path === '/api/v1/code/steps/t1/s1/confirm'),
      ).toBeDefined(),
    );
    await waitFor(() => expect(within(opened).getByText('已完成')).toBeInTheDocument());
    expect(within(opened).queryByRole('button', { name: '确认' })).not.toBeInTheDocument();
  });

  it('待确认步骤：取消则不执行', async () => {
    const user = userEvent.setup();
    const code = backend({ actions: ACTIONS, turns: [turnWithStep(pendingStep(), '删掉它')] });
    renderApp({ initialEntries: ['/dashboards'] });
    const opened = await openPanel(user);

    await user.click(await within(opened).findByRole('button', { name: '取消' }));

    await waitFor(() =>
      expect(
        code.stub.find((request) => request.path === '/api/v1/code/steps/t1/s1/cancel'),
      ).toBeDefined(),
    );
    await waitFor(() => expect(within(opened).getByText('已取消')).toBeInTheDocument());
    expect(within(opened).queryByRole('button', { name: '撤销' })).not.toBeInTheDocument();
  });

  it('生成过程中不操作步骤：一轮结束后才能确认', async () => {
    const user = userEvent.setup();
    const code = backend({ actions: ACTIONS });
    renderApp({ initialEntries: ['/dashboards'] });
    const opened = await openPanel(user);
    await send(user, '删掉它');

    code.emit('step', { type: 'step', step: pendingStep() });
    expect(await within(opened).findByRole('button', { name: '确认' })).toBeDisabled();
    expect(within(opened).getByRole('button', { name: '取消' })).toBeDisabled();
    expect(within(opened).getByText('本轮生成结束后可操作。')).toBeInTheDocument();
    expect(code.stub.count((request) => request.path.startsWith('/api/v1/code/steps/'))).toBe(0);

    code.finish('completed');

    await waitFor(() => expect(within(opened).getByRole('button', { name: '确认' })).toBeEnabled());
  });

  it('撤销：可撤销的步骤提供撤销，没有可撤销版本的步骤不提供', async () => {
    const user = userEvent.setup();
    const code = backend({ actions: ACTIONS, turns: [turnWithStep(doneStep())] });
    renderApp({ initialEntries: ['/dashboards'] });
    const opened = await openPanel(user);

    await user.click(await within(opened).findByRole('button', { name: '撤销' }));

    await waitFor(() =>
      expect(
        code.stub.find((request) => request.path === '/api/v1/code/steps/t1/s1/undo'),
      ).toBeDefined(),
    );
    await waitFor(() => expect(within(opened).getByText('已撤销')).toBeInTheDocument());
    expect(within(opened).queryByRole('button', { name: '撤销' })).not.toBeInTheDocument();
  });

  it('没有可撤销的版本：步骤不提供撤销', async () => {
    const user = userEvent.setup();
    backend({
      actions: ACTIONS,
      turns: [
        turnWithStep(
          codeStep({
            id: 's1',
            action: 'catalog.search',
            page: 'common',
            params: { keyword: '订单' },
            status: 'done',
            summary: '找到 2 张表',
            undoable: false,
          }),
        ),
      ],
    });
    renderApp({ initialEntries: ['/dashboards'] });
    const opened = await openPanel(user);

    expect(await within(opened).findByText(/找到 2 张表/)).toBeInTheDocument();
    expect(within(opened).queryByRole('button', { name: '撤销' })).not.toBeInTheDocument();
  });

  it('步骤操作被拒绝：面板说明原因', async () => {
    const user = userEvent.setup();
    backend({
      actions: ACTIONS,
      turns: [turnWithStep(doneStep())],
      fault: (request) =>
        request.path.endsWith('/undo')
          ? errorResponse(409, 'NOT_UNDOABLE', '该步骤没有可撤销的版本')
          : undefined,
    });
    renderApp({ initialEntries: ['/dashboards'] });
    const opened = await openPanel(user);

    await user.click(await within(opened).findByRole('button', { name: '撤销' }));

    expect(await within(opened).findByText('该步骤没有可撤销的版本')).toBeInTheDocument();
    expect(within(opened).getByText('已完成')).toBeInTheDocument();
  });

  it('停止：已完成的步骤保留，输入框恢复可用', async () => {
    const user = userEvent.setup();
    const code = backend({ actions: ACTIONS });
    renderApp({ initialEntries: ['/dashboards'] });
    const opened = await openPanel(user);
    await send(user, '把销售总览改名');

    code.emit('step', { type: 'step', step: runningStep() });
    code.emit('step', { type: 'step', step: doneStep() });
    expect(await within(opened).findByText('已完成')).toBeInTheDocument();

    await user.click(within(opened).getByRole('button', { name: '停止' }));

    await waitFor(() =>
      expect(code.stub.find((request) => request.path === '/api/v1/code/stop')?.body).toEqual({
        turn_id: 't1',
      }),
    );

    code.finish('stopped');

    await waitFor(() => expect(messageBox()).toBeEnabled());
    await waitFor(() => expect(within(panel()).getByText('已完成')).toBeInTheDocument());
    expect(within(panel()).getByText(/重命名为 新名字/)).toBeInTheDocument();
  });

  it('还没收到事件时点停止：向服务端要正在运行的那一轮', async () => {
    const user = userEvent.setup();
    const code = backend({ actions: ACTIONS });
    renderApp({ initialEntries: ['/dashboards'] });
    const opened = await openPanel(user);
    await send(user, '把销售总览改名');

    await user.click(await within(opened).findByRole('button', { name: '停止' }));

    await waitFor(() =>
      expect(code.stub.find((request) => request.path === '/api/v1/code/stop')?.body).toEqual({
        turn_id: 't1',
      }),
    );
    code.finish('stopped');
  });

  it('动作清单：列出当前页面的动作及说明，切换页面后更新', async () => {
    const user = userEvent.setup();
    const code = backend({ actions: ACTIONS });
    renderApp({ initialEntries: ['/dashboards'] });
    const opened = await openPanel(user);

    // 清单没打开时不请求。
    expect(code.stub.count((request) => request.path === '/api/v1/actions')).toBe(0);

    await user.click(within(opened).getByRole('button', { name: '动作清单' }));

    const list = await within(opened).findByRole('region', { name: '动作清单' });
    expect(await within(list).findByText('dashboard.rename')).toBeInTheDocument();
    expect(within(list).getByText('重命名仪表盘')).toBeInTheDocument();
    expect(within(list).getByText('dashboard.delete')).toBeInTheDocument();
    expect(within(list).getByText('删除类')).toBeInTheDocument();
    expect(within(list).getByText('catalog.search')).toBeInTheDocument();
    expect(within(list).getByText('检索数据目录')).toBeInTheDocument();
    expect(
      code.stub.find(
        (request) =>
          request.path === '/api/v1/actions' && request.search.get('page') === 'dashboards',
      ),
    ).toBeDefined();
    expect(
      code.stub.find(
        (request) => request.path === '/api/v1/actions' && request.search.get('page') === 'common',
      ),
    ).toBeDefined();

    const nav = await screen.findByRole('navigation', { name: '主导航' });
    await user.click(within(nav).getByRole('link', { name: 'SQL 工作区' }));

    await waitFor(() =>
      expect(
        within(screen.getByRole('region', { name: '动作清单' })).getByText('sql.generate'),
      ).toBeInTheDocument(),
    );
    expect(
      within(screen.getByRole('region', { name: '动作清单' })).queryByText('dashboard.rename'),
    ).not.toBeInTheDocument();
  });

  it('对话保存在服务端：关闭面板再打开，对话与步骤仍在', async () => {
    const user = userEvent.setup();
    backend({ actions: ACTIONS, turns: [turnWithStep(doneStep())] });
    renderApp({ initialEntries: ['/dashboards'] });

    const opened = await openPanel(user);
    expect(await within(opened).findByText(/重命名为 新名字/)).toBeInTheDocument();
    await user.click(within(opened).getByRole('button', { name: '关闭 Genie Code' }));
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Genie Code' })).toHaveAttribute(
        'aria-pressed',
        'false',
      ),
    );
    expect(
      screen.queryByRole('complementary', { name: 'Genie Code 面板' }),
    ).not.toBeInTheDocument();

    const reopened = await openPanel(user);
    expect(await within(reopened).findByText('好的')).toBeInTheDocument();
    expect(within(reopened).getByText(/重命名为 新名字/)).toBeInTheDocument();
    expect(within(reopened).getByText('已完成')).toBeInTheDocument();
  });
});
