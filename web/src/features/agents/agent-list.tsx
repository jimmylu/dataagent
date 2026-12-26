import { useMutation, useQueryClient } from '@tanstack/react-query';
import { Trash2 } from 'lucide-react';
import { useState } from 'react';
import { api } from '@/app/api';
import { AsyncBoundary, type AsyncBoundaryQuery } from '@/app/async-boundary';
import { type DataColumn, DataTable } from '@/components/data/data-table';
import { EmptyState, LoadingState } from '@/components/feedback';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import type { AgentDefinitionSummary } from '@/lib/api';
import { describeError } from './definition';
import { ErrorBanner } from './fields';
import { agentKeys } from './queries';

export interface AgentListProps {
  query: AsyncBoundaryQuery<AgentDefinitionSummary[]>;
  selectedId: string | null;
  onSelect: (agentId: string) => void;
  /** 某个 agent 被删除后通知页面：选中它时要取消选中。 */
  onDeleted: (agentId: string) => void;
}

/** 已注册的 agent：标识、名称、描述、表、可访问性与各类内容的数量；删除前需要确认。 */
export function AgentList({ query, selectedId, onSelect, onDeleted }: AgentListProps) {
  const queryClient = useQueryClient();

  const columns: DataColumn<AgentDefinitionSummary>[] = [
    { key: 'id', header: '标识', cell: (item) => <span className="font-mono">{item.id}</span> },
    {
      key: 'name',
      header: '名称',
      cell: (item) => (
        <button
          type="button"
          aria-current={item.id === selectedId ? 'true' : undefined}
          onClick={() => onSelect(item.id)}
          className="rounded-sm text-left outline-none hover:underline focus-visible:ring-1 focus-visible:ring-ring"
        >
          {item.name}
        </button>
      ),
    },
    { key: 'description', header: '描述', cell: (item) => item.description },
    {
      key: 'tables',
      header: '表',
      cell: (item) => (
        <span className="font-mono text-xs text-muted-foreground">{item.tables.join(', ')}</span>
      ),
    },
    {
      key: 'accessible',
      header: '可访问',
      cell: (item) => (
        <Badge variant={item.accessible ? 'success' : 'outline'}>
          {item.accessible ? '可访问' : '不可访问'}
        </Badge>
      ),
    },
    { key: 'examples', header: '示例', numeric: true, cell: (item) => item.example_count },
    {
      key: 'assets',
      header: '可信资产',
      numeric: true,
      cell: (item) => item.trusted_asset_count,
    },
    { key: 'benchmarks', header: '基准题', numeric: true, cell: (item) => item.benchmark_count },
  ];
  const [pending, setPending] = useState<AgentDefinitionSummary | null>(null);
  const remove = useMutation({
    mutationFn: (agentId: string) => api.agentDefinitions.deleteDefinition(agentId),
    onSuccess: (_result, agentId) => {
      setPending(null);
      onDeleted(agentId);
      void queryClient.invalidateQueries({ queryKey: agentKeys.all });
    },
  });
  const removeError = remove.isError ? describeError(remove.error) : null;

  const withActions: DataColumn<AgentDefinitionSummary>[] = [
    ...columns,
    {
      key: 'actions',
      header: '操作',
      cell: (item) => (
        <Button
          variant="ghost"
          size="icon"
          aria-label={`删除 Agent ${item.id}`}
          onClick={() => {
            remove.reset();
            setPending(item);
          }}
        >
          <Trash2 />
        </Button>
      ),
    },
  ];

  return (
    <>
      <AsyncBoundary
        query={query}
        isEmpty={(definitions) => definitions.length === 0}
        loading={<LoadingState variant="table" rows={3} columns={6} />}
        empty={
          <EmptyState title="还没有 Agent" description="点右上角的「新建 Agent」创建第一个。" />
        }
      >
        {(definitions) => (
          <DataTable
            columns={withActions}
            rows={definitions}
            getRowKey={(item) => item.id}
            selectedKey={selectedId ?? undefined}
            caption="已注册的 Agent"
          />
        )}
      </AsyncBoundary>

      <Dialog
        open={pending !== null}
        onOpenChange={(open) => {
          if (!open) {
            setPending(null);
          }
        }}
      >
        <DialogContent>
          <DialogHeader>
            <DialogTitle>删除 Agent</DialogTitle>
            <DialogDescription>
              删除后定义文件被移除，无法恢复。
              {pending && (
                <>
                  {' '}
                  将删除 <span className="font-mono text-foreground">{pending.id}</span>（
                  {pending.name}）。
                </>
              )}
            </DialogDescription>
          </DialogHeader>
          {removeError && <ErrorBanner title={removeError.title} message={removeError.message} />}
          <div className="flex justify-end gap-2">
            <Button variant="ghost" onClick={() => setPending(null)}>
              取消
            </Button>
            <Button
              variant="destructive"
              disabled={remove.isPending}
              onClick={() => pending && remove.mutate(pending.id)}
            >
              确认删除
            </Button>
          </div>
        </DialogContent>
      </Dialog>
    </>
  );
}
