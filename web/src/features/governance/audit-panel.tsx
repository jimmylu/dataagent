import { RefreshCw } from 'lucide-react';
import { type FormEvent, useState } from 'react';
import { AsyncBoundary } from '@/app/async-boundary';
import { type DataColumn, DataTable } from '@/components/data/data-table';
import { EmptyState, LoadingState } from '@/components/feedback';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import type { ActorKind, AuditEntry, AuditFilters, AuditResult } from '@/lib/api';
import { formatDateTime } from '@/lib/format';
import { LabelledInput, LabelledSelect } from './field';
import { useAuditQuery } from './queries';

const DEFAULT_LIMIT = 100;
const MAX_LIMIT = 500;

/** 后端会记录的资源类型（`src/genie/actions/*.py` 与各路由）。 */
const RESOURCE_TYPES = [
  'policy',
  'dashboard',
  'query',
  'table',
  'agent',
  'agent_draft',
  'evaluation',
  'chat',
];

const ANY = { value: '', label: '全部' };

/** 筛选表单的原始输入：条数按文本存，清空输入框不会立刻被默认值填回。 */
interface AuditForm {
  actor_kind: string;
  user_id: string;
  resource_type: string;
  result: string;
  limit: string;
}

const EMPTY_FORM: AuditForm = {
  actor_kind: '',
  user_id: '',
  resource_type: '',
  result: '',
  limit: String(DEFAULT_LIMIT),
};

/** 去掉空值，把条数夹到后端接受的范围里；筛选条件取交集。 */
function normalize(form: AuditForm): AuditFilters {
  const next: AuditFilters = {};
  if (form.actor_kind) {
    next.actor_kind = form.actor_kind as ActorKind;
  }
  const userId = form.user_id.trim();
  if (userId) {
    next.user_id = userId;
  }
  if (form.resource_type) {
    next.resource_type = form.resource_type;
  }
  if (form.result) {
    next.result = form.result as AuditResult;
  }
  const limit = Number(form.limit);
  next.limit =
    Number.isFinite(limit) && limit >= 1 ? Math.min(MAX_LIMIT, Math.floor(limit)) : DEFAULT_LIMIT;
  return next;
}

const columns: DataColumn<AuditEntry>[] = [
  {
    key: 'ts',
    header: '时间',
    cell: (entry) => (
      <span className="font-mono text-xs text-muted-foreground tabular-nums">
        {formatDateTime(entry.ts)}
      </span>
    ),
  },
  {
    key: 'actor',
    header: '操作者',
    cell: (entry) => (
      <span className="flex items-center gap-1.5">
        {entry.actor.kind === 'genie-code' ? (
          <Badge variant="info">Genie Code</Badge>
        ) : (
          <Badge variant="outline">用户</Badge>
        )}
        <span className="font-mono text-xs">{entry.actor.user_id}</span>
      </span>
    ),
  },
  {
    key: 'action',
    header: '动作',
    cell: (entry) => <span className="font-mono text-xs">{entry.action}</span>,
  },
  {
    key: 'resource',
    header: '资源',
    cell: (entry) =>
      entry.resource ? (
        <span className="font-mono text-xs text-muted-foreground">
          {entry.resource.id ? `${entry.resource.type}:${entry.resource.id}` : entry.resource.type}
        </span>
      ) : (
        <span className="text-muted-foreground">—</span>
      ),
  },
  {
    key: 'result',
    header: '结果',
    cell: (entry) => (
      <Badge variant={entry.result === 'success' ? 'success' : 'destructive'}>
        {entry.result === 'success' ? '成功' : '失败'}
      </Badge>
    ),
  },
  {
    key: 'summary',
    header: '摘要',
    cell: (entry) => <span className="text-xs text-muted-foreground">{entry.summary}</span>,
  },
];

/** 审计日志：最新的在前；按操作者、用户、资源类型与结果筛选，条件取交集。 */
export function AuditPanel() {
  const [form, setForm] = useState<AuditForm>(EMPTY_FORM);
  const [applied, setApplied] = useState<AuditFilters>(() => normalize(EMPTY_FORM));
  const query = useAuditQuery(applied);

  const apply = (next: AuditForm): void => {
    setForm(next);
    setApplied(normalize(next));
  };

  const submit = (event: FormEvent): void => {
    event.preventDefault();
    apply(form);
  };

  return (
    <section aria-label="审计日志" className="flex min-w-0 flex-col gap-3">
      <header className="flex items-center gap-2">
        <h2 className="text-sm font-medium">审计日志</h2>
        <span className="text-xs text-muted-foreground tabular-nums">
          {query.data?.length ?? 0} 条
        </span>
        <Button
          size="sm"
          variant="outline"
          className="ml-auto"
          disabled={query.isFetching}
          onClick={() => {
            void query.refetch();
          }}
        >
          <RefreshCw />
          刷新
        </Button>
      </header>

      <form aria-label="审计筛选" onSubmit={submit} className="flex flex-wrap items-start gap-2">
        <LabelledSelect
          id="audit-actor-kind"
          label="操作者类型"
          value={form.actor_kind}
          onChange={(value) => apply({ ...form, actor_kind: value })}
          options={[
            ANY,
            { value: 'user', label: '用户' },
            { value: 'genie-code', label: 'Genie Code' },
          ]}
        />
        <LabelledInput
          id="audit-user"
          label="用户"
          value={form.user_id}
          placeholder="用户标识"
          onChange={(value) => setForm({ ...form, user_id: value })}
          className="w-40"
        />
        <LabelledSelect
          id="audit-resource-type"
          label="资源类型"
          value={form.resource_type}
          onChange={(value) => apply({ ...form, resource_type: value })}
          options={[ANY, ...RESOURCE_TYPES.map((type) => ({ value: type, label: type }))]}
        />
        <LabelledSelect
          id="audit-result"
          label="结果"
          value={form.result}
          onChange={(value) => apply({ ...form, result: value })}
          options={[ANY, { value: 'success', label: '成功' }, { value: 'failure', label: '失败' }]}
        />
        <LabelledInput
          id="audit-limit"
          label="条数"
          type="number"
          value={form.limit}
          onChange={(value) => setForm({ ...form, limit: value })}
          className="w-24"
        />
        <Button size="sm" type="submit" variant="secondary" className="mt-5">
          应用筛选
        </Button>
        <Button
          size="sm"
          type="button"
          variant="ghost"
          className="mt-5"
          onClick={() => apply(EMPTY_FORM)}
        >
          重置
        </Button>
      </form>

      <AsyncBoundary
        query={query}
        isEmpty={(entries) => entries.length === 0}
        loading={<LoadingState variant="table" rows={4} columns={6} />}
        empty={
          <EmptyState
            title="暂无审计记录"
            description="人与 Genie Code 的每个写动作都会记在这里；调整筛选条件可以看更多。"
          />
        }
      >
        {(entries) => (
          <DataTable columns={columns} rows={entries} getRowKey={(entry) => entry.id} />
        )}
      </AsyncBoundary>
    </section>
  );
}
