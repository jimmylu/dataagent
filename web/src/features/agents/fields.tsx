import type * as React from 'react';
import type { ReactNode } from 'react';
import { Button } from '@/components/ui/button';
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from '@/components/ui/card';
import { cn } from '@/lib/utils';

/** 构建器表单的基础件：带标签与字段级错误的字段、多行文本、卡片式分区与可删除的条目。 */

export interface FieldControlProps {
  id: string;
  'aria-describedby': string | undefined;
  'aria-invalid': boolean;
}

export interface FieldProps {
  /** 可见的标签文字。 */
  label: string;
  /** 控件的 id，页面内唯一。 */
  name: string;
  errors?: readonly string[];
  hint?: string;
  children: (control: FieldControlProps) => ReactNode;
}

/** 一个字段：标签、控件、提示与字段级错误；错误通过 aria-describedby 关联到控件。 */
export function Field({ label, name, errors = [], hint, children }: FieldProps) {
  const errorId = errors.length > 0 ? `${name}-error` : undefined;
  const hintId = hint ? `${name}-hint` : undefined;
  const describedBy = [errorId, hintId].filter(Boolean).join(' ') || undefined;
  return (
    <div className="flex min-w-0 flex-col gap-1">
      <label htmlFor={name} className="text-xs font-medium text-muted-foreground">
        {label}
      </label>
      {children({ id: name, 'aria-describedby': describedBy, 'aria-invalid': errors.length > 0 })}
      {hint && (
        <p id={hintId} className="text-xs text-muted-foreground">
          {hint}
        </p>
      )}
      {errors.length > 0 && (
        <p id={errorId} role="alert" className="text-xs text-destructive">
          {errors.join('；')}
        </p>
      )}
    </div>
  );
}

export function TextArea({ className, ...props }: React.ComponentProps<'textarea'>) {
  return (
    <textarea
      data-slot="textarea"
      className={cn(
        'flex min-h-16 w-full rounded-md border border-input bg-transparent px-2.5 py-1.5 text-sm leading-relaxed text-foreground',
        'placeholder:text-muted-foreground',
        'outline-none focus-visible:border-ring focus-visible:ring-1 focus-visible:ring-ring',
        'disabled:cursor-not-allowed disabled:opacity-50',
        className,
      )}
      {...props}
    />
  );
}

export interface SectionProps {
  title: string;
  description?: string;
  action?: ReactNode;
  children: ReactNode;
}

/** 表单的一个分区：细边框卡片，标题行右侧放该分区的操作。 */
export function Section({ title, description, action, children }: SectionProps) {
  return (
    <Card>
      <CardHeader className="flex-row items-center gap-3">
        <div className="flex min-w-0 flex-col gap-1">
          <CardTitle>{title}</CardTitle>
          {description && <CardDescription>{description}</CardDescription>}
        </div>
        {action && <div className="ml-auto shrink-0">{action}</div>}
      </CardHeader>
      <CardContent className="flex flex-col gap-3">{children}</CardContent>
    </Card>
  );
}

export interface ItemBoxProps {
  title: string;
  removeLabel: string;
  onRemove: () => void;
  children: ReactNode;
}

/** 列表里的一条：标题行带删除入口，下面是它的字段。 */
export function ItemBox({ title, removeLabel, onRemove, children }: ItemBoxProps) {
  return (
    <div className="flex flex-col gap-2 rounded-md border border-border p-3">
      <div className="flex items-center gap-2">
        <span className="text-xs font-medium text-muted-foreground">{title}</span>
        <Button
          variant="ghost"
          size="sm"
          className="ml-auto"
          aria-label={removeLabel}
          onClick={onRemove}
        >
          删除
        </Button>
      </div>
      {children}
    </div>
  );
}

export interface ErrorBannerProps {
  title: string;
  message: string;
}

/** 写操作失败的整体说明；字段级错误另在各字段下显示。 */
export function ErrorBanner({ title, message }: ErrorBannerProps) {
  return (
    <div
      role="alert"
      data-slot="error-banner"
      className="flex flex-col gap-1 rounded-md border border-destructive/40 bg-destructive/5 px-4 py-3"
    >
      <p className="text-sm font-medium text-foreground">{title}</p>
      <p className="text-xs text-muted-foreground">{message}</p>
    </div>
  );
}
