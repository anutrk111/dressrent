'use client';
import { getAnalyticsBookings, getAnalyticsOverview, getAnalyticsRevenue } from '@dressrent/api-client';
import type { AnalyticsEnvelope, BookingsReport, OverviewKpis, RevenueReport } from '@dressrent/api-client';
import { Card, CardContent, CardHeader, CardTitle, EmptyState, PageHeader, TableSkeleton } from '@dressrent/ui';
import { Suspense, useEffect, useRef, useState } from 'react';
import { FilterBar, useAnalyticsQuery } from '../../../components/analytics/filter-bar';
import { TrendChart } from '../../../components/analytics/charts';
import { Kpi, pct } from '../../../components/analytics/kpi';
import { BFF } from '../../../lib/session';

function Inner() {
  const q = useAnalyticsQuery();
  const [ov, setOv] = useState<AnalyticsEnvelope<OverviewKpis> | null>(null);
  const [rev, setRev] = useState<AnalyticsEnvelope<RevenueReport> | null>(null);
  const [bk, setBk] = useState<AnalyticsEnvelope<BookingsReport> | null>(null);
  const [error, setError] = useState('');
  const abort = useRef<AbortController | null>(null);
  useEffect(() => {
    abort.current?.abort();
    const ctl = new AbortController();
    abort.current = ctl;
    setError('');
    Promise.all([getAnalyticsOverview(BFF, '', q), getAnalyticsRevenue(BFF, '', q).catch(() => null), getAnalyticsBookings(BFF, '', q)])
      .then(([o, r, b]) => { if (!ctl.signal.aborted) { setOv(o); setRev(r); setBk(b); } })
      .catch((e) => { if (!ctl.signal.aborted) setError(e instanceof Error ? e.message : 'FAILED'); });
    return () => ctl.abort();
  }, [q.page]);
  const c = ov?.current;
  const p = ov?.previous;
  const locked = ov !== null && !ov.money_visible;
  const showPrev = q.compare === true && rev?.previous != null;
  const trend = (bk?.current.series ?? []).map((s, i) => ({
    bucket: s.bucket,
    bookings: s.bookings,
    captured: rev?.current.series[i]?.captured ?? null,
    ...(showPrev ? { captured_prev: rev?.previous?.series[i]?.captured ?? null } : {}),
  }));
  return (
    <>
      <PageHeader title="Analytics" description="Business KPIs over the selected IST window. Money fields require finance access." />
      <FilterBar exportName="overview" />
      {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
      {!c && !error ? <TableSkeleton rows={3} cols={4} /> : c && (c.bookings === 0 && c.items === 0) ? (
        <EmptyState title="No data for this range" hint="Try a wider window or a different city." />
      ) : c ? (
        <>
          <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
            <Kpi label="Bookings" current={c.bookings} previous={p?.bookings} value={String(c.bookings)} hint="Orders created in the window" />
            <Kpi label="Items booked" current={c.items} previous={p?.items} value={String(c.items)} />
            <Kpi label="Captured" current={c.captured} previous={p?.captured} locked={locked} hint="Verified captures (incl. refundable deposit)" />
            <Kpi label="Net collected" current={c.net} previous={p?.net} locked={locked} hint="Captured minus completed refunds" />
            <Kpi label="Company revenue" current={c.company_revenue} previous={p?.company_revenue} locked={locked} hint="Recognized at settlement, VOID excluded" />
            <Kpi label="Avg order value" current={c.aov} previous={p?.aov} locked={locked} hint="Captured ÷ captured payments" />
            <Kpi label="Cancellation rate" value={pct(c.cancellation_rate)} current={c.cancellation_rate} previous={p?.cancellation_rate} />
            <Kpi label="Utilization" value={pct(c.utilization_pct)} current={c.utilization_pct} previous={p?.utilization_pct} hint="Confirmed occupancy ÷ units × window" />
          </div>
          <Card className="mt-4">
            <CardHeader><CardTitle>Bookings & captured</CardTitle></CardHeader>
            <CardContent>
              <TrendChart data={trend} money={false} lines={[
                { key: 'bookings', label: 'Bookings' },
                { key: 'captured', label: 'Captured (₹)', color: 'var(--success)', axis: 'right' },
                ...(showPrev ? [{ key: 'captured_prev', label: 'Captured prev', color: 'var(--muted-foreground)', dashed: true, axis: 'right' as const }] : []),
              ]} />
            </CardContent>
          </Card>
        </>
      ) : null}
    </>
  );
}
export default function AnalyticsOverview() {
  return <Suspense><Inner /></Suspense>;
}
