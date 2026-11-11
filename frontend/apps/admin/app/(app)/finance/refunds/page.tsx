'use client';
import { listRefunds } from '@dressrent/api-client';
import type { RefundItem } from '@dressrent/api-client';
import { Column, DataTable, DateTimeText, IdChip, MoneyText, PageHeader, StatusBadge } from '@dressrent/ui';
import { useEffect, useState } from 'react';
import { BFF } from '../../../../lib/session';

export default function Refunds() {
  const [rows, setRows] = useState<RefundItem[] | null>(null);
  const [error, setError] = useState('');
  useEffect(() => {
    void listRefunds(BFF, '').then((r) => setRows(r.refunds)).catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
  }, []);
  const cols: Column<RefundItem>[] = [
    { key: 'ref', header: 'Business ref', cell: (r) => <span className="font-mono text-xs">{r.business_ref}</span> },
    { key: 'payment', header: 'Payment', cell: (r) => <IdChip value={r.payment_id} /> },
    { key: 'amount', header: 'Amount', cell: (r) => <MoneyText paise={r.amount_paise} /> },
    { key: 'reason', header: 'Reason', cell: (r) => r.reason },
    { key: 'state', header: 'State', cell: (r) => <StatusBadge state={r.state} /> },
    { key: 'provider', header: 'Provider id', cell: (r) => r.provider_refund_id ?? '—' },
    { key: 'created', header: 'Created', cell: (r) => <DateTimeText iso={r.created_at} /> },
  ];
  return (
    <>
      <PageHeader title="Refunds" description="Refund requests and their provider states." />
      {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
      <DataTable columns={cols} rows={rows} loading={rows === null && !error} rowKey={(r) => r.id} empty={{ title: 'No refunds yet' }} />
    </>
  );
}
