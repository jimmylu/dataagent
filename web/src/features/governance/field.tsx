import type * as React from 'react';
import type { ReactNode } from 'react';
import { Input } from '@/components/ui/input';
import { cn } from '@/lib/utils';

export interface FieldErrorTextProps {
  id?: string;
  messages: readonly string[];
}

/** 字段下方的错误说明；没有错误时不占位。 */
export function FieldErrorText({ id, messages }: FieldErrorTextProps) {
  if (messages.length === 0) {
    return null;
  }
  return (
    <p id={id} className="text-xs leading-snug text-destructive">
      {messages.join('；')}
    </p>
  );
}

interface FieldShellProps {
  id: string;
  label: string;
  errors: readonly string[];
  hiddenLabel: boolean;
  className?: string;
  children: (state: { invalid: boolean; errorId: string }) => ReactNode;
}

/** 输入框的外壳：标签、输入框与字段下方的错误说明。 */
function FieldShell({ id, label, errors, hiddenLabel, className, children }: FieldShellProps) {
  const errorId = `${id}-error`;
  const invalid = errors.length > 0;
  return (
    <div className={cn('flex min-w-0 flex-col gap-1', className)}>
      <label
        htmlFor={id}
        className={hiddenLabel ? 'sr-only' : 'text-xs font-medium text-muted-foreground'}
      >
        {label}
      </label>
      {children({ invalid, errorId })}
      <FieldErrorText id={errorId} messages={errors} />
    </div>
  );
}

export interface LabelledInputProps {
  id: string;
  label: string;
  value: string;
  onChange: (value: string) => void;
  /** 字段上的错误；非空时输入框标为无效并指向错误说明。 */
  errors?: readonly string[];
  /** 标签只给辅助技术读（列标题或旁边的按钮已经说明了它是什么）。 */
  hiddenLabel?: boolean;
  mono?: boolean;
  type?: 'text' | 'number';
  placeholder?: string;
  list?: string;
  className?: string;
}

/** 带真实 <label> 的受控输入框：标签可见或只读给辅助技术，错误与输入框关联。 */
export function LabelledInput({
  id,
  label,
  value,
  onChange,
  errors = [],
  hiddenLabel = false,
  mono = false,
  type = 'text',
  placeholder,
  list,
  className,
}: LabelledInputProps) {
  return (
    <FieldShell
      id={id}
      label={label}
      errors={errors}
      hiddenLabel={hiddenLabel}
      className={className}
    >
      {({ invalid, errorId }) => (
        <Input
          id={id}
          type={type}
          value={value}
          placeholder={placeholder}
          list={list}
          aria-invalid={invalid || undefined}
          aria-describedby={invalid ? errorId : undefined}
          onChange={(event) => onChange(event.target.value)}
          className={cn(mono && 'font-mono', invalid && 'border-destructive')}
        />
      )}
    </FieldShell>
  );
}

export interface RegisteredInputProps extends Omit<React.ComponentProps<'input'>, 'id'> {
  id: string;
  label: string;
  /** 字段上的错误；非空时输入框标为无效并指向错误说明。 */
  errors?: readonly string[];
  /** 标签只给辅助技术读（列标题或旁边的按钮已经说明了它是什么）。 */
  hiddenLabel?: boolean;
  mono?: boolean;
}

/**
 * 交给 React Hook Form 登记的输入框：其余属性（name、onChange、onBlur、ref）原样传给输入框。
 */
export function RegisteredInput({
  id,
  label,
  errors = [],
  hiddenLabel = false,
  mono = false,
  className,
  ...props
}: RegisteredInputProps) {
  return (
    <FieldShell
      id={id}
      label={label}
      errors={errors}
      hiddenLabel={hiddenLabel}
      className={className}
    >
      {({ invalid, errorId }) => (
        <Input
          id={id}
          aria-invalid={invalid}
          aria-describedby={invalid ? errorId : undefined}
          className={cn(mono && 'font-mono', invalid && 'border-destructive')}
          {...props}
        />
      )}
    </FieldShell>
  );
}

export interface LabelledSelectProps {
  id: string;
  label: string;
  value: string;
  onChange: (value: string) => void;
  options: readonly { value: string; label: string }[];
  className?: string;
}

/** 带真实 <label> 的原生下拉框，样式与 Input 一致。 */
export function LabelledSelect({
  id,
  label,
  value,
  onChange,
  options,
  className,
}: LabelledSelectProps) {
  return (
    <div className={cn('flex min-w-0 flex-col gap-1', className)}>
      <label htmlFor={id} className="text-xs font-medium text-muted-foreground">
        {label}
      </label>
      <select
        id={id}
        value={value}
        onChange={(event) => onChange(event.target.value)}
        className={cn(
          'h-control rounded-md border border-input bg-transparent px-2 text-sm text-foreground',
          'outline-none focus-visible:border-ring focus-visible:ring-1 focus-visible:ring-ring',
        )}
      >
        {options.map((option) => (
          <option
            key={option.value}
            value={option.value}
            className="bg-popover text-popover-foreground"
          >
            {option.label}
          </option>
        ))}
      </select>
    </div>
  );
}

export interface GroupToggleProps {
  group: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
  /** 读给辅助技术的前缀，例如「alice 所属组」。 */
  prefix: string;
  /** 用户还属于这个组，但组已经不在文档里：保存会被拒绝，勾选框标成警示样式。 */
  missing?: boolean;
}

/** 一个组的勾选框：紧凑的标签样式，整块可点。 */
export function GroupToggle({
  group,
  checked,
  onChange,
  prefix,
  missing = false,
}: GroupToggleProps) {
  return (
    <label
      title={missing ? '这个组已不存在，保存会被拒绝；取消勾选即可移出' : undefined}
      className={cn(
        'inline-flex cursor-pointer items-center gap-1.5 rounded-sm border border-border px-1.5 py-0.5 text-xs transition-colors',
        'hover:bg-accent',
        checked && 'border-ring bg-accent text-foreground',
        missing && 'border-dashed border-destructive text-destructive',
      )}
    >
      <input
        type="checkbox"
        className="accent-foreground"
        checked={checked}
        onChange={(event) => onChange(event.target.checked)}
      />
      {/* 整段名字放在同一个节点里：分两个节点拼出来的名字在读屏软件里会连在一起。 */}
      <span className="sr-only">{`${prefix} ${group}`}</span>
      <span aria-hidden="true" className="font-mono">
        {group}
      </span>
    </label>
  );
}

/** 表单提交的通用处理：阻止默认跳转。 */
export function onSubmit(handler: () => void) {
  return (event: React.FormEvent): void => {
    event.preventDefault();
    handler();
  };
}
