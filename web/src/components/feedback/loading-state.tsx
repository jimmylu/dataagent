import { Skeleton } from '@/components/ui/skeleton';
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table';
import { cn } from '@/lib/utils';

export type LoadingVariant = 'list' | 'table' | 'text';

export interface LoadingStateProps {
  /** 占位形态，与最终内容同构，替换时不发生布局跳动。 */
  variant?: LoadingVariant;
  rows?: number;
  /** 表格形态的列数。 */
  columns?: number;
  label?: string;
  className?: string;
}

function indexed(count: number, prefix: string): { id: string }[] {
  return Array.from({ length: count }, (_, index) => ({ id: `${prefix}-${index}` }));
}

function TableSkeleton({ rows, columns }: { rows: number; columns: number }) {
  return (
    <Table>
      <TableHeader>
        <TableRow>
          {indexed(columns, 'head').map((column) => (
            <TableHead key={column.id}>
              <Skeleton className="h-3 w-16" />
            </TableHead>
          ))}
        </TableRow>
      </TableHeader>
      <TableBody>
        {indexed(rows, 'row').map((row) => (
          <TableRow key={row.id}>
            {indexed(columns, 'cell').map((cell) => (
              <TableCell key={cell.id}>
                <Skeleton className="h-3 w-full" />
              </TableCell>
            ))}
          </TableRow>
        ))}
      </TableBody>
    </Table>
  );
}

function ListSkeleton({ rows }: { rows: number }) {
  return (
    <div className="flex flex-col gap-3">
      {indexed(rows, 'row').map((row) => (
        <div key={row.id} className="flex flex-col gap-1.5">
          <Skeleton className="h-3.5 w-40" />
          <Skeleton className="h-3 w-64 max-w-full" />
        </div>
      ))}
    </div>
  );
}

function TextSkeleton({ rows }: { rows: number }) {
  const widths = ['w-full', 'w-11/12', 'w-4/5', 'w-3/5'];
  return (
    <div className="flex flex-col gap-2">
      {indexed(rows, 'line').map((line, index) => (
        <Skeleton key={line.id} className={cn('h-3', widths[index % widths.length])} />
      ))}
    </div>
  );
}

export function LoadingState({
  variant = 'list',
  rows = 3,
  columns = 3,
  label = '加载中',
  className,
}: LoadingStateProps) {
  return (
    <div
      role="status"
      aria-label={label}
      aria-busy="true"
      data-slot="loading-state"
      className={cn('flex flex-col gap-2', className)}
    >
      {variant === 'table' && <TableSkeleton rows={rows} columns={columns} />}
      {variant === 'list' && <ListSkeleton rows={rows} />}
      {variant === 'text' && <TextSkeleton rows={rows} />}
    </div>
  );
}
