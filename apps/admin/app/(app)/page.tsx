'use client';
import { getMe, getOpsMetrics, getOpsOverview, listOpsReviews } from '@dressrent/api-client';
import type { OpsMetrics, OpsOverview, OpsOverviewVisit, OpsReview } from '@dressrent/api-client';
import { Card, CardContent, CardHeader, CardTitle, Column, DataTable, DateTimeText, IdChip, PageHeader, StatCard, StatusBadge } from '@dressrent/ui';
import { Activity, ChartLine, FileText, Landmark, ShieldCheck, Truck, UserCheck } from 'lucide-react';
import Link from 'next/link';
import { useEffect, useState } from 'react';
import { BFF } from '../../lib/session';

function QueueCard({ title, href, children, empty }: { title: string; href: string; children: React.ReactNode; empty: boolean }) {
  return (
    <Card>
      <CardHeader className="flex-row items-center justify-between p-4 pb-2">
        <CardTitle className="text-sm">{title}</CardTitle>
        <Link href={href} className="text-xs text-primary underline-offset-2 hover:underline">Open queue</Link>
      </CardHeader>
      <CardContent className="p-4 pt-0">
        {empty ? <p className="text-xs text-muted-foreground">Nothing outstanding.</p> : children}
      </CardContent>
    </Card>
  );
}

