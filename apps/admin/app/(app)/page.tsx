'use client';
import { financeReconciliation, listOpsReviews } from '@dressrent/api-client';
import type { OpsReview, ReconRow } from '@dressrent/api-client';
import {
  Column, DataTable, PageHeader, StatCard, StatusBadge, DateTimeText, IdChip,
} from '@dressrent/ui';
import { Activity, Landmark, AlertTriangle } from 'lucide-react';
import { useEffect, useState } from 'react';
import { BFF } from '../../lib/session';

export default function Overview() {
  const [reviews, setReviews] = useState<OpsReview[] | null>(null);
  const [recon, setRecon] = useState<ReconRow[] | null>(null);
  const [error, setError] = useState('');
  useEffect(() => {
    void Promise.all([listOpsReviews(BFF, '', true), financeReconciliation(BFF, '')])
      .then(([r, f]) => { setReviews(r.reviews); setRecon(f.items); })
      .catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
  }, []);
  const open = reviews?.filter((r) => r.state === 'OPEN') ?? [];
  const cols: Column<OpsReview>[] = [
    { key: 'kind', header: 'Kind', cell: (r) => <span className="font-medium">{r.kind}</span> },
    { key: 'reason', header: 'Reason', cell: (r) => r.reason },
    { key: 'subject', header: 'Subject', cell: (r) => <IdChip value={r.subject_id} /> },
    { key: 'state', header: 'State', cell: (r) => <StatusBadge state={r.state} /> },
    { key: 'created', header: 'Created', cell: (r) => <DateTimeText iso={r.created_at} /> },
  ];
  return (
    <>
      <PageHeader title="Operations overview" description="Live operational queues — real data only." />
      {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
      <div className="mb-6 grid gap-4 sm:grid-cols-3">
        <StatCard label="Open reviews" value={reviews === null ? '…' : open.length} hint="Needs action" icon={<Activity />} />
        <StatCard label="Reconciliation queue" value={recon === null ? '…' : recon.length} hint="Financial items" icon={<Landmark />} />
        <StatCard label="Failed/unknown" value={recon === null ? '…' : recon.filter((r) => r.state === 'FAILED' || r.state === 'UNKNOWN').length} hint="Investigate" icon={<AlertTriangle />} />
      </div>
      <DataTable
        columns={cols}
        rows={reviews}
        loading={reviews === null && !error}
        rowKey={(r) => r.id}
        empty={{ title: 'No operational reviews', hint: 'New reviews appear here when workflows flag exceptions.' }}
      />
    </>
  );
}
