'use client';
import { getAnalyticsRevenue } from '@dressrent/api-client';
import type { AnalyticsEnvelope, RevenueReport } from '@dressrent/api-client';
import { Card, CardContent, CardHeader, CardTitle, PageHeader, TableSkeleton } from '@dressrent/ui';
import { Suspense, useEffect, useRef, useState } from 'react';
import { FilterBar, useAnalyticsQuery } from '../../../../components/analytics/filter-bar';
import { StackedBars, TrendChart } from '../../../../components/analytics/charts';
import { Kpi } from '../../../../components/analytics/kpi';
import { BFF } from '../../../../lib/session';

const COLS = [
  { key: 'bucket', label: 'Bucket' }, { key: 'captured', label: 'Captured (paise)' },
  { key: 'refunded', label: 'Refunded' }, { key: 'net', label: 'Net' },
  { key: 'rent', label: 'Rent' }, { key: 'deposit', label: 'Deposit' },
  { key: 'company_revenue', label: 'Company revenue' }, { key: 'payouts', label: 'Payouts' },
];

function Inner() {
  const q = useAnalyticsQuery();
  const [r, setR] = useState<AnalyticsEnvelope<RevenueReport> | null>(null);
  const [error, setError] = useState('');
  const abort = useRef<AbortController | null>(null);
  useEffect(() => {
    abort.current?.abort();
    const ctl = new AbortController();
    abort.current = ctl;
    setError('');
    getAnalyticsRevenue(BFF, '', q)
      .then((v) => { if (!ctl.signal.aborted) setR(v); })
      .catch((e) => { if (!ctl.signal.aborted) setError(e instanceof Error ? e.message : 'FAILED'); });
    return () => ctl.abort();
  }, [q.page]);
  const t = r?.current.totals;
  const p = r?.previous?.totals;
  return (
    <>
      <PageHeader title="Revenue" description="Captured money by bucket. Amounts in paise → INR." />
      <FilterBar exportName="revenue" rows={r?.current.series as unknown as Record<string, unknown>[]} columns={COLS} />
      {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
      {!t && !error ? <TableSkeleton rows={4} cols={4} /> : t ? (
        <>
          <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
            <Kpi label="Captured" current={t.captured} previous={p?.captured} />
            <Kpi label="Refunded" current={t.refunded} previous={p?.refunded} />
            <Kpi label="Net collected" current={t.net} previous={p?.net} />
            <Kpi label="Company revenue" current={t.company_revenue} previous={p?.company_revenue} hint="Recognized at settlement; VOID excluded" />
            <Kpi label="Rent" current={t.rent} previous={p?.rent} />
            <Kpi label="Deposit" current={t.deposit} previous={p?.deposit} />
            <Kpi label="Payouts completed" current={t.payouts} previous={p?.payouts} />
          </div>
          <div className="mt-4 grid gap-4 lg:grid-cols-2">
            <Card>
              <CardHeader><CardTitle>Captured vs refunded vs net</CardTitle></CardHeader>
              <CardContent>
                <TrendChart data={r.current.series as unknown as Record<string, unknown>[]} money lines={[
                  { key: 'captured', label: 'Captured' },
                  { key: 'refunded', label: 'Refunded', color: 'var(--destructive)' },
                  { key: 'net', label: 'Net', color: 'var(--success)' },
                ]} />
              </CardContent>
            </Card>
            <Card>
              <CardHeader><CardTitle>Rent vs deposit</CardTitle></CardHeader>
              <CardContent>
                <StackedBars data={r.current.series as unknown as Record<string, unknown>[]} a={{ key: 'rent', label: 'Rent' }} b={{ key: 'deposit', label: 'Deposit' }} />
              </CardContent>
            </Card>
          </div>
        </>
      ) : null}
    </>
  );
}
export default function RevenuePage() {
  return <Suspense><Inner /></Suspense>;
}
