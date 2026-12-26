import { useController, useFormContext, useFormState } from 'react-hook-form';
import { useTablesQuery } from '@/app/queries';
import { ErrorState, LoadingState } from '@/components/feedback';
import type { AgentDefinition } from '@/lib/api';
import { messagesUnder } from '@/lib/form-errors';
import { Section } from './fields';

/** 表：从数据目录多选；定义里有、目录里没有的表照样列出，标为不存在。 */
export function TablesSection() {
  const { control } = useFormContext<AgentDefinition>();
  const { errors } = useFormState({ control });
  // 多选的值是一个有序数组：勾选追加到末尾，取消只去掉这一项，保存时顺序不被打乱。
  const { field } = useController<AgentDefinition, 'tables'>({ control, name: 'tables' });
  const catalog = useTablesQuery();
  const known = new Map((catalog.data ?? []).map((item) => [item.name, item]));
  const tables = field.value ?? [];
  const names = [...new Set([...(catalog.data ?? []).map((item) => item.name), ...tables])];
  const issues = messagesUnder(errors.tables);

  const toggle = (name: string, checked: boolean): void => {
    field.onChange(checked ? [...tables, name] : tables.filter((table) => table !== name));
  };

  return (
    <Section title="表" description="agent 可以查询的表，至少一张。">
      <fieldset className="flex min-w-0 flex-col gap-1">
        <legend className="text-xs font-medium text-muted-foreground">表</legend>
        {catalog.isPending && <LoadingState variant="list" rows={3} />}
        {catalog.isError && (
          <ErrorState
            error={catalog.error}
            onRetry={() => {
              void catalog.refetch();
            }}
          />
        )}
        {catalog.isSuccess && (
          <ul className="flex flex-col">
            {names.map((name) => (
              <li key={name}>
                <label className="flex h-row items-center gap-2 rounded-sm px-1 hover:bg-accent">
                  <input
                    type="checkbox"
                    className="accent-foreground"
                    checked={tables.includes(name)}
                    onChange={(event) => toggle(name, event.target.checked)}
                  />
                  <span className="font-mono text-xs text-foreground">{name}</span>
                  <span className="truncate text-xs text-muted-foreground">
                    {known.get(name)?.comment ?? (known.has(name) ? '' : '目录中不存在')}
                  </span>
                </label>
              </li>
            ))}
          </ul>
        )}
        {issues.length > 0 && (
          <p role="alert" className="text-xs text-destructive">
            {issues.join('；')}
          </p>
        )}
      </fieldset>
    </Section>
  );
}
