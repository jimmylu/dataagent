import type * as React from 'react';
import { cn } from '@/lib/utils';

/** 数值单元格：右对齐，等宽字体，tabular-nums 让数字按位对齐。 */
const numericCellClass = 'text-right font-mono tabular-nums';

export interface TableProps extends React.ComponentProps<'table'> {
  /** 外层滚动容器的类名：需要自己控制滚动时用（例如限定高度的行虚拟化）。 */
  containerClassName?: string;
  /** 外层滚动容器的 ref。 */
  containerRef?: React.Ref<HTMLDivElement>;
}

export function Table({ className, containerClassName, containerRef, ...props }: TableProps) {
  return (
    <div
      ref={containerRef}
      data-slot="table-wrapper"
      className={cn('relative w-full overflow-x-auto', containerClassName)}
    >
      <table
        data-slot="table"
        className={cn('w-full caption-bottom border-collapse text-sm', className)}
        {...props}
      />
    </div>
  );
}

export function TableHeader({ className, ...props }: React.ComponentProps<'thead'>) {
  return (
    <thead
      data-slot="table-header"
      className={cn('border-b border-border', className)}
      {...props}
    />
  );
}

export function TableBody({ className, ...props }: React.ComponentProps<'tbody'>) {
  return (
    <tbody
      data-slot="table-body"
      className={cn('[&_tr:last-child]:border-0', className)}
      {...props}
    />
  );
}

export function TableRow({ className, ...props }: React.ComponentProps<'tr'>) {
  return (
    <tr
      data-slot="table-row"
      className={cn(
        'border border-border transition-colors hover:bg-muted/60 data-[selected=true]:bg-accent',
        className,
      )}
      {...props}
    />
  );
}

export interface TableHeadProps extends React.ComponentProps<'th'> {
  numeric?: boolean;
}

export function TableHead({ className, numeric, ...props }: TableHeadProps) {
  return (
    <th
      data-slot="table-head"
      className={cn(
        'h-row whitespace-nowrap px-3 text-left align-middle text-xs font-medium text-muted-foreground',
        numeric && numericCellClass,
        className,
      )}
      {...props}
    />
  );
}

export interface TableCellProps extends React.ComponentProps<'td'> {
  numeric?: boolean;
}

export function TableCell({ className, numeric, ...props }: TableCellProps) {
  return (
    <td
      data-slot="table-cell"
      className={cn('px-3 py-1.5 align-middle text-sm', numeric && numericCellClass, className)}
      {...props}
    />
  );
}

export function TableCaption({ className, ...props }: React.ComponentProps<'caption'>) {
  return (
    <caption
      data-slot="table-caption"
      className={cn('mt-2 text-xs text-muted-foreground', className)}
      {...props}
    />
  );
}
