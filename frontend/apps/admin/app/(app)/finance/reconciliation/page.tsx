'use client';
import { financeReconciliation, reconcileRefund } from '@dressrent/api-client';
import type { ReconRow } from '@dressrent/api-client';
import { Button, Column, DataTable, MoneyText, PageHeader, StatusBadge, toast } from '@dressrent/ui';
import { useCallback, useEffect, useState } from 'react';
import { BFF } from '../../../../lib/session';

export default function Reconciliation() {
  const [rows, setRows] = useState<ReconRow[] | null>(null);
  const [error, setError] = useState('');
  const load = useCallback(() => {
    setError('');
    void financeReconciliation(BFF, '').then((r) => setRows(r.items)).catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
  }, []);
  useEffect(() => load(), [load]);
  const cols: Column<ReconRow>[] = [
    { key: 'kind', header: 'Kind', cell: (r) => <span className="font-medium">{r.kind}</span> },
    { key: 'ref', header: 'Reference', cell: (r) => <span className="font-mono text-xs">{r.reference}</span> },
    { key: 'state', header: 'State', cell: (r) => <StatusBadge state={r.state} /> },
    { key: 'amount', header: 'Amount', cell: (r) => <MoneyText paise={r.amount_paise} /> },
    { key: 'attempts', header: 'Attempts', cell: (r) => r.attempts },
    { key: 'err', header: 'Last error', cell: (r) => r.last_error ? <span className="text-xs text-destructive">{r.last_error}</span> : '—' },
    { key: 'act', header: '', cell: (r) => r.kind === 'REFUND' ? (
      <Button size="sm" variant="secondary" onClick={async () => {
        try { await reconcileRefund(BFF, '', r.id); toast.success('Reconcile queued'); load(); }
        catch (e) { toast.error(e instanceof Error ? e.message : 'FAILED'); }
      }}>Reconcile</Button>
    ) : null },
  ];
  return (
    <>
      <PageHeader title="Reconciliation queue" description="Provider commands needing attention — server states only, never resend UNKNOWN without reconcile." />
      {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
      <DataTable columns={cols} rows={rows} loading={rows === null && !error} rowKey={(r) => r.id}
        empty={{ title: 'Queue clear', hint: 'No pending or failed provider commands.' }} />
    </>
  );
}
