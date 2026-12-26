import { type FormEvent, useState } from 'react';
import { Button } from '@/components/ui/button';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { isApiError, type SavedQuery } from '@/lib/api';
import { fieldErrorText } from './field-errors';
import { useCreateQuery } from './queries';

export interface SaveDialogProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** 要保存的 SQL：当前编辑器里的内容。 */
  sql: string;
  /** 当前打开的查询属于另一个身份：不能覆盖，只能另存为新查询。 */
  foreignSource?: SavedQuery | null;
  onSaved: (saved: SavedQuery) => void;
}

/** 保存为新查询：输入名称后保存；名称重复或校验失败时留在对话框里并说明原因。 */
export function SaveDialog({ open, onOpenChange, sql, foreignSource, onSaved }: SaveDialogProps) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="max-w-md">
        {/* 关闭时内容卸载，所以每次打开都是干净的表单。 */}
        <SaveForm
          sql={sql}
          foreignSource={foreignSource}
          onSaved={onSaved}
          onCancel={() => onOpenChange(false)}
        />
      </DialogContent>
    </Dialog>
  );
}

interface SaveFormProps {
  sql: string;
  foreignSource?: SavedQuery | null;
  onSaved: (saved: SavedQuery) => void;
  onCancel: () => void;
}

function SaveForm({ sql, foreignSource, onSaved, onCancel }: SaveFormProps) {
  const create = useCreateQuery();
  const [name, setName] = useState('');
  const nameError = fieldErrorText(create.error, 'name');
  const duplicateError =
    isApiError(create.error) && create.error.code === 'NAME_TAKEN' ? create.error : null;

  const submit = (event: FormEvent): void => {
    event.preventDefault();
    create.mutate({ name, sql }, { onSuccess: onSaved });
  };

  return (
    <form onSubmit={submit} className="flex flex-col gap-4">
      <DialogHeader>
        <DialogTitle>保存为新查询</DialogTitle>
        <DialogDescription>给这段 SQL 起一个名字，保存后可以在左侧列表里打开它。</DialogDescription>
      </DialogHeader>

      {foreignSource && (
        <p className="rounded-md border border-border bg-muted/40 px-3 py-2 text-xs text-muted-foreground">
          「{foreignSource.name}」由 {foreignSource.owner}{' '}
          保存，你不能覆盖它；保存后会创建一条属于你的新查询。
        </p>
      )}

      <div className="flex flex-col gap-1.5">
        <label htmlFor="save-query-name" className="text-xs font-medium text-muted-foreground">
          查询名称
        </label>
        <Input
          id="save-query-name"
          value={name}
          onChange={(event) => setName(event.target.value)}
          aria-invalid={nameError ? true : undefined}
          aria-describedby={nameError ? 'save-query-name-error' : undefined}
        />
        {nameError && (
          <p id="save-query-name-error" className="text-xs text-destructive">
            {nameError}
          </p>
        )}
      </div>

      {duplicateError && (
        <div
          role="alert"
          className="flex flex-col gap-1 rounded-md border border-destructive/40 bg-destructive/5 px-3 py-2"
        >
          <p className="text-sm font-medium text-foreground">名称重复</p>
          <p className="text-xs text-muted-foreground">{duplicateError.message}</p>
        </div>
      )}

      <div className="flex justify-end gap-2">
        <Button type="button" variant="ghost" onClick={onCancel}>
          取消
        </Button>
        <Button type="submit" disabled={create.isPending}>
          {create.isPending ? '保存中…' : '保存'}
        </Button>
      </div>
    </form>
  );
}
