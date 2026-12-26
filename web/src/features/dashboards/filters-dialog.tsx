import { useEffect, useState } from 'react';
import { Button } from '@/components/ui/button';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import type { DashboardFilter, FilterType } from '@/lib/api';
import { selectClass } from './controls';
import { fieldIssues, formError } from './errors';
import { useSetFilters } from './queries';

interface FilterDraft {
  name: string;
  label: string;
  type: FilterType;
  /** 选项用逗号分隔；留空表示没有选项。 */
  options: string;
  default: string;
}

const FILTER_TYPES: readonly { value: FilterType; label: string }[] = [
  { value: 'text', label: '文本' },
  { value: 'number', label: '数字' },
  { value: 'date', label: '日期' },
];

function toDraft(filter: DashboardFilter): FilterDraft {
  return {
    name: filter.name,
    label: filter.label,
    type: filter.type,
    options: (filter.options ?? []).join(', '),
    default: filter.default === null || filter.default === undefined ? '' : String(filter.default),
  };
}

function emptyDraft(): FilterDraft {
  return { name: '', label: '', type: 'text', options: '', default: '' };
}

function toFilter(draft: FilterDraft): DashboardFilter {
  const options = draft.options
    .split(',')
    .map((option) => option.trim())
    .filter((option) => option !== '');
  const raw = draft.default.trim();
  let value: string | number | null = raw === '' ? null : raw;
  if (raw !== '' && draft.type === 'number') {
    const parsed = Number(raw);
    // 不是数字就原样交给后端，由它给出类型不符的错误。
    value = Number.isNaN(parsed) ? raw : parsed;
  }
  return {
    name: draft.name.trim(),
    label: draft.label.trim(),
    type: draft.type,
    options: options.length > 0 ? options : null,
    default: value,
  };
}

export interface FiltersDialogProps {
  open: boolean;
  dashboardId: string;
  filters: readonly DashboardFilter[];
  onOpenChange: (open: boolean) => void;
}

