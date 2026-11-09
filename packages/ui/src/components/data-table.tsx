'use client';
import type { ReactNode } from 'react';
import { cn } from '../lib/cn';
import { EmptyState } from './empty-state';
import { TableSkeleton } from './skeleton';
import { Button } from './button';

export interface Column<T> {
  key: string;
  header: ReactNode;
  cell: (row: T) => ReactNode;
  className?: string;
}

/** Cursor-paginated table matching the API `Pagination` envelope contract. */
export function DataTable<T extends { id?: string }>({ columns, rows, loading, empty, rowKey, onRowClick, nextCursor, onNextPage, className }: {
  columns: Column<T>[];
  rows: T[] | null;
  loading?: boolean;
  empty?: { title: string; hint?: string };
  rowKey: (row: T) => string;
  onRowClick?: (row: T) => void;
  nextCursor?: string | null;
  onNextPage?: () => void;
  className?: string;
}) {
  if (loading || rows === null) return <TableSkeleton cols={columns.length} />;
  if (rows.length === 0) {
    return <EmptyState title={empty?.title ?? 'Nothing here yet'} hint={empty?.hint} />;
  }
  return (
    <div className={cn('overflow-hidden rounded-lg border border-border', className)}>
      <table className="w-full text-sm">
        <thead>
          <tr className="border-b border-border bg-muted/50 text-left">
            {columns.map((c) => (
              <th key={c.key} className={cn('px-3 py-2.5 text-xs font-medium uppercase tracking-wide text-muted-foreground', c.className)}>{c.header}</th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.map((row) => (
            <tr
              key={rowKey(row)}
              className={cn('border-b border-border last:border-0', onRowClick && 'cursor-pointer hover:bg-muted/50')}
              onClick={onRowClick ? () => onRowClick(row) : undefined}
            >
              {columns.map((c) => (
                <td key={c.key} className={cn('px-3 py-2.5 align-middle', c.className)}>{c.cell(row)}</td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
      {nextCursor ? (
        <div className="border-t border-border p-2 text-center">
          <Button variant="ghost" size="sm" onClick={onNextPage}>Load more</Button>
        </div>
      ) : null}
    </div>
  );
}
