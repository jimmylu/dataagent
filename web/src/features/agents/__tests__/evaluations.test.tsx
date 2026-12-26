import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { useIdentityStore } from '@/app/state/identity';
import { errorResponse, type RecordedRequest } from '@/test/api-stub';
import { renderApp } from '@/test/utils';
import {
  type AgentsBackendOptions,
  agentsBackend,
  draftKey,
  draftOf,
  RETURNS,
  SALES,
} from '../test-backend';

const EVALUATIONS_PATH = '/api/v1/agent-definitions/sales/evaluations';
const isStart = (request: RecordedRequest) =>
  request.method === 'POST' && request.path === EVALUATIONS_PATH;

function withBenchmarks(count: number): typeof SALES {
  return {
    ...SALES,
    benchmarks: Array.from({ length: count }, (_, index) => ({
      question: `问题 ${index + 1}`,
      expected_sql: `SELECT ${index + 1} FROM sales.customers`,
    })),
  };
}

async function openEvaluations(): Promise<void> {
  const user = userEvent.setup();
  renderApp({ initialEntries: ['/agents?id=sales'] });
  await screen.findByRole('textbox', { name: '名称' });
  await user.click(screen.getByRole('tab', { name: '评测' }));
}

describe('Agent 构建器：试用', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('试用：用该 agent 新建问数会话，并跳到问数页的该会话', async () => {
    const user = userEvent.setup();
    const { stub, chat } = agentsBackend({ definitions: [SALES] });
    const { router } = renderApp({ initialEntries: ['/agents?id=sales'] });

    await user.click(await screen.findByRole('button', { name: '试用' }));

    await waitFor(() => expect(router.state.location.pathname).toBe('/chat'));
    const created = stub.find(
      (request) => request.method === 'POST' && request.path === '/api/v1/chat/sessions',
    );
    expect(created?.body).toEqual({ entry: 'agent', agent_id: 'sales' });
    const sessionId = (router.state.location.search as { session?: string }).session as string;
    expect(chat.session(sessionId)).toMatchObject({ entry: 'agent', agent_id: 'sales' });
  });

  it('当前身份不可访问：试用入口不可用并说明原因', async () => {
    const user = userEvent.setup();
    const { stub } = agentsBackend({ definitions: [SALES], accessible: () => false });
    renderApp({ initialEntries: ['/agents?id=sales'] });

    const button = await screen.findByRole('button', { name: '试用' });
    expect(button).toBeDisabled();
    expect(screen.getByText('当前身份无权访问该 agent，无法试用')).toBeInTheDocument();
    await user.click(button);
    expect(
      stub.count(
        (request) => request.method === 'POST' && request.path === '/api/v1/chat/sessions',
      ),
    ).toBe(0);
  });
});

