import { zodResolver } from '@hookform/resolvers/zod';
import { Trash2 } from 'lucide-react';
import { useState } from 'react';
import { useForm, useFormContext, useFormState, useWatch } from 'react-hook-form';
import type { z } from 'zod';
import { type DataColumn, DataTable } from '@/components/data/data-table';
import { EmptyState } from '@/components/feedback';
import { Button } from '@/components/ui/button';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import type { PolicyDocument, PolicyUser } from '@/lib/api';
import { messagesOf, messagesUnder } from '@/lib/form-errors';
import { FieldErrorText, GroupToggle, RegisteredInput } from './field';
import { newUserSchema } from './policy-schema';

type UserEntry = [string, PolicyUser];
type NewUserValues = z.infer<typeof newUserSchema>;

export interface UsersPanelProps {
  /** 全部组名，按文档里的顺序。 */
  groups: readonly string[];
  onAddUser: (userId: string, groups: readonly string[]) => string | null;
  onRemoveUser: (userId: string) => void;
  onChangeGroups: (userId: string, groups: readonly string[]) => void;
}

/** 用户及其所属组：勾选即改所属组，删除需要确认；新增用户时选好所属组。 */
export function UsersPanel({ groups, onAddUser, onRemoveUser, onChangeGroups }: UsersPanelProps) {
  const { control } = useFormContext<PolicyDocument>();
  const { errors } = useFormState({ control });
  const users = useWatch({ control, name: 'users' });
  const addForm = useForm<NewUserValues>({
    resolver: zodResolver(newUserSchema),
    mode: 'onSubmit',
    defaultValues: { name: '', groups: [] },
  });
  const selected = useWatch({ control: addForm.control, name: 'groups' });
  const [deleting, setDeleting] = useState<string | null>(null);

  const entries = Object.entries(users);
  // 组被删掉之后，仍属于它的用户在这里显示为警示样式，取消勾选即可移出。
  const rowGroups = (member: readonly string[]): string[] => [
    ...groups,
    ...member.filter((group) => !groups.includes(group)),
  ];

  const add = addForm.handleSubmit((values) => {
    const message = onAddUser(values.name, values.groups);
    if (message !== null) {
      addForm.setError('name', { type: 'server', message });
      return;
    }
    addForm.reset({ name: '', groups: [] });
  });

  const columns: DataColumn<UserEntry>[] = [
    {
      key: 'user',
      header: '用户',
      cell: ([userId]) => <span className="font-mono">{userId}</span>,
    },
    {
      key: 'groups',
      header: '所属组',
      cell: ([userId, user]) => (
        <div className="flex flex-col gap-1">
          <div className="flex flex-wrap items-center gap-1">
            {rowGroups(user.groups).map((group) => (
              <GroupToggle
                key={group}
                group={group}
                prefix={`${userId} 所属组`}
                missing={!groups.includes(group)}
                checked={user.groups.includes(group)}
                onChange={(checked) =>
                  onChangeGroups(
                    userId,
                    checked
                      ? [...user.groups, group]
                      : user.groups.filter((item) => item !== group),
                  )
                }
              />
            ))}
            {groups.length === 0 && (
              <span className="text-xs text-muted-foreground">还没有组，先在下方添加组</span>
            )}
          </div>
          <FieldErrorText messages={messagesUnder(errors.users?.[userId])} />
        </div>
      ),
    },
    {
      key: 'actions',
      header: '操作',
      cell: ([userId]) => (
        <Button
          variant="ghost"
          size="icon"
          aria-label={`删除用户 ${userId}`}
          onClick={() => setDeleting(userId)}
        >
          <Trash2 />
        </Button>
      ),
    },
  ];

  return (
    <section aria-label="用户" className="flex min-w-0 flex-col gap-2">
      <header className="flex items-center gap-2">
        <h2 className="text-sm font-medium">用户</h2>
        <span className="text-xs text-muted-foreground tabular-nums">{entries.length} 人</span>
      </header>

      {entries.length === 0 ? (
        <EmptyState title="还没有用户" description="添加一个用户，并选择它所属的组。" />
      ) : (
        <DataTable columns={columns} rows={entries} getRowKey={([userId]) => userId} />
      )}

      <form onSubmit={add} className="flex flex-wrap items-start gap-2">
        <RegisteredInput
          id="governance-new-user"
          label="用户名"
          placeholder="小写字母、数字、下划线或连字符"
          errors={messagesOf(addForm.formState.errors.name)}
          className="w-56"
          {...addForm.register('name')}
        />
        <fieldset className="flex flex-wrap items-center gap-1 pt-5">
          <legend className="sr-only">新用户所属组</legend>
          {groups.map((group) => (
            <GroupToggle
              key={group}
              group={group}
              prefix="新用户所属组"
              checked={selected.includes(group)}
              onChange={(checked) =>
                addForm.setValue(
                  'groups',
                  checked ? [...selected, group] : selected.filter((item) => item !== group),
                )
              }
            />
          ))}
        </fieldset>
        <Button size="sm" type="submit" variant="secondary" className="mt-5">
          添加用户
        </Button>
      </form>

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
            <DialogTitle>删除用户 {deleting}</DialogTitle>
            <DialogDescription>
              删除后该用户不再拥有任何数据权限，且无法恢复。保存后才会生效。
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
                  onRemoveUser(deleting);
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
