import { render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '../table';

describe('Table', () => {
  it('数值单元格右对齐并使用等宽数字', () => {
    render(
      <Table>
        <TableBody>
          <TableRow>
            <TableCell numeric>12,345</TableCell>
            <TableCell>华东</TableCell>
          </TableRow>
        </TableBody>
      </Table>,
    );

    expect(screen.getByRole('cell', { name: '12,345' })).toHaveClass(
      'text-right',
      'font-mono',
      'tabular-nums',
    );
    expect(screen.getByRole('cell', { name: '华东' })).not.toHaveClass('tabular-nums');
  });

  it('数值表头同样右对齐', () => {
    render(
      <Table>
        <TableHeader>
          <TableRow>
            <TableHead>区域</TableHead>
            <TableHead numeric>金额</TableHead>
          </TableRow>
        </TableHeader>
      </Table>,
    );

    expect(screen.getByRole('columnheader', { name: '金额' })).toHaveClass(
      'text-right',
      'font-mono',
      'tabular-nums',
    );
    expect(screen.getByRole('columnheader', { name: '区域' })).not.toHaveClass('tabular-nums');
  });

  it('行与表头用一像素细边框，行高取密度 token', () => {
    render(
      <Table>
        <TableHeader>
          <TableRow>
            <TableHead>区域</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          <TableRow>
            <TableCell>华东</TableCell>
          </TableRow>
        </TableBody>
      </Table>,
    );

    const header = screen.getByRole('columnheader', { name: '区域' });
    expect(header).toHaveClass('h-row');
    expect(header.closest('thead')).toHaveClass('border-b', 'border-border');
    expect(screen.getByRole('cell', { name: '华东' }).closest('tr')).toHaveClass(
      'border',
      'border-border',
    );
  });
});
