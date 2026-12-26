import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { useIdentityStore } from '@/app/state/identity';
import type {
  CodeEvent,
  CodePage,
  CodeStep,
  CodeTurn,
  Evaluation,
  QueryHistoryEntry,
} from '@/lib/api';
import { codeStep, codeTurn } from '@/test/chat-fixtures';
import { codeBackend } from '@/test/code-backend';
import { renderApp } from '@/test/utils';
import { firstOf, workspaceHandler } from '@/test/workspace-backend';

function stepEvent(turnId: string, seq: number, step: CodeStep): CodeEvent {
  return { seq, message_id: turnId, type: 'step', step };
}

/** 一轮已完成的对话，步骤指向 `affected` 里的对象。 */
function turnWithStep(id: string, page: CodePage, step: CodeStep): CodeTurn {
  return codeTurn({
    id,
    text: `处理 ${step.action}`,
    page,
    status: 'completed',
    events: [{ seq: 1, message_id: id, type: 'text', text: '好的' }, stepEvent(id, 2, step)],
    steps: [step],
  });
}

const DRAFT_STEP = codeStep({
  id: 's-draft',
  action: 'agent.update_draft',
  page: 'agents',
  params: { agent_id: 'sales', description: '新的说明' },
  status: 'done',
  summary: '已更新草稿',
  affected: [{ type: 'agent_draft', id: 'sales' }],
});

const EVALUATION_STEP = codeStep({
  id: 's-evaluation',
  action: 'agent.run_evaluation',
  page: 'agents',
  params: { agent_id: 'sales' },
  status: 'done',
  summary: '评测完成',
  affected: [{ type: 'evaluation', id: 'eval-1' }],
});

const POLICY_STEP = codeStep({
  id: 's-policy',
  action: 'policy.save',
  page: 'governance',
  params: {},
  status: 'done',
  summary: '已保存策略',
  affected: [{ type: 'policy', id: null }],
});

const HISTORY_STEP = codeStep({
  id: 's-history',
  action: 'sql.execute',
  page: 'sql',
  params: { sql: 'SELECT 2' },
  status: 'done',
  summary: '已执行',
  affected: [{ type: 'history', id: 'h-2' }],
});

function evaluation(id: string, startedAt: string): Evaluation {
  return {
    id,
    agent_id: 'sales',
    agent_name: '销售分析',
    user_id: 'alice',
    status: 'completed',
    total: 2,
    completed: 2,
    passed: id === 'eval-1' ? 1 : 2,
    accuracy: id === 'eval-1' ? 0.5 : 1,
    error: null,
    started_at: startedAt,
    finished_at: startedAt,
    results: [],
  };
}

function historyEntry(id: string, sql: string): QueryHistoryEntry {
  return {
    id,
    sql,
    user_id: 'alice',
    status: 'succeeded',
    row_count: 1,
    elapsed_ms: 3,
    error: null,
    executed_at: '2026-12-25T03:00:00.000000Z',
    created_at: '2026-12-25T03:00:00.000000Z',
    updated_at: '2026-12-25T03:00:00.000000Z',
  };
}

/** Genie Code 的接口加上它跳到的页面要拉的工作区数据。 */
function backend() {
  const workspace = workspaceHandler();
  // eval-2 排在前面：不带定位参数时评测页签默认选中的就是它。
  workspace.evaluations.push(
    evaluation('eval-2', '2026-12-21T09:00:00.000000Z'),
    evaluation('eval-1', '2026-12-20T09:00:00.000000Z'),
  );
  workspace.history.push(historyEntry('h-1', 'SELECT 1'), historyEntry('h-2', 'SELECT 2'));
  return codeBackend({
    fallback: firstOf(workspace.handler),
    turns: [
      turnWithStep('t1', 'agents', DRAFT_STEP),
      turnWithStep('t2', 'agents', EVALUATION_STEP),
      turnWithStep('t3', 'governance', POLICY_STEP),
      turnWithStep('t4', 'sql', HISTORY_STEP),
    ],
  });
}

async function openPanel(user: ReturnType<typeof userEvent.setup>): Promise<HTMLElement> {
  await user.click(await screen.findByRole('button', { name: 'Genie Code' }));
  return screen.findByRole('complementary', { name: 'Genie Code 面板' });
}

function stepCard(scope: HTMLElement, action: string): HTMLElement {
  const card = within(scope).getByText(action).closest('[data-slot="code-step"]');
  if (!(card instanceof HTMLElement)) {
    throw new Error(`没有找到步骤 ${action} 的卡片`);
  }
  return card;
}

