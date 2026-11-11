'use client';
import { getAnalyticsFunnel } from '@dressrent/api-client';
import type { AnalyticsEnvelope, FunnelReport } from '@dressrent/api-client';
import { Card, CardContent, CardHeader, CardTitle, PageHeader, TableSkeleton } from '@dressrent/ui';
import { Suspense, useEffect, useRef, useState } from 'react';
import { FilterBar, useAnalyticsQuery } from '../../../../components/analytics/filter-bar';
import { FunnelChart } from '../../../../components/analytics/charts';
import { Kpi, pct } from '../../../../components/analytics/kpi';
import { BFF } from '../../../../lib/session';

function Inner() {
  const q = useAnalyticsQuery();
  const [r, setR] = useState<AnalyticsEnvelope<FunnelReport> | null>(null);
  const [error, setError] = useState('');
  const abort = useRef<AbortController | null>(null);
  useEffect(() => {
    abort.current?.abort();
    const ctl = new AbortController();
    abort.current = ctl;
    setError('');
    getAnalyticsFunnel(BFF, '', q)
      .then((v) => { if (!ctl.signal.aborted) setR(v); })
      .catch((e) => { if (!ctl.signal.aborted) setError(e instanceof Error ? e.message : 'FAILED'); });
    return () => ctl.abort();
  }, [q.page]);
  const c = r?.current;
  return (
    <>
      <PageHeader title="Funnel" description="Server-side funnel from DB records (Phase 1)." />
      <FilterBar exportName="funnel" rows={c?.stages as unknown as Record<string, unknown>[]} columns={[
        { key: 'key', label: 'Stage' }, { key: 'label', label: 'Label' },
        { key: 'count', label: 'Count' }, { key: 'distinct_users', label: 'Distinct users' },
      ]} />
      {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
      {!c && !error ? <TableSkeleton rows={4} cols={4} /> : c ? (
        <>
          <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
            <Kpi label="Hold expiry rate" value={pct(c.hold_expiry_rate)} hint="Expired holds ÷ holds created in window" />
            <Kpi label="Try-on sessions" value={String(c.tryon_sessions)} />
          </div>
          <Card className="mt-4">
            <CardHeader><CardTitle>Quote → order funnel</CardTitle></CardHeader>
            <CardContent><FunnelChart stages={c.stages} /></CardContent>
          </Card>
          <Card className="mt-4 border-info/40 bg-info/5">
            <CardContent className="pt-4">
              <p className="text-sm text-muted-foreground">Browse/listing-view funnel arrives with Phase 2 (PostHog) — this view covers only transactional records.</p>
            </CardContent>
          </Card>
        </>
      ) : null}
    </>
  );
}
export default function FunnelPage() {
  return <Suspense><Inner /></Suspense>;
}
