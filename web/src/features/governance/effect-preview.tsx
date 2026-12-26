import { useState } from 'react';
import { useTablesQuery } from '@/app/queries';
import { type DataColumn, DataTable } from '@/components/data/data-table';
import { EmptyState, LoadingState } from '@/components/feedback';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import type { PolicyEffect } from '@/lib/api';
import { GovernanceBoundary } from './boundary';
import { FieldErrorText, LabelledInput, LabelledSelect, onSubmit } from './field';
import { usePolicyEffectQuery } from './queries';

export interface EffectPreviewValue {
  userId: string;
  table: string;
}

export interface EffectPreviewProps {
  /** 可以预览的用户（服务端策略里的用户）。 */
  users: readonly string[];
  /** 已经提交的预览；null 表示还没有预览。 */
  preview: EffectPreviewValue | null;
  onPreview: (value: EffectPreviewValue) => void;
}

/** 权限效果预览：选一个用户和一张表，看实际生效的访问、行过滤与列掩码。 */
export function EffectPreview({ users, preview, onPreview }: EffectPreviewProps) {
  const tables = useTablesQuery();
  const [userId, setUserId] = useState('');
  const [table, setTable] = useState('');
  const [hint, setHint] = useState<string | null>(null);
  const effect = usePolicyEffectQuery(preview?.userId ?? null, preview?.table ?? null);

  const submit = (): void => {
    const nextUser = userId.trim();
    const nextTable = table.trim();
    if (!nextUser || !nextTable) {
      setHint('请选择用户和表');
      return;
    }
    setHint(null);
    onPreview({ userId: nextUser, table: nextTable });
  };

  return (
    <section aria-label="权限效果预览" className="flex min-w-0 flex-col gap-3">
      <header className="flex items-center gap-2">
        <h2 className="text-sm font-medium">权限效果预览</h2>
        <span className="text-xs text-muted-foreground">按已保存的策略计算</span>
      </header>

      <form onSubmit={onSubmit(submit)} className="flex flex-wrap items-start gap-2">
        <LabelledSelect
          id="governance-preview-user"
          label="预览用户"
          value={userId}
          onChange={setUserId}
          options={[
            { value: '', label: '选择用户' },
            ...users.map((item) => ({ value: item, label: item })),
          ]}
          className="w-40"
        />
        <LabelledInput
          id="governance-preview-table"
          label="预览表"
          value={table}
          list="governance-preview-tables"
          placeholder="表名，如 sales.customers"
          onChange={setTable}
          className="w-56"
        />
        <Button size="sm" type="submit" variant="secondary" className="mt-5">
          预览效果
        </Button>
      </form>
      <FieldErrorText messages={hint ? [hint] : []} />
      <datalist id="governance-preview-tables">
        {(tables.data ?? []).map((item) => (
          <option key={item.name} value={item.name} />
        ))}
      </datalist>

      {preview === null ? (
        <EmptyState title="还没有预览" description="选择一个用户和一张表，看它实际能访问什么。" />
      ) : (
        <GovernanceBoundary query={effect} loading={<LoadingState variant="text" rows={2} />}>
          {(data) => <EffectResult effect={data} />}
        </GovernanceBoundary>
      )}
    </section>
  );
}

const maskColumns: DataColumn<[string, string]>[] = [
  { key: 'column', header: '列', cell: ([column]) => <span className="font-mono">{column}</span> },
  {
    key: 'sql',
    header: '掩码表达式',
    cell: ([, sql]) => <span className="font-mono text-muted-foreground">{sql}</span>,
  },
];

function EffectResult({ effect }: { effect: PolicyEffect }) {
  const masks = Object.entries(effect.masked_columns);
  return (
    <div className="flex min-w-0 flex-col gap-3 rounded-md border border-border bg-card px-3 py-2.5">
      <div className="flex flex-wrap items-center gap-2">
        <span className="font-mono text-sm">{effect.user_id}</span>
        <span className="text-xs text-muted-foreground">在</span>
        <span className="font-mono text-sm">{effect.table}</span>
        {effect.allowed ? (
          <Badge variant="success">允许访问</Badge>
        ) : (
          <Badge variant="destructive">无权访问</Badge>
        )}
      </div>

      <dl className="grid grid-cols-[auto_minmax(0,1fr)] items-start gap-x-3 gap-y-1.5 text-xs">
        <dt className="text-muted-foreground">所属组</dt>
        <dd className="flex flex-wrap gap-1">
          {effect.groups.length === 0 ? (
            <span className="text-muted-foreground">无</span>
          ) : (
            effect.groups.map((group) => (
              <Badge key={group} variant="outline" className="font-mono">
                {group}
              </Badge>
            ))
          )}
        </dd>

        {effect.allowed ? (
          <>
            <dt className="text-muted-foreground">行过滤</dt>
            <dd className="min-w-0">
              {effect.row_filter ? (
                <code className="font-mono break-all">{effect.row_filter}</code>
              ) : (
                <span className="text-muted-foreground">无行过滤</span>
              )}
            </dd>
            <dt className="text-muted-foreground">掩码列</dt>
            <dd className="min-w-0">
              {masks.length === 0 ? (
                <span className="text-muted-foreground">无掩码列</span>
              ) : (
                <DataTable
                  columns={maskColumns}
                  rows={masks}
                  getRowKey={([column]) => column}
                  caption="被掩码的列"
                />
              )}
            </dd>
          </>
        ) : (
          <>
            <dt className="text-muted-foreground">说明</dt>
            <dd>该用户无权访问这张表。</dd>
          </>
        )}
      </dl>
    </div>
  );
}
