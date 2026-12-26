import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import { EmptyState } from '@/components/feedback';
import { ApiError } from '@/lib/api';
import type { AsyncBoundaryQuery } from '../async-boundary';
import { AsyncBoundary } from '../async-boundary';

interface Row {
  id: string;
}

function query(overrides: Partial<AsyncBoundaryQuery<Row[]>> = {}): AsyncBoundaryQuery<Row[]> {
  return {
    data: undefined,
    isPending: false,
    isError: false,
    error: null,
    refetch: vi.fn(),
    ...overrides,
  };
}

describe('AsyncBoundary', () => {
  it('加载中显示占位，不渲染内容', () => {
    render(
      <AsyncBoundary query={query({ isPending: true })}>
        {(rows) => <div>{rows.map((row) => row.id).join(',')}</div>}
      </AsyncBoundary>,
    );

    expect(screen.getByRole('status', { name: '加载中' })).toBeInTheDocument();
    expect(screen.queryByText('a,b')).not.toBeInTheDocument();
  });

  it('失败时显示错误与重试，重试触发 refetch', async () => {
    const user = userEvent.setup();
    const refetch = vi.fn();
    render(
      <AsyncBoundary
        query={query({ isError: true, error: new ApiError(500, 'HTTP_500', 'boom'), refetch })}
      >
        {() => <div>内容</div>}
      </AsyncBoundary>,
    );

    expect(screen.getByRole('alert')).toHaveTextContent('boom');
    await user.click(screen.getByRole('button', { name: '重试' }));
    expect(refetch).toHaveBeenCalledTimes(1);
  });

  it('数据为空时显示空状态', () => {
    render(
      <AsyncBoundary
        query={query({ data: [] })}
        isEmpty={(rows) => rows.length === 0}
        empty={<EmptyState title="暂无保存的查询" />}
      >
        {() => <div>内容</div>}
      </AsyncBoundary>,
    );

    expect(screen.getByText('暂无保存的查询')).toBeInTheDocument();
    expect(screen.queryByText('内容')).not.toBeInTheDocument();
  });

  it('有数据时渲染内容', () => {
    render(
      <AsyncBoundary query={query({ data: [{ id: 'a' }, { id: 'b' }] })}>
        {(rows) => <div>{rows.map((row) => row.id).join(',')}</div>}
      </AsyncBoundary>,
    );

    expect(screen.getByText('a,b')).toBeInTheDocument();
    expect(screen.queryByRole('status')).not.toBeInTheDocument();
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
  });

  it('可以指定与最终布局一致的占位', () => {
    render(
      <AsyncBoundary
        query={query({ isPending: true })}
        loading={<div data-testid="custom-loading">自定义占位</div>}
      >
        {() => <div>内容</div>}
      </AsyncBoundary>,
    );

    expect(screen.getByTestId('custom-loading')).toBeInTheDocument();
  });
});
