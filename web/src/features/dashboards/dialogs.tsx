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
import { formError, issuesOfField } from './errors';

export interface NameDialogProps {
  open: boolean;
  title: string;
  description: string;
  label: string;
  initialValue?: string;
  submitLabel: string;
  pending: boolean;
  /** 保存失败时的错误；字段级错误显示在输入框下，其余显示在表单上。 */
  error: unknown;
  onSubmit: (value: string) => void;
  onOpenChange: (open: boolean) => void;
}

/** 新建与重命名共用的名称对话框。 */
export function NameDialog({
  open,
  title,
  description,
  label,
  initialValue = '',
  submitLabel,
  pending,
  error,
  onSubmit,
  onOpenChange,
}: NameDialogProps) {
  const [value, setValue] = useState(initialValue);

  useEffect(() => {
    if (open) {
      setValue(initialValue);
    }
  }, [open, initialValue]);

  const issues = issuesOfField(error, 'title');
  const general = issues.length === 0 ? formError(error) : null;

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
          <DialogDescription>{description}</DialogDescription>
        </DialogHeader>
        <form
          className="flex flex-col gap-3"
          onSubmit={(event) => {
            event.preventDefault();
            onSubmit(value.trim());
          }}
        >
          <div className="flex flex-col gap-1">
            <label htmlFor="dashboard-name" className="text-xs text-muted-foreground">
              {label}
            </label>
            <Input
              id="dashboard-name"
              value={value}
              autoFocus
              aria-invalid={issues.length > 0}
              aria-describedby={issues.length > 0 ? 'dashboard-name-error' : undefined}
              onChange={(event) => setValue(event.target.value)}
            />
            {issues.length > 0 && (
              <p id="dashboard-name-error" className="text-xs text-destructive">
                {issues.join('；')}
              </p>
            )}
          </div>
          {general && (
            <p role="alert" className="text-xs text-destructive">
              {general}
            </p>
          )}
          <div className="flex items-center gap-2">
            <Button type="submit" disabled={pending}>
              {submitLabel}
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

export interface ConfirmDialogProps {
  open: boolean;
  title: string;
  description: string;
  confirmLabel?: string;
  pending?: boolean;
  error?: unknown;
  onConfirm: () => void;
  onOpenChange: (open: boolean) => void;
}

/** 删除类操作的确认对话框：默认焦点落在「取消」上。 */
export function ConfirmDialog({
  open,
  title,
  description,
  confirmLabel = '确认删除',
  pending = false,
  error,
  onConfirm,
  onOpenChange,
}: ConfirmDialogProps) {
  const general = formError(error);
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
          <DialogDescription>{description}</DialogDescription>
        </DialogHeader>
        {general && (
          <p role="alert" className="text-xs text-destructive">
            {general}
          </p>
        )}
        <div className="flex items-center gap-2">
          <Button type="button" variant="ghost" autoFocus onClick={() => onOpenChange(false)}>
            取消
          </Button>
          <Button type="button" variant="destructive" disabled={pending} onClick={onConfirm}>
            {confirmLabel}
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  );
}
