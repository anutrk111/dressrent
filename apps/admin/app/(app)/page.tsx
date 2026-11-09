'use client';
import { getOpsMetrics, listOpsReviews } from '@dressrent/api-client';
import type { OpsMetrics, OpsReview } from '@dressrent/api-client';
import { Column, DataTable, PageHeader, StatCard, StatusBadge, DateTimeText, IdChip } from '@dressrent/ui';
import { Activity, Landmark, ShieldCheck, UserCheck, FileText, Truck } from 'lucide-react';
import { useEffect, useState } from 'react';
import { BFF } from '../../lib/session';

export default function Overview() {
  const [m, setM] = useState<OpsMetrics | null>(null);
  const [reviews, setReviews] = useState<OpsReview[] | null>(null);
  const [error, setError] = useState('');
  useEffect(() => {
    void Promise.all([getOpsMetrics(BFF, ''), listOpsReviews(BFF, '', true)])
      .then(([mm, r]) => { setM(mm); setReviews(r.reviews); })
      .catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
  }, []);
  const n = (v: number | undefined) => (v === undefined ? '…' : v);
  const cols: Column<OpsReview>[] = [
    { key: 'kind', header: 'Kind', cell: (r) => <span className="font-medium">{r.kind}</span> },
    { key: 'reason', header: 'Reason', cell: (r) => r.reason },
    { key: 'subject', header: 'Subject', cell: (r) => <IdChip value={r.subject_id} /> },
    { key: 'state', header: 'State', cell: (r) => <StatusBadge state={r.state} /> },
    { key: 'created', header: 'Created', cell: (r) => <DateTimeText iso={r.created_at} /> },
  ];
  return (
    <>
      <PageHeader title="Operations overview" description="Live counts from /api/v1/admin/metrics — real data only." />
      {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
      <div className="mb-6 grid gap-4 sm:grid-cols-2 xl:grid-cols-3">
        <StatCard label="Open reviews" value={n(m?.open_reviews)} icon={<Activity />} />
        <StatCard label="Reconciliation queue" value={n(m?.recon_queue)} icon={<Landmark />} />
        <StatCard label="Tasks due today" value={n(m?.tasks_due_today)} icon={<Truck />} />
        <StatCard label="Partner applications" value={n(m?.pending_partner_applications)} hint="awaiting compliance" icon={<UserCheck />} />
        <StatCard label="Identity reviews" value={n(m?.pending_identity_submissions)} hint="awaiting review" icon={<ShieldCheck />} />
        <StatCard label="Listing applications" value={n(m?.pending_listing_applications)} hint="in valuation pipeline" icon={<FileText />} />
      </div>
      <h2 className="mb-3 text-sm font-semibold">Open ops reviews</h2>
      <DataTable columns={cols} rows={reviews} loading={reviews === null && !error} rowKey={(r) => r.id}
        empty={{ title: 'No operational reviews', hint: 'New reviews appear here when workflows flag exceptions.' }} />
    </>
  );
}
