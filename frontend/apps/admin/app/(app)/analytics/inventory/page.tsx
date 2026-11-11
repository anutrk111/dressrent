'use client';
import { getAnalyticsInventory } from '@dressrent/api-client';
import type { AnalyticsEnvelope, InventoryReport } from '@dressrent/api-client';
import { Card, CardContent, CardHeader, CardTitle, PageHeader, TableSkeleton } from '@dressrent/ui';
import { Suspense, useEffect, useRef, useState } from 'react';
import { FilterBar, useAnalyticsQuery } from '../../../../components/analytics/filter-bar';
import { MixBar } from '../../../../components/analytics/charts';
import { Kpi, fmtPaise, pct } from '../../../../components/analytics/kpi';
import { BFF } from '../../../../lib/session';

function Inner() {
  const q = useAnalyticsQuery();
  const [r, setR] = useState<AnalyticsEnvelope<InventoryReport> | null>(null);
  const [error, setError] = useState('');
  const abort = useRef<AbortController | null>(null);
  useEffect(() => {
    abort.current?.abort();
    const ctl = new AbortController();
    abort.current = ctl;
    setError('');
    getAnalyticsInventory(BFF, '', q)
      .then((v) => { if (!ctl.signal.aborted) setR(v); })
      .catch((e) => { if (!ctl.signal.aborted) setError(e instanceof Error ? e.message : 'FAILED'); });
    return () => ctl.abort();
  }, [q.page]);
  const c = r?.current;
  const locked = r !== null && !r.money_visible;
  return (
    <>
      <PageHeader title="Inventory & ops" description="Utilization, unit mix and listing movement." />
      <FilterBar exportName="inventory" rows={c?.top_listings as unknown as Record<string, unknown>[]} columns={[
        { key: 'listing_id', label: 'Listing' }, { key: 'category', label: 'Category' },
        { key: 'items', label: 'Items' }, { key: 'rent', label: 'Rent (paise)' },
      ]} />
      {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
      {!c && !error ? <TableSkeleton rows={4} cols={4} /> : c ? (
        <>
          <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
            <Kpi label="Utilization" value={pct(c.utilization_pct)} current={c.utilization_pct} previous={r?.previous?.utilization_pct} hint="Confirmed occupancy ÷ non-retired units × window" />
          </div>
          <div className="mt-4 grid gap-4 lg:grid-cols-3">
            <Card><CardHeader><CardTitle>Readiness mix</CardTitle></CardHeader>
              <CardContent><MixBar data={c.readiness_mix} /></CardContent></Card>
            <Card><CardHeader><CardTitle>Custody mix</CardTitle></CardHeader>
              <CardContent><MixBar data={c.custody_mix} /></CardContent></Card>
            <Card><CardHeader><CardTitle>Slot capacity</CardTitle></CardHeader>
              <CardContent>
                <table className="w-full text-sm">
                  <tbody>{c.slot_capacity.map((s) => (
                    <tr key={s.kind} className="border-b border-border last:border-0">
                      <td className="py-1.5 font-mono text-xs">{s.kind}</td>
                      <td className="py-1.5 text-right tabular-nums">{s.confirmed}/{s.capacity}</td>
                      <td className="py-1.5 text-right tabular-nums">{pct(s.pct)}</td>
                    </tr>
                  ))}</tbody>
                </table>
              </CardContent></Card>
          </div>
          <div className="mt-4 grid gap-4 lg:grid-cols-2">
            <Card><CardHeader><CardTitle>Top listings</CardTitle></CardHeader>
              <CardContent>
                <table className="w-full text-sm">
                  <tbody>{c.top_listings.map((l) => (
                    <tr key={l.listing_id} className="border-b border-border last:border-0">
                      <td className="py-1.5">{l.category ?? l.listing_id.slice(0, 8)}</td>
                      <td className="py-1.5 text-right tabular-nums">{l.items}</td>
                      <td className="py-1.5 text-right tabular-nums">{locked ? '—' : fmtPaise(l.rent)}</td>
                    </tr>
                  ))}</tbody>
                </table>
              </CardContent></Card>
            <Card><CardHeader><CardTitle>Idle listings</CardTitle></CardHeader>
              <CardContent>
                <table className="w-full text-sm">
                  <tbody>{c.idle_listings.map((l) => (
                    <tr key={l.listing_id} className="border-b border-border last:border-0">
                      <td className="py-1.5">{l.category ?? l.listing_id.slice(0, 8)}</td>
                      <td className="py-1.5 text-right text-xs text-muted-foreground">{l.created_at ? new Date(l.created_at).toLocaleDateString('en-IN') : '—'}</td>
                    </tr>
                  ))}</tbody>
                </table>
              </CardContent></Card>
          </div>
        </>
      ) : null}
    </>
  );
}
export default function InventoryPage() {
  return <Suspense><Inner /></Suspense>;
}
