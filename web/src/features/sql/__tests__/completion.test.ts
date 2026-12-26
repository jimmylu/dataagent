import { QueryClientProvider } from '@tanstack/react-query';
import { renderHook, waitFor } from '@testing-library/react';
import { createElement, type ReactNode } from 'react';
import { describe, expect, it } from 'vitest';
import type { CompletionTable, TableDetail } from '@/lib/api';
import { createTestQueryClient } from '@/test/utils';
import { table, workspaceHandler } from '@/test/workspace-backend';
import { buildSqlCompletion } from '../completion';
import { truncateSql } from '../context';
import { useSqlCompletion } from '../use-completion';

function wrapper({ children }: { children: ReactNode }) {
  return createElement(QueryClientProvider, { client: createTestQueryClient() }, children);
}

const orders = table('sales.orders', { id: 'BIGINT', amount: 'DECIMAL' }, '订单明细');
const customers = table('sales.customers', { id: 'BIGINT', name: 'VARCHAR', phone: 'VARCHAR' });
const events = table('ops.events', { id: 'BIGINT', kind: 'VARCHAR' });

function completionOf(detail: TableDetail): CompletionTable {
  return {
    name: detail.name,
    schema: detail.schema,
    table: detail.table,
    columns: detail.columns.map((column) => column.name),
  };
}

describe('SQL 补全候选集合', () => {
  it('按库、表、列组织候选，并给出限定表名', () => {
    const completion = buildSqlCompletion([completionOf(orders), completionOf(customers)]);

    expect(completion.schema).toEqual({
      sales: {
        orders: ['id', 'amount'],
        customers: ['id', 'name', 'phone'],
      },
    });
    expect(completion.tables).toEqual([
      { label: 'sales.orders', type: 'table' },
      { label: 'sales.customers', type: 'table' },
    ]);
  });

  it('每张表都带自己的列，不同库的表互不串列', () => {
    const completion = buildSqlCompletion([completionOf(orders), completionOf(events)]);

    expect(completion.schema).toEqual({
      sales: { orders: ['id', 'amount'] },
      ops: { events: ['id', 'kind'] },
    });
    expect(completion.tables.map((item) => item.label)).toEqual(['sales.orders', 'ops.events']);
  });

  it('没有任何表时候选为空', () => {
    expect(buildSqlCompletion([])).toEqual({ schema: {}, tables: [] });
  });
});

describe('SQL 工作区的补全候选', () => {
  it('可访问表超过 50 张时仍能补全每张表的列', async () => {
    const tables = Array.from({ length: 60 }, (_, index) =>
      table(`wide.t${String(index).padStart(2, '0')}`, { id: 'BIGINT', [`c${index}`]: 'VARCHAR' }),
    );
    workspaceHandler({ tables });

    const { result } = renderHook(() => useSqlCompletion(), { wrapper });

    await waitFor(() => expect(result.current.tables).toHaveLength(60));
    expect(result.current.tables.at(-1)).toEqual({ label: 'wide.t59', type: 'table' });
    expect(result.current.schema.wide.t59).toEqual(['id', 'c59']);
    expect(result.current.schema.wide.t00).toEqual(['id', 'c0']);
  });
});

describe('页面上下文里的 SQL', () => {
  it('不截断时原样发布', () => {
    expect(truncateSql('SELECT 1')).toBe('SELECT 1');
  });

  it('超过上限时截断并标明', () => {
    const long = 'x'.repeat(2500);
    const truncated = truncateSql(long);

    expect(truncated.length).toBeLessThan(long.length);
    expect(truncated.endsWith('…')).toBe(true);
  });
});
