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
import type { DashboardWidget, WidgetType } from '@/lib/api';
import { selectClass, textareaClass } from './controls';
import { fieldIssues, formError, missingMappingFields } from './errors';
import { useAddWidget, useUpdateWidget } from './queries';
import { WIDGET_TYPE_LABELS } from './widget-view';

interface MappingField {
  field: string;
  label: string;
}

/** 每种组件类型要画的字段；与后端 `REQUIRED_MAPPING` 一致。 */
export const MAPPING_FIELDS: Record<WidgetType, readonly MappingField[]> = {
  table: [],
  bar: [
    { field: 'x', label: '分类轴字段（x）' },
    { field: 'y', label: '数值字段（y）' },
  ],
  line: [
    { field: 'x', label: '分类轴字段（x）' },
    { field: 'y', label: '数值字段（y）' },
  ],
  area: [
    { field: 'x', label: '分类轴字段（x）' },
    { field: 'y', label: '数值字段（y）' },
  ],
  pie: [
    { field: 'category', label: '分类字段' },
    { field: 'value', label: '数值字段' },
  ],
  metric: [{ field: 'value', label: '数值字段' }],
};

const WIDGET_TYPES = Object.keys(MAPPING_FIELDS) as WidgetType[];

export interface WidgetDialogProps {
  open: boolean;
  dashboardId: string;
  /** null 表示添加新组件。 */
  widget: DashboardWidget | null;
  onOpenChange: (open: boolean) => void;
}