describe('Agent 构建器：评测', () => {
  beforeEach(() => {
    useIdentityStore.setState({ userId: 'alice' });
  });

  it('评测完成：显示准确率与逐题的通过情况、生成的 SQL、期望 SQL 与行数', async () => {
    const user = userEvent.setup();
    const { stub } = agentsBackend({ definitions: [SALES], runningReads: 2 });
    renderApp({ initialEntries: ['/agents?id=sales'] });
    await screen.findByRole('textbox', { name: '名称' });
    await user.click(screen.getByRole('tab', { name: '评测' }));
    expect(await screen.findByText('还没有评测记录')).toBeInTheDocument();

    await user.click(screen.getByRole('button', { name: '开始评测' }));

    // 进行中：按钮不可用，详情显示进度。
    const detail = await screen.findByRole('region', { name: '评测详情' });
    expect(await within(detail).findByText('进行中')).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole('button', { name: '开始评测' })).toBeDisabled());

    // 轮询到完成。
    await waitFor(() => expect(within(detail).getByText('已完成')).toBeInTheDocument(), {
      timeout: 5000,
    });
    expect(within(detail).getByText('100%')).toBeInTheDocument();
    const items = within(within(detail).getByRole('list', { name: '逐题结果' })).getAllByRole(
      'listitem',
    );
    expect(items).toHaveLength(1);
    expect(within(items[0]).getByText('通过')).toBeInTheDocument();
    expect(within(items[0]).getByText('客户总数')).toBeInTheDocument();
    expect(within(items[0]).getAllByText('SELECT COUNT(*) FROM sales.customers')).toHaveLength(2);
    expect(within(items[0]).getByText('返回 1 行，期望 1 行')).toBeInTheDocument();

    const history = screen.getByRole('table', { name: '评测历史' });
    expect(within(history).getAllByRole('row')).toHaveLength(2);
    expect(within(history).getByText('100%')).toBeInTheDocument();
    // 详情读取的次数多于开始那一次：页面在轮询。
    expect(
      stub.count(
        (request) =>
          request.method === 'GET' &&
          request.path === `${EVALUATIONS_PATH}/eval-1` &&
          request.search.toString() === '',
      ),
    ).toBeGreaterThan(1);
  });

  it('没有基准题：无法开始评测，并提示先添加基准题', async () => {
    await openEvaluationsWith({ definitions: [{ ...SALES, benchmarks: [] }] });

    expect(await screen.findByRole('button', { name: '开始评测' })).toBeDisabled();
    expect(screen.getByText(/没有基准题.*请先在「配置」中添加基准题并保存/)).toBeInTheDocument();
  });

  it('定义尚未保存：不能评测', async () => {
    const { workspace } = agentsBackend({ definitions: [SALES] });
    workspace.drafts.set(
      draftKey('alice', 'returns'),
      draftOf('alice', { ...RETURNS, benchmarks: SALES.benchmarks }),
    );
    const user = userEvent.setup();
    renderApp({ initialEntries: ['/agents?id=returns'] });
    await screen.findByRole('textbox', { name: '名称' });
    await user.click(screen.getByRole('tab', { name: '评测' }));

    expect(await screen.findByText('保存定义后才能运行评测')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: '开始评测' })).toBeDisabled();
    // 没有可评测的对象：不拉取历史，也就不留加载占位。
    expect(screen.queryByRole('status')).not.toBeInTheDocument();
    expect(screen.queryByText('还没有评测记录')).not.toBeInTheDocument();
  });

  it('当前身份不可访问：不能运行评测', async () => {
    await openEvaluationsWith({ definitions: [SALES], accessible: () => false });

    expect(await screen.findByRole('button', { name: '开始评测' })).toBeDisabled();
    expect(screen.getByText('当前身份无权访问该 agent，无法运行评测')).toBeInTheDocument();
  });

  it.each([
    [422, 'NO_BENCHMARKS', '该 agent 没有基准题，请先添加基准题'],
    [409, 'EVALUATION_RUNNING', '该 agent 已有评测在进行中'],
  ])('开始评测返回 %i：页面显示原因', async (status, code, message) => {
    const user = userEvent.setup();
    agentsBackend({
      definitions: [SALES],
      fault: (request) => (isStart(request) ? errorResponse(status, code, message) : undefined),
    });
    renderApp({ initialEntries: ['/agents?id=sales'] });
    await screen.findByRole('textbox', { name: '名称' });
    await user.click(screen.getByRole('tab', { name: '评测' }));

    await user.click(await screen.findByRole('button', { name: '开始评测' }));

    expect(await screen.findByRole('alert')).toHaveTextContent(message);
    expect(screen.getByRole('button', { name: '开始评测' })).toBeEnabled();
  });

  it('某道题出错：该题标记为失败并显示错误，其余题目照常完成', async () => {
    const user = userEvent.setup();
    agentsBackend({
      definitions: [withBenchmarks(2)],
      evaluate: (_benchmark, index) =>
        index === 0
          ? {
              passed: false,
              generated_sql: null,
              detail: 'error: 模型调用失败',
              error: '模型调用失败',
              columns: [],
              rows: [],
              row_count: 0,
            }
          : {},
    });
    renderApp({ initialEntries: ['/agents?id=sales'] });
    await screen.findByRole('textbox', { name: '名称' });
    await user.click(screen.getByRole('tab', { name: '评测' }));
    await user.click(await screen.findByRole('button', { name: '开始评测' }));

    const detail = await screen.findByRole('region', { name: '评测详情' });
    await waitFor(() => expect(within(detail).getByText('已完成')).toBeInTheDocument());
    expect(within(detail).getByText('50%')).toBeInTheDocument();
    const items = within(within(detail).getByRole('list', { name: '逐题结果' })).getAllByRole(
      'listitem',
    );
    expect(within(items[0]).getByText('失败')).toBeInTheDocument();
    expect(within(items[0]).getByRole('alert')).toHaveTextContent('模型调用失败');
    expect(within(items[0]).getByText('（没有执行 SQL）')).toBeInTheDocument();
    expect(within(items[1]).getByText('通过')).toBeInTheDocument();
  });

  it('评测历史：服务重启后仍可查看，并可切换到较早的一次评测', async () => {
    const user = userEvent.setup();
    const backend = agentsBackend({ definitions: [withBenchmarks(2)] });
    const first = renderApp({ initialEntries: ['/agents?id=sales'] });
    await screen.findByRole('textbox', { name: '名称' });
    await user.click(screen.getByRole('tab', { name: '评测' }));
    await user.click(await screen.findByRole('button', { name: '开始评测' }));
    const detail = await screen.findByRole('region', { name: '评测详情' });
    await waitFor(() => expect(within(detail).getByText('已完成')).toBeInTheDocument());
    first.unmount();

    backend.evaluations.unshift({
      ...backend.evaluations[0],
      id: 'eval-older',
      status: 'completed',
      total: 2,
      completed: 2,
      passed: 1,
      accuracy: 0.5,
      started_at: '2026-12-24T00:00:00.000000Z',
      results: backend.evaluations[0].results.map((result, index) => ({
        ...result,
        passed: index === 0,
      })),
    });
    renderApp({ initialEntries: ['/agents?id=sales'] });
    await screen.findByRole('textbox', { name: '名称' });
    await user.click(screen.getByRole('tab', { name: '评测' }));

    const history = await screen.findByRole('table', { name: '评测历史' });
    expect(within(history).getAllByRole('row')).toHaveLength(3);
    expect(within(history).getByText('100%')).toBeInTheDocument();
    expect(within(history).getByText('50%')).toBeInTheDocument();

    // 默认显示最近一次；点「查看」切到较早的一次。
    const older = await screen.findByRole('region', { name: '评测详情' });
    expect(within(older).getByText('100%')).toBeInTheDocument();
    await user.click(within(history).getByRole('button', { name: '查看评测 eval-older' }));
    await waitFor(() => expect(within(older).getByText('50%')).toBeInTheDocument());
  });
});

async function openEvaluationsWith(options: AgentsBackendOptions): Promise<void> {
  agentsBackend(options);
  await openEvaluations();
}
