import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import { ApiError } from '@/lib/api';
import { EmptyState } from '../empty-state';
import { ErrorState } from '../error-state';
import { LoadingState } from '../loading-state';

describe('LoadingState', () => {
  it('是带无障碍名称的状态区域', () => {
    render(<LoadingState />);

    expect(screen.getByRole('status', { name: '加载中' })).toBeInTheDocument();
  });

  it('列表形态：每行两块骨架', () => {
    const { container } = render(<LoadingState variant="list" rows={3} />);

    expect(container.querySelectorAll('[data-slot="skeleton"]')).toHaveLength(6);
  });

  it('表格形态：与最终表格同构，表头加每行每列各一块骨架', () => {
    const { container } = render(<LoadingState variant="table" rows={2} columns={3} />);

    expect(screen.getByRole('table')).toBeInTheDocument();
    expect(container.querySelectorAll('[data-slot="skeleton"]')).toHaveLength(3 + 2 * 3);
    expect(container.querySelectorAll('tbody tr')).toHaveLength(2);
  });

  it('文本形态：若干行长短不一的骨架', () => {
    const { container } = render(<LoadingState variant="text" rows={2} />);

    expect(container.querySelectorAll('[data-slot="skeleton"]')).toHaveLength(2);
  });
});

describe('ErrorState', () => {
  it('显示 ApiError 的消息并提供重试入口', async () => {
    const user = userEvent.setup();
    const onRetry = vi.fn();
    render(
      <ErrorState
        error={new ApiError(500, 'HTTP_500', '查询引擎超时')}
        onRetry={onRetry}
        title="加载失败"
      />,
    );

    const alert = screen.getByRole('alert');
    expect(alert).toHaveTextContent('加载失败');
    expect(alert).toHaveTextContent('查询引擎超时');

    await user.click(screen.getByRole('button', { name: '重试' }));
    expect(onRetry).toHaveBeenCalledTimes(1);
  });

  it('不是 ApiError 的错误显示通用说明', () => {
    render(<ErrorState error={new TypeError('Failed to fetch')} onRetry={() => {}} />);

    expect(screen.getByRole('alert')).toHaveTextContent('加载失败');
    expect(screen.getByRole('alert')).toHaveTextContent('Failed to fetch');
  });

  it('403 标明是无权访问', () => {
    render(<ErrorState error={new ApiError(403, 'FORBIDDEN', 'no access')} onRetry={() => {}} />);

    expect(screen.getByRole('alert')).toHaveTextContent('无权访问');
    expect(screen.getByRole('alert')).toHaveTextContent('no access');
  });

  it('401 标明身份无效，并渲染调用方给的切换入口', () => {
    render(
      <ErrorState
        error={new ApiError(401, 'UNKNOWN_USER', 'unknown user')}
        onRetry={() => {}}
        action={<button type="button">切换身份</button>}
      />,
    );

    expect(screen.getByRole('alert')).toHaveTextContent('身份无效');
    expect(screen.getByRole('button', { name: '切换身份' })).toBeInTheDocument();
  });

  it('没有 onRetry 时不显示重试按钮', () => {
    render(<ErrorState error={new ApiError(500, 'HTTP_500', 'boom')} />);

    expect(screen.queryByRole('button', { name: '重试' })).not.toBeInTheDocument();
  });
});

describe('EmptyState', () => {
  it('显示标题、说明与操作', async () => {
    const user = userEvent.setup();
    const onAction = vi.fn();
    render(
      <EmptyState
        title="暂无保存的查询"
        description="在 SQL 工作区保存的查询会出现在这里。"
        action={
          <button type="button" onClick={onAction}>
            新建查询
          </button>
        }
      />,
    );

    expect(screen.getByText('暂无保存的查询')).toBeInTheDocument();
    expect(screen.getByText('在 SQL 工作区保存的查询会出现在这里。')).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: '新建查询' }));
    expect(onAction).toHaveBeenCalledTimes(1);
  });

  it('只有标题也能渲染', () => {
    render(<EmptyState title="暂无数据" />);

    expect(screen.getByText('暂无数据')).toBeInTheDocument();
  });
});