/** 编辑仪表盘级筛选：参数名、显示名、类型、选项与默认值。 */
export function FiltersDialog({ open, dashboardId, filters, onOpenChange }: FiltersDialogProps) {
  const [drafts, setDrafts] = useState<FilterDraft[]>([]);
  const [error, setError] = useState<unknown>(null);
  const save = useSetFilters();

  useEffect(() => {
    if (open) {
      setDrafts(filters.map(toDraft));
      setError(null);
    }
  }, [open, filters]);

  const issues = fieldIssues(error);
  const messagesFor = (index: number, field: string): string[] =>
    issues
      .filter((issue) => issue.field === field && (issue.index === null || issue.index === index))
      .map((issue) => issue.message);
  const hasFieldIssue = drafts.some((_draft, index) =>
    ['name', 'label', 'type', 'options', 'default'].some(
      (field) => messagesFor(index, field).length > 0,
    ),
  );
  const general = hasFieldIssue ? null : formError(error);

  const update = (index: number, patch: Partial<FilterDraft>): void => {
    setDrafts((previous) =>
      previous.map((draft, position) => (position === index ? { ...draft, ...patch } : draft)),
    );
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[calc(100vh-2rem)] max-w-2xl overflow-y-auto">
        <DialogHeader>
          <DialogTitle>编辑筛选</DialogTitle>
          <DialogDescription>
            组件 SQL 里用 $参数名 引用筛选；有值时注入，没有值时该条件不生效。
          </DialogDescription>
        </DialogHeader>

        <div className="flex flex-col gap-3">
          {drafts.length === 0 && (
            <p className="text-xs text-muted-foreground">还没有筛选，点「添加筛选」新建一个。</p>
          )}
          {drafts.map((draft, index) => (
            <fieldset
              // 行没有稳定标识：按位置作为键，删除时整行重排。
              // biome-ignore lint/suspicious/noArrayIndexKey: 筛选草稿没有稳定标识。
              key={`filter-${index}`}
              className="flex flex-col gap-2 rounded-md border border-border p-3"
            >
              <legend className="px-1 text-xs text-muted-foreground">筛选 {index + 1}</legend>
              <div className="grid grid-cols-2 gap-2">
                <div className="flex flex-col gap-1">
                  <label htmlFor={`filter-name-${index}`} className="text-xs text-muted-foreground">
                    参数名
                  </label>
                  <Input
                    id={`filter-name-${index}`}
                    aria-label={`参数名 ${index + 1}`}
                    value={draft.name}
                    aria-invalid={messagesFor(index, 'name').length > 0}
                    onChange={(event) => update(index, { name: event.target.value })}
                  />
                  {messagesFor(index, 'name').map((message) => (
                    <p key={message} className="text-xs text-destructive">
                      {message}
                    </p>
                  ))}
                </div>
                <div className="flex flex-col gap-1">
                  <label
                    htmlFor={`filter-label-${index}`}
                    className="text-xs text-muted-foreground"
                  >
                    显示名
                  </label>
                  <Input
                    id={`filter-label-${index}`}
                    aria-label={`显示名 ${index + 1}`}
                    value={draft.label}
                    aria-invalid={messagesFor(index, 'label').length > 0}
                    onChange={(event) => update(index, { label: event.target.value })}
                  />
                  {messagesFor(index, 'label').map((message) => (
                    <p key={message} className="text-xs text-destructive">
                      {message}
                    </p>
                  ))}
                </div>
                <div className="flex flex-col gap-1">
                  <label htmlFor={`filter-type-${index}`} className="text-xs text-muted-foreground">
                    类型
                  </label>
                  <select
                    id={`filter-type-${index}`}
                    aria-label={`类型 ${index + 1}`}
                    className={selectClass}
                    value={draft.type}
                    onChange={(event) => update(index, { type: event.target.value as FilterType })}
                  >
                    {FILTER_TYPES.map((item) => (
                      <option key={item.value} value={item.value}>
                        {item.label}
                      </option>
                    ))}
                  </select>
                </div>
                <div className="flex flex-col gap-1">
                  <label
                    htmlFor={`filter-default-${index}`}
                    className="text-xs text-muted-foreground"
                  >
                    默认值
                  </label>
                  <Input
                    id={`filter-default-${index}`}
                    aria-label={`默认值 ${index + 1}`}
                    value={draft.default}
                    onChange={(event) => update(index, { default: event.target.value })}
                  />
                </div>
                <div className="col-span-2 flex flex-col gap-1">
                  <label
                    htmlFor={`filter-options-${index}`}
                    className="text-xs text-muted-foreground"
                  >
                    选项（用逗号分隔，留空表示自由输入）
                  </label>
                  <Input
                    id={`filter-options-${index}`}
                    aria-label={`选项 ${index + 1}`}
                    value={draft.options}
                    onChange={(event) => update(index, { options: event.target.value })}
                  />
                </div>
              </div>
              <div>
                <Button
                  variant="ghost"
                  size="sm"
                  aria-label={`删除筛选 ${index + 1}`}
                  onClick={() =>
                    setDrafts((previous) =>
                      previous.filter((_item, position) => position !== index),
                    )
                  }
                >
                  删除这个筛选
                </Button>
              </div>
            </fieldset>
          ))}

          {general && (
            <p role="alert" className="text-xs text-destructive">
              {general}
            </p>
          )}

          <div className="flex items-center gap-2">
            <Button
              variant="secondary"
              size="sm"
              onClick={() => setDrafts((previous) => [...previous, emptyDraft()])}
            >
              添加筛选
            </Button>
            <Button
              size="sm"
              disabled={save.isPending}
              onClick={() =>
                save.mutate(
                  { dashboardId, filters: drafts.map(toFilter) },
                  {
                    onSuccess: () => onOpenChange(false),
                    onError: (cause: unknown) => setError(cause),
                  },
                )
              }
            >
              保存筛选
            </Button>
            <Button variant="ghost" size="sm" onClick={() => onOpenChange(false)}>
              取消
            </Button>
          </div>
        </div>
      </DialogContent>
    </Dialog>
  );
}
