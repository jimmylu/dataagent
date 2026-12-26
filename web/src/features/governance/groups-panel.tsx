import { zodResolver } from '@hookform/resolvers/zod';
import { Plus, Trash2, X } from 'lucide-react';
import { useId, useState } from 'react';
import { useFieldArray, useForm, useFormContext, useFormState, useWatch } from 'react-hook-form';
import type { z } from 'zod';
import { EmptyState } from '@/components/feedback';
import { Button } from '@/components/ui/button';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import type { PolicyDocument } from '@/lib/api';
import { messagesOf } from '@/lib/form-errors';
import { cn } from '@/lib/utils';
import { FieldErrorText, RegisteredInput } from './field';
import { newGroupSchema, newTableSchema } from './policy-schema';

type NewGroupValues = z.infer<typeof newGroupSchema>;
type NewTableValues = z.infer<typeof newTableSchema>;

export interface GroupsPanelProps {
  /** 全部组名，按文档里的顺序。 */
  groupNames: readonly string[];
  /** 当前选中的组（登记给 Genie Code 的选中对象）。 */
  selected: string | null;
  onSelect: (name: string | null) => void;
  onAddGroup: (name: string) => string | null;
  onRemoveGroup: (name: string) => void;
  onAddTable: (group: string, table: string) => string | null;
  onRemoveTable: (group: string, table: string) => void;
}

/** 组与数据规则：每个组的表权限、行过滤与列掩码都在原地编辑，保存时整份交给后端校验。 */
export function GroupsPanel({
  groupNames,
  selected,
  onSelect,
  onAddGroup,
  onRemoveGroup,
  onAddTable,
  onRemoveTable,
}: GroupsPanelProps) {
  const addForm = useForm<NewGroupValues>({
    resolver: zodResolver(newGroupSchema),
    mode: 'onSubmit',
    defaultValues: { name: '' },
  });
  const { control } = useFormContext<PolicyDocument>();
  const users = useWatch({ control, name: 'users' });
  const [deleting, setDeleting] = useState<string | null>(null);
  // 待删除的组现在有哪些成员：他们会随这个组一起被移出。
  const deletingMembers =
    deleting === null
      ? []
      : Object.entries(users)
          .filter(([, user]) => user.groups.includes(deleting))
          .map(([userId]) => userId);

  const add = addForm.handleSubmit((values) => {
    const message = onAddGroup(values.name);
    if (message !== null) {
      addForm.setError('name', { type: 'server', message });
      return;
    }
    addForm.reset({ name: '' });
  });

  return (
    <section aria-label="组" className="flex min-w-0 flex-col gap-3">
      <header className="flex items-center gap-2">
        <h2 className="text-sm font-medium">组</h2>
        <span className="text-xs text-muted-foreground tabular-nums">{groupNames.length} 个</span>
      </header>

      <form onSubmit={add} className="flex flex-wrap items-start gap-2">
        <RegisteredInput
          id="governance-new-group"
          label="组名"
          placeholder="小写字母、数字、下划线或连字符"
          errors={messagesOf(addForm.formState.errors.name)}
          className="w-56"
          {...addForm.register('name')}
        />
        <Button size="sm" type="submit" variant="secondary" className="mt-5">
          添加组
        </Button>
      </form>

      {groupNames.length === 0 ? (
        <EmptyState title="还没有组" description="组决定用户能读哪些表、看到哪些行与列。" />
      ) : (
        groupNames.map((groupName) => (
          <GroupCard
            key={groupName}
            name={groupName}
            selected={selected === groupName}
            onSelect={onSelect}
            onRemove={() => setDeleting(groupName)}
            onAddTable={onAddTable}
            onRemoveTable={onRemoveTable}
          />
        ))
      )}

      <Dialog
        open={deleting !== null}
        onOpenChange={(open) => {
          if (!open) {
            setDeleting(null);
          }
        }}
      >
        <DialogContent>
          <DialogHeader>
            <DialogTitle>删除组 {deleting}</DialogTitle>
            <DialogDescription>
              {deletingMembers.length === 0
                ? '删除后无法恢复。'
                : `删除后无法恢复。仍属于该组的用户（${deletingMembers.join('、')}）会同时被移出这个组，保存后他们的权限按剩余的组重新计算。`}
            </DialogDescription>
          </DialogHeader>
          <div className="flex justify-end gap-2">
            <Button variant="ghost" onClick={() => setDeleting(null)}>
              取消
            </Button>
            <Button
              variant="destructive"
              onClick={() => {
                if (deleting !== null) {
                  onRemoveGroup(deleting);
                }
                setDeleting(null);
              }}
            >
              确认删除
            </Button>
          </div>
        </DialogContent>
      </Dialog>
    </section>
  );
}