function referenceLink(scope: HTMLElement, action: string, name: string): HTMLElement {
  return within(stepCard(scope, action)).getByRole('link', { name });
}

describe('Genie Code：步骤里的对象引用', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('四种引用都渲染为链接，地址指向对象所在的页面', async () => {
    const user = userEvent.setup();
    backend();
    renderApp({ initialEntries: ['/catalog'] });
    const opened = await openPanel(user);

    const draftHref = referenceLink(opened, 'agent.update_draft', 'agent_draft sales').getAttribute(
      'href',
    );
    expect(draftHref).toContain('/agents');
    expect(draftHref).toContain('id=sales');

    const evaluationHref = referenceLink(
      opened,
      'agent.run_evaluation',
      'evaluation eval-1',
    ).getAttribute('href');
    expect(evaluationHref).toContain('/agents');
    expect(evaluationHref).toContain('id=sales');
    expect(evaluationHref).toContain('tab=evaluations');
    expect(evaluationHref).toContain('evaluation=eval-1');

    const policyHref = referenceLink(opened, 'policy.save', 'policy').getAttribute('href');
    expect(policyHref).toContain('/governance');
    expect(policyHref).toContain('tab=policy');

    const historyHref = referenceLink(opened, 'sql.execute', 'history h-2').getAttribute('href');
    expect(historyHref).toContain('/sql');
    expect(historyHref).toContain('history=h-2');
  });

  it('引用 agent 草稿：点击后打开该 agent 的构建页面', async () => {
    const user = userEvent.setup();
    backend();
    const { router } = renderApp({ initialEntries: ['/catalog'] });
    const opened = await openPanel(user);

    await user.click(referenceLink(opened, 'agent.update_draft', 'agent_draft sales'));

    await waitFor(() => expect(router.state.location.pathname).toBe('/agents'));
    expect(router.state.location.search).toEqual({ id: 'sales' });
    expect(await screen.findByRole('textbox', { name: '名称' })).toHaveValue('销售分析');
  });

  it('引用评测：点击后打开评测页签并定位到该次评测', async () => {
    const user = userEvent.setup();
    backend();
    const { router } = renderApp({ initialEntries: ['/catalog'] });
    const opened = await openPanel(user);

    await user.click(referenceLink(opened, 'agent.run_evaluation', 'evaluation eval-1'));

    await waitFor(() =>
      expect(router.state.location.search).toEqual({
        id: 'sales',
        tab: 'evaluations',
        evaluation: 'eval-1',
      }),
    );
    expect(await screen.findByRole('tab', { name: '评测' })).toHaveAttribute(
      'aria-selected',
      'true',
    );
    await waitFor(() =>
      expect(screen.getByRole('button', { name: '查看评测 eval-1' })).toHaveAttribute(
        'aria-pressed',
        'true',
      ),
    );
    expect(screen.getByRole('button', { name: '查看评测 eval-2' })).toHaveAttribute(
      'aria-pressed',
      'false',
    );
  });

  it('引用策略：点击后打开治理页面的策略', async () => {
    const user = userEvent.setup();
    backend();
    const { router } = renderApp({ initialEntries: ['/catalog'] });
    const opened = await openPanel(user);

    await user.click(referenceLink(opened, 'policy.save', 'policy'));

    await waitFor(() => expect(router.state.location.pathname).toBe('/governance'));
    expect(router.state.location.search).toEqual({ tab: 'policy' });
    expect(await screen.findByRole('tab', { name: '策略' })).toHaveAttribute(
      'aria-selected',
      'true',
    );
  });

  it('引用执行历史：点击后打开 SQL 工作区并定位到该条历史', async () => {
    const user = userEvent.setup();
    backend();
    const { router } = renderApp({ initialEntries: ['/catalog'] });
    const opened = await openPanel(user);

    await user.click(referenceLink(opened, 'sql.execute', 'history h-2'));

    await waitFor(() => expect(router.state.location.pathname).toBe('/sql'));
    expect(router.state.location.search).toEqual({ history: 'h-2' });
    const located = await screen.findByRole('button', { name: /SELECT 2/ });
    expect(located).toHaveAttribute('aria-current', 'true');
    expect(screen.getByRole('button', { name: /SELECT 1/ })).not.toHaveAttribute('aria-current');
  });
});