/** 添加与修改组件的对话框：标题、类型、SQL 与随类型变化的字段映射。 */
export function WidgetDialog({ open, dashboardId, widget, onOpenChange }: WidgetDialogProps) {
  const [title, setTitle] = useState('');
  const [type, setType] = useState<WidgetType>('bar');
  const [sql, setSql] = useState('');
  const [mapping, setMapping] = useState<Record<string, string>>({});
  const [localIssues, setLocalIssues] = useState<Record<string, string[]>>({});
  const [error, setError] = useState<unknown>(null);
  const add = useAddWidget();
  const update = useUpdateWidget();

  useEffect(() => {
    if (!open) {
      return;
    }
    setTitle(widget?.title ?? '');
    setType(widget?.type ?? 'bar');
    setSql(widget?.sql ?? '');
    setMapping(widget?.mapping ?? {});
    setLocalIssues({});
    setError(null);
  }, [open, widget]);

  const backendIssues = fieldIssues(error);
  const missingFromBackend = missingMappingFields(error);
  const messagesFor = (field: string): string[] => {
    if (localIssues[field]) {
      return localIssues[field];
    }
    const messages = backendIssues
      .filter((issue) => issue.field === field)
      .map((issue) => issue.message);
    if (missingFromBackend.includes(field)) {
      messages.push('组件缺少这个字段映射');
    }
    return messages;
  };

  const mappingFields = MAPPING_FIELDS[type];
  const fieldNames = ['title', 'type', 'sql', ...mappingFields.map((item) => item.field)];
  const hasFieldIssue = fieldNames.some((field) => messagesFor(field).length > 0);
  const general = hasFieldIssue ? null : formError(error);

  const submit = (event: React.FormEvent): void => {
    event.preventDefault();
    const missing = mappingFields.filter((item) => !(mapping[item.field] ?? '').trim());
    if (missing.length > 0) {
      // 字段映射不完整：提示缺少的字段，不保存。
      setLocalIssues(
        Object.fromEntries(missing.map((item) => [item.field, [`请填写${item.label}`]])),
      );
      return;
    }
    setLocalIssues({});
    const cleaned: Record<string, string> = {};
    for (const item of mappingFields) {
      cleaned[item.field] = (mapping[item.field] ?? '').trim();
    }
    const onError = (cause: unknown): void => setError(cause);
    if (widget) {
      update.mutate(
        { dashboardId, widgetId: widget.id, patch: { title, type, sql, mapping: cleaned } },
        { onSuccess: () => onOpenChange(false), onError },
      );
      return;
    }
    add.mutate(
      { dashboardId, input: { title, type, sql, mapping: cleaned } },
      { onSuccess: () => onOpenChange(false), onError },
    );
  };

  const pending = add.isPending || update.isPending;

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-h-[calc(100vh-2rem)] overflow-y-auto">
        <DialogHeader>
          <DialogTitle>{widget ? '修改组件' : '添加组件'}</DialogTitle>
          <DialogDescription>组件查询是单条只读查询；仪表盘筛选用 $参数名 引用。</DialogDescription>
        </DialogHeader>
        <form className="flex flex-col gap-3" onSubmit={submit}>
          <div className="flex flex-col gap-1">
            <label htmlFor="widget-title" className="text-xs text-muted-foreground">
              标题
            </label>
            <Input
              id="widget-title"
              value={title}
              autoFocus
              aria-invalid={messagesFor('title').length > 0}
              aria-describedby={messagesFor('title').length > 0 ? 'widget-title-error' : undefined}
              onChange={(event) => setTitle(event.target.value)}
            />
            {messagesFor('title').length > 0 && (
              <p id="widget-title-error" className="text-xs text-destructive">
                {messagesFor('title').join('；')}
              </p>
            )}
          </div>

          <div className="flex flex-col gap-1">
            <label htmlFor="widget-type" className="text-xs text-muted-foreground">
              类型
            </label>
            <select
              id="widget-type"
              className={selectClass}
              value={type}
              aria-invalid={messagesFor('type').length > 0}
              aria-describedby={messagesFor('type').length > 0 ? 'widget-type-error' : undefined}
              onChange={(event) => {
                setType(event.target.value as WidgetType);
                setLocalIssues({});
              }}
            >
              {WIDGET_TYPES.map((item) => (
                <option key={item} value={item}>
                  {WIDGET_TYPE_LABELS[item]}
                </option>
              ))}
            </select>
            {messagesFor('type').length > 0 && (
              <p id="widget-type-error" className="text-xs text-destructive">
                {messagesFor('type').join('；')}
              </p>
            )}
          </div>

          <div className="flex flex-col gap-1">
            <label htmlFor="widget-sql" className="text-xs text-muted-foreground">
              SQL
            </label>
            <textarea
              id="widget-sql"
              className={textareaClass}
              value={sql}
              spellCheck={false}
              aria-invalid={messagesFor('sql').length > 0}
              aria-describedby={messagesFor('sql').length > 0 ? 'widget-sql-error' : undefined}
              onChange={(event) => setSql(event.target.value)}
            />
            {messagesFor('sql').length > 0 && (
              <p id="widget-sql-error" className="text-xs text-destructive">
                {messagesFor('sql').join('；')}
              </p>
            )}
          </div>

          {mappingFields.map((item) => {
            const id = `widget-mapping-${item.field}`;
            const messages = messagesFor(item.field);
            return (
              <div key={item.field} className="flex flex-col gap-1">
                <label htmlFor={id} className="text-xs text-muted-foreground">
                  {item.label}
                </label>
                <Input
                  id={id}
                  value={mapping[item.field] ?? ''}
                  aria-invalid={messages.length > 0}
                  aria-describedby={messages.length > 0 ? `${id}-error` : undefined}
                  onChange={(event) => {
                    const value = event.target.value;
                    setMapping((previous) => ({ ...previous, [item.field]: value }));
                    setLocalIssues((previous) => {
                      if (!previous[item.field]) {
                        return previous;
                      }
                      const next = { ...previous };
                      delete next[item.field];
                      return next;
                    });
                  }}
                />
                {messages.length > 0 && (
                  <p id={`${id}-error`} className="text-xs text-destructive">
                    {messages.join('；')}
                  </p>
                )}
              </div>
            );
          })}

          {general && (
            <p role="alert" className="text-xs text-destructive">
              {general}
            </p>
          )}

          <div className="flex items-center gap-2">
            <Button type="submit" disabled={pending}>
              保存组件
            </Button>
            <Button type="button" variant="ghost" onClick={() => onOpenChange(false)}>
              取消
            </Button>
          </div>
        </form>
      </DialogContent>
    </Dialog>
  );
}