interface GroupCardProps {
  name: string;
  selected: boolean;
  onSelect: (name: string | null) => void;
  onRemove: () => void;
  onAddTable: (group: string, table: string) => string | null;
  onRemoveTable: (group: string, table: string) => void;
}

const SECTIONS = ['tables', 'row_filters', 'column_masks'] as const;

function GroupCard({
  name,
  selected,
  onSelect,
  onRemove,
  onAddTable,
  onRemoveTable,
}: GroupCardProps) {
  const { control } = useFormContext<PolicyDocument>();
  const { errors } = useFormState({ control });
  const tables = useWatch({ control, name: `groups.${name}.tables` });
  const filters = useFieldArray({ control, name: `groups.${name}.row_filters` });
  const masks = useFieldArray({ control, name: `groups.${name}.column_masks` });
  const addTableForm = useForm<NewTableValues>({
    resolver: zodResolver(newTableSchema),
    mode: 'onSubmit',
    defaultValues: { table: '' },
  });
  const inputId = useId();
  // 组本身的错误：组名不合法，或某一类规则整体不是列表。
  const groupErrors = errors.groups?.[name];
  const headerErrors = [
    ...messagesOf(groupErrors),
    ...SECTIONS.flatMap((section) => messagesOf(groupErrors?.[section])),
  ];

  const addTable = addTableForm.handleSubmit((values) => {
    const message = onAddTable(name, values.table);
    if (message !== null) {
      addTableForm.setError('table', { type: 'server', message });
      return;
    }
    addTableForm.reset({ table: '' });
  });

  return (
    <section
      aria-label={`组 ${name}`}
      className={cn(
        'flex min-w-0 flex-col rounded-lg border border-border bg-card',
        selected && 'border-ring',
      )}
    >
      <header className="flex items-center gap-2 border-b border-border px-3 py-2">
        <button
          type="button"
          aria-pressed={selected}
          aria-label={`选中组 ${name}`}
          onClick={() => onSelect(selected ? null : name)}
          className={cn(
            'rounded-sm px-1 font-mono text-sm outline-none transition-colors',
            'hover:bg-accent focus-visible:ring-1 focus-visible:ring-ring',
            selected && 'bg-accent',
          )}
        >
          {name}
        </button>
        <span className="text-xs text-muted-foreground tabular-nums">
          {tables.length} 表 · {filters.fields.length} 行过滤 · {masks.fields.length} 列掩码
        </span>
        <Button
          variant="ghost"
          size="icon"
          className="ml-auto"
          aria-label={`删除组 ${name}`}
          onClick={onRemove}
        >
          <Trash2 />
        </Button>
      </header>

      {headerErrors.length > 0 && (
        <div className="border-b border-border px-3 py-1.5">
          <FieldErrorText messages={headerErrors} />
        </div>
      )}

      <div className="flex min-w-0 flex-col gap-3 p-3">
        <div className="flex flex-col gap-1.5">
          <h3 className="text-xs font-medium text-muted-foreground">表权限</h3>
          <div className="flex flex-wrap items-start gap-2">
            {tables.length === 0 ? (
              <span className="text-xs text-muted-foreground">无表权限</span>
            ) : (
              <ul className="flex flex-wrap items-center gap-1">
                {tables.map((item, index) => (
                  <li
                    // biome-ignore lint/suspicious/noArrayIndexKey: 文档里可能有同名表，位置才是这一项的标识。
                    key={`${item}:${index}`}
                    className="inline-flex items-center gap-1 rounded-sm border border-border px-1.5 py-0.5"
                  >
                    <span className="font-mono text-xs">{item}</span>
                    <button
                      type="button"
                      aria-label={`移除表权限 ${item}`}
                      onClick={() => onRemoveTable(name, item)}
                      className="rounded-sm text-muted-foreground outline-none transition-colors hover:text-foreground focus-visible:ring-1 focus-visible:ring-ring"
                    >
                      <X className="size-3" />
                    </button>
                  </li>
                ))}
              </ul>
            )}
            <form onSubmit={addTable} className="flex items-start gap-1">
              <RegisteredInput
                id={`${inputId}-table`}
                label={`为组 ${name} 添加表权限`}
                hiddenLabel
                placeholder="表名或通配，如 sales.*"
                errors={messagesOf(addTableForm.formState.errors.table)}
                className="w-56"
                {...addTableForm.register('table')}
              />
              <Button size="sm" type="submit" variant="secondary">
                添加表权限
              </Button>
            </form>
          </div>
          {tables.map((_item, index) => (
            <FieldErrorText
              // biome-ignore lint/suspicious/noArrayIndexKey: 错误按位置对应到每一项表权限。
              key={index}
              messages={messagesOf(groupErrors?.tables?.[index])}
            />
          ))}
        </div>

        <div className="flex flex-col gap-1.5">
          <h3 className="text-xs font-medium text-muted-foreground">行过滤</h3>
          {filters.fields.length === 0 && (
            <span className="text-xs text-muted-foreground">无行过滤</span>
          )}
          {filters.fields.map((rule, index) => (
            <RowFilterRow
              key={rule.id}
              group={name}
              index={index}
              onRemove={() => filters.remove(index)}
            />
          ))}
          <Button
            size="sm"
            variant="ghost"
            className="self-start"
            onClick={() => filters.append({ table: '', sql: '' })}
          >
            <Plus />
            添加行过滤
          </Button>
        </div>

        <div className="flex flex-col gap-1.5">
          <h3 className="text-xs font-medium text-muted-foreground">列掩码</h3>
          {masks.fields.length === 0 && (
            <span className="text-xs text-muted-foreground">无列掩码</span>
          )}
          {masks.fields.map((mask, index) => (
            <ColumnMaskRow
              key={mask.id}
              group={name}
              index={index}
              onRemove={() => masks.remove(index)}
            />
          ))}
          <Button
            size="sm"
            variant="ghost"
            className="self-start"
            onClick={() => masks.append({ table: '', column: '', sql: '' })}
          >
            <Plus />
            添加列掩码
          </Button>
        </div>
      </div>
    </section>
  );
}

