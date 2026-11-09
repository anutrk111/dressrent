'use client';
import { listAdminOrders } from '@dressrent/api-client';
import type { AdminOrder } from '@dressrent/api-client';
import { Column, DataTable, DateTimeText, IdChip, PageHeader, StatusBadge } from '@dressrent/ui';
import { useEffect, useState } from 'react';
import { BFF } from '../../../../lib/session';

export default function Orders() {
  const [rows, setRows] = useState<AdminOrder[] | null>(null);
  const [error, setError] = useState('');
  useEffect(() => {
    void listAdminOrders(BFF, '').then((r) => setRows(r.orders)).catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
  }, []);
  const cols: Column<AdminOrder>[] = [
    { key: 'ref', header: 'Order ref', cell: (r) => <span className="font-mono text-xs">{r.order_ref}</span> },
    { key: 'id', header: 'Id', cell: (r) => <IdChip value={r.id} /> },
    { key: 'user', header: 'Customer', cell: (r) => <IdChip value={r.user_id} /> },
    { key: 'state', header: 'State', cell: (r) => <StatusBadge state={r.state} /> },
    { key: 'created', header: 'Created', cell: (r) => <DateTimeText iso={r.created_at} /> },
  ];
  return (
    <>
      <PageHeader title="Orders" description="All orders — open a row to inspect items and payment state." />
      {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
      <DataTable columns={cols} rows={rows} loading={rows === null && !error} rowKey={(r) => r.id} empty={{ title: 'No orders yet' }} />
    </>
  );
}
