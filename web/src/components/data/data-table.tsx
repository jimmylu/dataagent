import type { ReactNode } from 'react';
import {
  Table,
  TableBody,
  TableCaption,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table';

export interface DataColumn<T> {
  key: string;
  header: string;
  /** 数值列：右对齐、等宽数字。 */
  numeric?: boolean;
  cell: (row: T) => ReactNode;
  className?: string;
}

export interface DataTableProps<T> {
  columns: readonly DataColumn<T>[];
  rows: readonly T[];
  getRowKey: (row: T) => string;
  /** 与地址里选中对象一致的行的键；高亮显示。 */
  selectedKey?: string;
  caption?: string;
  className?: string;
}

export function DataTable<T>({
  columns,
  rows,
  getRowKey,
  selectedKey,
  caption,
  className,
}: DataTableProps<T>) {
  return (
    <Table className={className}>
      {caption && <TableCaption>{caption}</TableCaption>}
      <TableHeader>
        <TableRow>
          {columns.map((column) => (
            <TableHead key={column.key} numeric={column.numeric} className={column.className}>
              {column.header}
            </TableHead>
          ))}
        </TableRow>
      </TableHeader>
      <TableBody>
        {rows.map((row) => {
          const rowKey = getRowKey(row);
          return (
            <TableRow key={rowKey} data-selected={selectedKey === rowKey ? 'true' : undefined}>
              {columns.map((column) => (
                <TableCell key={column.key} numeric={column.numeric} className={column.className}>
                  {column.cell(row)}
                </TableCell>
              ))}
            </TableRow>
          );
        })}
      </TableBody>
    </Table>
  );
}