interface RuleRowProps {
  group: string;
  index: number;
  onRemove: () => void;
}

function RowFilterRow({ group, index, onRemove }: RuleRowProps) {
  const { control, register } = useFormContext<PolicyDocument>();
  const { errors } = useFormState({ control });
  const id = useId();
  const itemErrors = errors.groups?.[group]?.row_filters?.[index];
  const position = index + 1;
  return (
    <div className="flex min-w-0 flex-col gap-1">
      <div className="grid grid-cols-[minmax(8rem,12rem)_minmax(0,1fr)_auto] items-start gap-2">
        <RegisteredInput
          id={`${id}-table`}
          label={`行过滤 ${position} 的表`}
          hiddenLabel
          placeholder="表名"
          errors={messagesOf(itemErrors?.table)}
          {...register(`groups.${group}.row_filters.${index}.table`)}
        />
        <RegisteredInput
          id={`${id}-sql`}
          label={`行过滤 ${position} 的 SQL`}
          hiddenLabel
          mono
          placeholder="SQL 表达式，如 region = 'east'"
          errors={messagesOf(itemErrors?.sql)}
          {...register(`groups.${group}.row_filters.${index}.sql`)}
        />
        <Button
          variant="ghost"
          size="icon"
          aria-label={`移除行过滤 ${position}`}
          onClick={onRemove}
        >
          <Trash2 />
        </Button>
      </div>
      <FieldErrorText messages={messagesOf(itemErrors)} />
    </div>
  );
}

function ColumnMaskRow({ group, index, onRemove }: RuleRowProps) {
  const { control, register } = useFormContext<PolicyDocument>();
  const { errors } = useFormState({ control });
  const id = useId();
  const itemErrors = errors.groups?.[group]?.column_masks?.[index];
  const position = index + 1;
  return (
    <div className="flex min-w-0 flex-col gap-1">
      <div className="grid grid-cols-[minmax(8rem,12rem)_minmax(6rem,10rem)_minmax(0,1fr)_auto] items-start gap-2">
        <RegisteredInput
          id={`${id}-table`}
          label={`列掩码 ${position} 的表`}
          hiddenLabel
          placeholder="表名"
          errors={messagesOf(itemErrors?.table)}
          {...register(`groups.${group}.column_masks.${index}.table`)}
        />
        <RegisteredInput
          id={`${id}-column`}
          label={`列掩码 ${position} 的列`}
          hiddenLabel
          placeholder="列名"
          errors={messagesOf(itemErrors?.column)}
          {...register(`groups.${group}.column_masks.${index}.column`)}
        />
        <RegisteredInput
          id={`${id}-sql`}
          label={`列掩码 ${position} 的表达式`}
          hiddenLabel
          mono
          placeholder="SQL 表达式，如 '***'"
          errors={messagesOf(itemErrors?.sql)}
          {...register(`groups.${group}.column_masks.${index}.sql`)}
        />
        <Button
          variant="ghost"
          size="icon"
          aria-label={`移除列掩码 ${position}`}
          onClick={onRemove}
        >
          <Trash2 />
        </Button>
      </div>
      <FieldErrorText messages={messagesOf(itemErrors)} />
    </div>
  );
}
