'use client';
import { listTryonSessions } from '@dressrent/api-client';
import type { TryonSession } from '@dressrent/api-client';
import { Column, DataTable, DateTimeText, IdChip, PageHeader, StatusBadge } from '@dressrent/ui';
import { useEffect, useState } from 'react';
import { BFF } from '../../../lib/session';

export default function Tryon() {
  const [rows, setRows] = useState<TryonSession[] | null>(null);
  const [error, setError] = useState('');
  useEffect(() => {
    void listTryonSessions(BFF, '').then((r) => setRows(r.sessions)).catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
  }, []);
  const cols: Column<TryonSession>[] = [
    { key: 'id', header: 'Session', cell: (s) => <IdChip value={s.id} /> },
    { key: 'user', header: 'Customer', cell: (s) => <IdChip value={s.user_id} /> },
    { key: 'listing', header: 'Listing', cell: (s) => s.listing_id ? <IdChip value={s.listing_id} /> : '—' },
    { key: 'state', header: 'State', cell: (s) => <StatusBadge state={s.state === 'QUEUED' ? 'PROCESSING' : s.state === 'RENDERED' ? 'COMPLETED' : s.state} /> },
    { key: 'retention', header: 'Retained until', cell: (s) => <DateTimeText iso={s.retention_until} /> },
    { key: 'created', header: 'Requested', cell: (s) => <DateTimeText iso={s.created_at} /> },
  ];
  return (
    <>
      <PageHeader title="Virtual try-on" description="Quota-limited renders with 7-day retention and deletion. Source/render media never lists here — opens in the secure viewer only." />
      {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
      <DataTable columns={cols} rows={rows} loading={rows === null && !error} rowKey={(s) => s.id}
        empty={{ title: 'No try-on sessions', hint: 'Feature-flagged — sessions appear after customer consent + upload.' }} />
    </>
  );
}