export default function Overview() {
  const [m, setM] = useState<OpsMetrics | null>(null);
  const [o, setO] = useState<OpsOverview | null>(null);
  const [reviews, setReviews] = useState<OpsReview[] | null>(null);
  const [canAnalytics, setCanAnalytics] = useState(false);
  const [error, setError] = useState('');
  useEffect(() => {
    void Promise.all([getOpsMetrics(BFF, ''), getOpsOverview(BFF, ''), listOpsReviews(BFF, '', true)])
      .then(([mm, ov, r]) => { setM(mm); setO(ov.overview); setReviews(r.reviews); })
      .catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
    void getMe(BFF, '').then((me) => setCanAnalytics(me.is_admin || me.permissions.includes('analytics.view'))).catch(() => {});
  }, []);
  const n = (v: number | undefined) => (v === undefined ? '…' : v);
  const card = (label: string, value: number | undefined, icon: React.ReactNode, href: string, hint?: string) => (
    <Link key={label} href={href} className="block rounded-xl transition-opacity hover:opacity-80">
      <StatCard label={label} value={n(value)} hint={hint} icon={icon} />
    </Link>
  );
  const cols: Column<OpsReview>[] = [
    { key: 'kind', header: 'Kind', cell: (r) => <span className="font-medium">{r.kind}</span> },
    { key: 'reason', header: 'Reason', cell: (r) => r.reason },
    { key: 'subject', header: 'Subject', cell: (r) => <IdChip value={r.subject_id} /> },
    { key: 'state', header: 'State', cell: (r) => <StatusBadge state={r.state} /> },
    { key: 'created', header: 'Created', cell: (r) => <DateTimeText iso={r.created_at} /> },
  ];
  const visitRow = (v: OpsOverviewVisit) => (
    <li key={v.id} className="flex items-center justify-between gap-2 py-1 text-xs">
      <span>{v.city_name ?? '—'} · {v.item_refcount} item{v.item_refcount === 1 ? '' : 's'}</span>
      <DateTimeText iso={v.starts_at} />
    </li>
  );
  return (
    <>
      <PageHeader title="Operations overview" description="Live counts and queues from /api/v1/admin — real data only." />
      {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
      <div className="mb-6 grid gap-4 sm:grid-cols-2 xl:grid-cols-3">
        {card('Open reviews', m?.open_reviews, <Activity />, '/ops/reviews')}
        {card('Reconciliation queue', m?.recon_queue, <Landmark />, '/finance/reconciliation')}
        {card('Tasks due today', m?.tasks_due_today, <Truck />, '/ops/dispatch')}
        {card('Partner applications', m?.pending_partner_applications, <UserCheck />, '/compliance', 'awaiting compliance')}
        {card('Identity reviews', m?.pending_identity_submissions, <ShieldCheck />, '/identity', 'awaiting review')}
        {card('Listing applications', m?.pending_listing_applications, <FileText />, '/valuation', 'in valuation pipeline')}
      </div>

      {canAnalytics ? (
        <Link href="/analytics" className="mb-6 flex items-center gap-3 rounded-lg border border-border bg-card p-4 text-sm font-medium hover:bg-muted/50">
          <ChartLine className="size-5 text-primary" />
          <span>View analytics → <span className="ml-1 font-normal text-muted-foreground">KPIs, revenue, bookings, inventory, funnel & partners</span></span>
        </Link>
      ) : null}

      {o ? (
        <div className="mb-6 grid gap-4 md:grid-cols-2 xl:grid-cols-3">
          <QueueCard title="Upcoming deliveries" href="/ops/dispatch" empty={o.upcoming_deliveries.length === 0}>
            <ul className="divide-y divide-border">{o.upcoming_deliveries.slice(0, 6).map(visitRow)}</ul>
          </QueueCard>
          <QueueCard title="Pickup backlog" href="/ops/dispatch" empty={o.pickup_backlog.length === 0}>
            <ul className="divide-y divide-border">{o.pickup_backlog.slice(0, 6).map(visitRow)}</ul>
          </QueueCard>
          <QueueCard title="Overdue tasks" href="/ops/dispatch" empty={o.overdue_tasks.length === 0}>
            <ul className="divide-y divide-border">
              {o.overdue_tasks.slice(0, 6).map((t) => (
                <li key={t.id} className="flex items-center justify-between gap-2 py-1 text-xs">
                  <span>{t.kind} · <StatusBadge state={t.state} /></span>
                  <DateTimeText iso={t.visit_starts_at ?? t.created_at} />
                </li>
              ))}
            </ul>
          </QueueCard>
          <QueueCard title="Cleaning delays" href="/ops/dispatch" empty={o.cleaning_open.length === 0}>
            <ul className="divide-y divide-border">
              {o.cleaning_open.slice(0, 6).map((c) => (
                <li key={c.id} className="flex items-center justify-between gap-2 py-1 text-xs">
                  <span>{c.cleaner_name} · {c.items} item{c.items === 1 ? '' : 's'}</span>
                  {c.dispatched_at ? <DateTimeText iso={c.dispatched_at} /> : null}
                </li>
              ))}
            </ul>
          </QueueCard>
          <QueueCard title="Expiring commitments" href="/catalog" empty={o.expiring_commitments.length === 0}>
            <ul className="divide-y divide-border">
              {o.expiring_commitments.slice(0, 6).map((c) => (
                <li key={c.id} className="flex items-center justify-between gap-2 py-1 text-xs">
                  <span className="font-mono">{c.listing_id.slice(0, 8)}…</span>
                  <DateTimeText iso={c.end_at} />
                </li>
              ))}
            </ul>
          </QueueCard>
          <QueueCard title="Pending renewals" href="/settings/policy" empty={o.pending_renewals.length === 0}>
            <ul className="divide-y divide-border">
              {o.pending_renewals.slice(0, 6).map((r) => (
                <li key={r.id} className="flex items-center justify-between gap-2 py-1 text-xs">
                  <IdChip value={r.commitment_id} />
                  <DateTimeText iso={r.requested_at} />
                </li>
              ))}
            </ul>
          </QueueCard>
        </div>
      ) : null}

      <h2 className="mb-3 text-sm font-semibold">Open ops reviews</h2>
      <DataTable columns={cols} rows={reviews} loading={reviews === null && !error} rowKey={(r) => r.id}
        empty={{ title: 'No operational reviews', hint: 'New reviews appear here when workflows flag exceptions.' }} />
    </>
  );
}
