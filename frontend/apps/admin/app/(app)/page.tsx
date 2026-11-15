'use client';
import { getBookingPolicy, getMe, getOpsMetrics, getOpsOverview, listOpsReviews } from '@dressrent/api-client';
import type { BookingPolicy, OpsMetrics, OpsOverview, OpsOverviewVisit, OpsReview } from '@dressrent/api-client';
import { Card, CardContent, CardHeader, CardTitle, Column, DataTable, DateTimeText, IdChip, PageHeader, StatCard, StatusBadge } from '@dressrent/ui';
import { Activity, CalendarDays, Landmark, Package, Truck, UserCheck, Wallet } from 'lucide-react';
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
  const [policy, setPolicy] = useState<BookingPolicy | null>(null);
  const [reviews, setReviews] = useState<OpsReview[] | null>(null);
  const [canPolicy, setCanPolicy] = useState(false);
  const [error, setError] = useState('');
  useEffect(() => {
    void Promise.all([getOpsMetrics(BFF, ''), getOpsOverview(BFF, ''), listOpsReviews(BFF, '', true)])
      .then(([mm, ov, r]) => { setM(mm); setO(ov.overview); setReviews(r.reviews); })
      .catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
    void getMe(BFF, '').then((me) => {
      setCanPolicy(me.is_admin || me.permissions.includes('policy.manage'));
      if (me.is_admin || me.permissions.includes('policy.manage')) {
        void getBookingPolicy(BFF, '').then((p) => setPolicy(p.policy)).catch(() => {});
      }
    }).catch(() => {});
  }, []);
  const today = new Date().toLocaleDateString('en-IN', { weekday: 'long', day: 'numeric', month: 'long' });
  const card = (label: string, value: number | string | undefined, icon: React.ReactNode, href: string, hint?: string) => (
    <Link key={label} href={href} className="block rounded-xl transition-opacity hover:opacity-80">
      <StatCard label={label} value={value === undefined ? '…' : value} hint={hint} icon={icon} />
    </Link>
  );
  const visitRow = (v: OpsOverviewVisit, kind: string) => (
    <li key={`${kind}-${v.id}`} className="flex items-center justify-between gap-2 py-1 text-xs">
      <span className="capitalize">{kind} · {v.city_name ?? '—'} · {v.item_refcount} item{v.item_refcount === 1 ? '' : 's'}</span>
      <DateTimeText iso={v.starts_at} />
    </li>
  );
  const cols: Column<OpsReview>[] = [
    { key: 'kind', header: 'Kind', cell: (r) => <span className="font-medium">{r.kind}</span> },
    { key: 'reason', header: 'Reason', cell: (r) => r.reason },
    { key: 'subject', header: 'Subject', cell: (r) => <IdChip value={r.subject_id} /> },
    { key: 'state', header: 'State', cell: (r) => <StatusBadge state={r.state} /> },
    { key: 'created', header: 'Created', cell: (r) => <DateTimeText iso={r.created_at} /> },
  ];
  return (
    <>
      <PageHeader
        title={`Namaste, team — ${today}`}
        description="Live counts and queues from /api/v1/admin — real data only."
      />
      {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}

      {/* PDF P1: summary cards */}
      <div className="mb-6 grid gap-4 sm:grid-cols-2 xl:grid-cols-4">
        {card('Open ops reviews', m?.open_reviews, <Activity />, '/ops/reviews')}
        {card('Scheduled drops ahead', o ? o.upcoming_deliveries_total : undefined, <Truck />, '/ops/dispatch', 'future delivery visits')}
        {card('Pickup backlog', o ? o.pickup_backlog_total : undefined, <Package />, '/ops/dispatch', 'ended slots, incomplete')}
        {card('Tasks overdue', o ? o.overdue_tasks_total : undefined, <Package />, '/ops/dispatch')}
        {card('Reconciliation queue', m?.recon_queue, <Landmark />, '/finance/reconciliation')}
      </div>
      <div className="mb-6 grid gap-4 sm:grid-cols-2 xl:grid-cols-4">
        {card('Partner applications', m?.pending_partner_applications, <UserCheck />, '/compliance', 'awaiting compliance')}
        {card('Identity reviews', m?.pending_identity_submissions ?? o?.identity_pending, <UserCheck />, '/identity', 'awaiting review')}
        {card('Listing applications', m?.pending_listing_applications, <Wallet />, '/valuation', 'in valuation pipeline')}
        {canPolicy ? card('Booking hold window', policy ? `${policy.hold_secs}s` : undefined, <CalendarDays />, '/settings/policy', policy ? `horizon ${policy.horizon_days}d` : undefined) : null}
      </div>

      {/* PDF P1: today's runs + needs attention */}
      {o ? (
        <div className="mb-6 grid gap-4 lg:grid-cols-3">
          <Card>
            <CardHeader className="flex-row items-center justify-between p-4 pb-2">
              <CardTitle className="text-sm">Scheduled drops</CardTitle>
              <Link href="/ops/dispatch" className="text-xs text-primary underline-offset-2 hover:underline">Open runsheet</Link>
            </CardHeader>
            <CardContent className="p-4 pt-0">
              {o.upcoming_deliveries.length === 0 ? (
                <p className="text-xs text-muted-foreground">No upcoming delivery visits.</p>
              ) : (
                <ul className="divide-y divide-border">
                  {o.upcoming_deliveries.slice(0, 6).map((v) => visitRow(v, 'drop'))}
                </ul>
              )}
            </CardContent>
          </Card>
          <Card>
            <CardHeader className="flex-row items-center justify-between p-4 pb-2">
              <CardTitle className="text-sm">Pickup backlog</CardTitle>
              <Link href="/ops/dispatch" className="text-xs text-primary underline-offset-2 hover:underline">Open runsheet</Link>
            </CardHeader>
            <CardContent className="p-4 pt-0">
              {o.pickup_backlog.length === 0 ? (
                <p className="text-xs text-muted-foreground">No overdue pickups.</p>
              ) : (
                <ul className="divide-y divide-border">
                  {o.pickup_backlog.slice(0, 6).map((v) => visitRow(v, 'pickup'))}
                </ul>
              )}
            </CardContent>
          </Card>
          <div className="grid gap-4">
            <QueueCard title="Overdue tasks" href="/ops/dispatch" empty={o.overdue_tasks.length === 0}>
              <ul className="divide-y divide-border">
                {o.overdue_tasks.slice(0, 4).map((t) => (
                  <li key={t.id} className="flex items-center justify-between gap-2 py-1 text-xs">
                    <span>{t.kind} · <StatusBadge state={t.state} /></span>
                    <DateTimeText iso={t.visit_starts_at ?? t.created_at} />
                  </li>
                ))}
              </ul>
            </QueueCard>
            <QueueCard title="Needs attention" href="/ops/reviews" empty={(reviews?.length ?? 0) === 0}>
              <ul className="divide-y divide-border">
                {(reviews ?? []).slice(0, 4).map((r) => (
                  <li key={r.id} className="flex items-center justify-between gap-2 py-1 text-xs">
                    <span>{r.kind} · {r.reason}</span>
                    <StatusBadge state={r.state} />
                  </li>
                ))}
              </ul>
            </QueueCard>
            <QueueCard title="Operational queues" href="/ops/dispatch" empty={o.cleaning_open.length === 0 && o.expiring_commitments.length === 0 && o.pending_renewals.length === 0}>
              <ul className="divide-y divide-border">
                {o.cleaning_open.slice(0, 3).map((c) => (
                  <li key={c.id} className="flex items-center justify-between gap-2 py-1 text-xs">
                    <span>Cleaning · {c.cleaner_name} · {c.items} item{c.items === 1 ? '' : 's'}</span>
                    {c.dispatched_at ? <DateTimeText iso={c.dispatched_at} /> : null}
                  </li>
                ))}
                {o.expiring_commitments.slice(0, 3).map((c) => (
                  <li key={c.id} className="flex items-center justify-between gap-2 py-1 text-xs">
                    <span className="font-mono">{c.listing_id.slice(0, 8)}…</span>
                    <DateTimeText iso={c.end_at} />
                  </li>
                ))}
                {o.pending_renewals.slice(0, 3).map((r) => (
                  <li key={r.id} className="flex items-center justify-between gap-2 py-1 text-xs">
                    <IdChip value={r.commitment_id} />
                    <DateTimeText iso={r.requested_at} />
                  </li>
                ))}
              </ul>
            </QueueCard>
          </div>
        </div>
      ) : null}

      {/* PDF P1/P6: booking rules strip — real policy values only */}
      {canPolicy && policy ? (
        <Card className="mb-6">
          <CardHeader className="p-4 pb-2"><CardTitle className="text-sm">Booking rules</CardTitle></CardHeader>
          <CardContent className="p-4 pt-0 text-xs text-muted-foreground">
            Hold window {policy.hold_secs}s · horizon {policy.horizon_days}d · min lead {policy.min_lead_minutes}m
            {policy.max_rental_days !== null ? ` · max rental ${policy.max_rental_days}d` : ''}
            {policy.provisional ? ' · provisional' : ''} — managed under <Link href="/settings/policy" className="text-primary underline">Settings → Booking rules</Link>.
          </CardContent>
        </Card>
      ) : null}

      <h2 className="mb-3 text-sm font-semibold">Open ops reviews</h2>
      <DataTable columns={cols} rows={reviews} loading={reviews === null && !error} rowKey={(r) => r.id}
        empty={{ title: 'No operational reviews', hint: 'New reviews appear here when workflows flag exceptions.' }} />
    </>
  );
}
