'use client';
import { listOpsReviews, resolveOpsReview } from '@dressrent/api-client';
import type { OpsReview } from '@dressrent/api-client';
import { Button, Column, DataTable, DateTimeText, IdChip, PageHeader, StatusBadge, toast } from '@dressrent/ui';
import { useCallback, useEffect, useState } from 'react';
import { BFF } from '../../../../lib/session';

export default function OpsReviews() {
  const [rows, setRows] = useState<OpsReview[] | null>(null);
  const [error, setError] = useState('');
  const load = useCallback(() => {
    setError('');
    void listOpsReviews(BFF, '', true).then((r) => setRows(r.reviews)).catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
  }, []);
  useEffect(() => load(), [load]);
  const cols: Column<OpsReview>[] = [
    { key: 'kind', header: 'Kind', cell: (r) => <span className="font-medium">{r.kind}</span> },
    { key: 'reason', header: 'Reason', cell: (r) => r.reason },
    { key: 'subject', header: 'Subject', cell: (r) => <IdChip value={r.subject_id} /> },
    { key: 'state', header: 'State', cell: (r) => <StatusBadge state={r.state} /> },
    { key: 'created', header: 'Created', cell: (r) => <DateTimeText iso={r.created_at} /> },
    { key: 'act', header: '', cell: (r) => r.state === 'OPEN' ? (
      <Button size="sm" variant="secondary" onClick={async (e) => {
        e.stopPropagation();
        try { await resolveOpsReview(BFF, '', r.id); toast.success('Review resolved'); load(); }
        catch (err) { toast.error(err instanceof Error ? err.message : 'FAILED'); }
      }}>Resolve</Button>
    ) : null },
  ];
  return (
    <>
      <PageHeader title="Ops review queue" description="Exceptions raised by workflows — resolve after investigating the subject." />
      {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
      <DataTable columns={cols} rows={rows} loading={rows === null && !error} rowKey={(r) => r.id}
        empty={{ title: 'Queue clear', hint: 'No open or resolved reviews.' }} />
    </>
  );
}
