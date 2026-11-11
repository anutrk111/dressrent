'use client';
import { getAnalyticsBookings } from '@dressrent/api-client';
import type { AnalyticsEnvelope, BookingsReport } from '@dressrent/api-client';
import { Card, CardContent, CardHeader, CardTitle, PageHeader, TableSkeleton } from '@dressrent/ui';
import { Suspense, useEffect, useRef, useState } from 'react';
import { FilterBar, useAnalyticsQuery } from '../../../../components/analytics/filter-bar';
import { TrendChart } from '../../../../components/analytics/charts';
import { Kpi } from '../../../../components/analytics/kpi';
import { BFF } from '../../../../lib/session';

function Inner() {
  const q = useAnalyticsQuery();
  const [r, setR] = useState<AnalyticsEnvelope<BookingsReport> | null>(null);
  const [error, setError] = useState('');
  const abort = useRef<AbortController | null>(null);
  useEffect(() => {
    abort.current?.abort();
    const ctl = new AbortController();
    abort.current = ctl;
    setError('');
    getAnalyticsBookings(BFF, '', q)
      .then((v) => { if (!ctl.signal.aborted) setR(v); })
      .catch((e) => { if (!ctl.signal.aborted) setError(e instanceof Error ? e.message : 'FAILED'); });
    return () => ctl.abort();
  }, [q.page]);
  const t = r?.current.totals;
  const p = r?.previous?.totals;
  const c = r?.current;
  return (
    <>
      <PageHeader title="Bookings" description="Orders, items and cancellations in the window." />
      <FilterBar exportName="bookings" rows={c?.series as unknown as Record<string, unknown>[]} columns={[
        { key: 'bucket', label: 'Bucket' }, { key: 'bookings', label: 'Bookings' },
        { key: 'items', label: 'Items' }, { key: 'cancellations', label: 'Cancellations' },
      ]} />
      {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
      {!t && !error ? <TableSkeleton rows={4} cols={4} /> : t && c ? (
        <>
          <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
            <Kpi label="Bookings" current={t.bookings} previous={p?.bookings} value={String(t.bookings)} />
            <Kpi label="Items booked" current={t.items} previous={p?.items} value={String(t.items)} />
            <Kpi label="Cancellations" current={t.cancellations} previous={p?.cancellations} value={String(t.cancellations)} />
            <Kpi label="Avg lead (days)" value={c.avg_lead_days == null ? '—' : c.avg_lead_days.toFixed(1)} hint="Rental start minus order creation" />
            <Kpi label="Avg rental length (days)" value={c.avg_rental_days == null ? '—' : c.avg_rental_days.toFixed(1)} />
          </div>
          <Card className="mt-4">
            <CardHeader><CardTitle>Trend</CardTitle></CardHeader>
            <CardContent>
              <TrendChart data={c.series as unknown as Record<string, unknown>[]} lines={[
                { key: 'bookings', label: 'Bookings' },
                { key: 'items', label: 'Items', color: 'var(--warning)' },
                { key: 'cancellations', label: 'Cancellations', color: 'var(--destructive)' },
              ]} />
            </CardContent>
          </Card>
          <div className="mt-4 grid gap-4 lg:grid-cols-2">
            <Card>
              <CardHeader><CardTitle>By order state</CardTitle></CardHeader>
              <CardContent>
                <table className="w-full text-sm">
                  <tbody>{c.by_state.map((s) => (
                    <tr key={s.key} className="border-b border-border last:border-0">
                      <td className="py-1.5 font-mono text-xs">{s.key}</td>
                      <td className="py-1.5 text-right tabular-nums">{s.count}</td>
                    </tr>
                  ))}</tbody>
                </table>
              </CardContent>
            </Card>
            <Card>
              <CardHeader><CardTitle>By category</CardTitle></CardHeader>
              <CardContent>
                <table className="w-full text-sm">
                  <tbody>{c.by_category.map((s) => (
                    <tr key={s.key} className="border-b border-border last:border-0">
                      <td className="py-1.5">{s.key}</td>
                      <td className="py-1.5 text-right tabular-nums">{s.count}</td>
                    </tr>
                  ))}</tbody>
                </table>
              </CardContent>
            </Card>
          </div>
        </>
      ) : null}
    </>
  );
}
export default function BookingsPage() {
  return <Suspense><Inner /></Suspense>;
}
