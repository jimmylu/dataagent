import type { ReactNode } from 'react';
import { Button } from '@/components/ui/button';
import { isApiError, isIdentityError } from '@/lib/api';
import { cn } from '@/lib/utils';

export interface ErrorStateProps {
  error: unknown;
  onRetry?: () => void;
  /** 覆盖按错误类型推断的标题。 */
  title?: string;
  /** 额外的操作入口，例如身份无效时的身份切换器。 */
  action?: ReactNode;
  className?: string;
}

function describeError(error: unknown): { title: string; message: string } {
  if (isIdentityError(error)) {
    return {
      title: '身份无效',
      message: '服务端不认识当前身份，请切换到其他演示用户后重试。',
    };
  }
  if (isApiError(error) && error.status === 403) {
    return { title: '无权访问', message: error.message };
  }
  return {
    title: '加载失败',
    message: error instanceof Error ? error.message : String(error),
  };
}

/** 局部错误呈现：只占出错的那一块区域，带重试入口。 */
export function ErrorState({ error, onRetry, title, action, className }: ErrorStateProps) {
  const described = describeError(error);
  return (
    <div
      role="alert"
      data-slot="error-state"
      className={cn(
        'flex flex-col items-start gap-2 rounded-md border border-destructive/40 bg-destructive/5 px-4 py-3',
        className,
      )}
    >
      <p className="text-sm font-medium text-foreground">{title ?? described.title}</p>
      <p className="text-xs text-muted-foreground">{described.message}</p>
      {(onRetry || action) && (
        <div className="flex items-center gap-2">
          {onRetry && (
            <Button size="sm" variant="secondary" onClick={onRetry}>
              重试
            </Button>
          )}
          {action}
        </div>
      )}
    </div>
  );
}
