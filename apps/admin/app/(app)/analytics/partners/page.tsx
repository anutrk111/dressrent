'use client';
import { getAnalyticsPartners } from '@dressrent/api-client';
import type { AnalyticsEnvelope, PartnerRow } from '@dressrent/api-client';
import { Badge, Card, CardContent, CardHeader, CardTitle, PageHeader, TableSkeleton } from '@dressrent/ui';
import { Suspense, useEffect, useRef, useState } from 'react';
import { FilterBar, useAnalyticsQuery } from '../../../../components/analytics/filter-bar';
import { fmtPaise } from '../../../../components/analytics/kpi';
import { BFF } from '../../../../lib/session';

const TYPES = ['', 'INDIVIDUAL', 'BOUTIQUE', 'COMPANY'] as const;

function Inner() {
  const q = useAnalyticsQuery();
  const [ptype, setPtype] = useState('');
  const [r, setR] = useState<AnalyticsEnvelope<PartnerRow[]> | null>(null);
  const [error, setError] = useState('');
  const abort = useRef<AbortController | null>(null);
  useEffect(() => {
    abort.current?.abort();
    const ctl = new AbortController();
    abort.current = ctl;
    setError('');
    getAnalyticsPartners(BFF, '', { ...q, partner_type: (ptype || undefined) as PartnerRow['kind'] as never })
      .then((v) => { if (!ctl.signal.aborted) setR(v); })
      .catch((e) => { if (!ctl.signal.aborted) setError(e instanceof Error ? e.message : 'FAILED'); });
    return () => ctl.abort();
  }, [q.page, ptype]);
  const rows = r?.current;
  const locked = r !== null && !r.money_visible;
  return (
    <>
      <PageHeader title="Partner performance" description="Per-partner GMV, owner share, payouts and open payable." />
      <FilterBar exportName="partners" rows={rows as unknown as Record<string, unknown>[]} columns={[
        { key: 'display_name', label: 'Partner' }, { key: 'kind', label: 'Type' },
        { key: 'active_listings', label: 'Active listings' }, { key: 'items_booked', label: 'Items' },
        { key: 'rent_gmv', label: 'Rent GMV' }, { key: 'owner_share', label: 'Owner share' },
        { key: 'payouts_completed', label: 'Payouts' }, { key: 'open_payable', label: 'Open payable' },
      ]} />
      <div className="mb-3 flex gap-1">
        {TYPES.map((t) => (
          <button key={t || 'all'} onClick={() => setPtype(t)}
            className={`rounded-md px-3 py-1.5 text-sm ${ptype === t ? 'bg-primary/10 font-medium text-primary' : 'text-muted-foreground hover:bg-muted'}`}>
            {t || 'All'}
          </button>
        ))}
      </div>
      {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
      {!rows && !error ? <TableSkeleton rows={6} cols={4} /> : rows ? (
        <Card><CardHeader><CardTitle>{rows.length} partner(s)</CardTitle></CardHeader>
          <CardContent>
            <table className="w-full text-sm">
              <thead><tr className="border-b border-border text-left text-xs text-muted-foreground">
                <th className="py-2">Partner</th><th>Type</th><th className="text-right">Listings</th>
                <th className="text-right">Items</th><th className="text-right">Rent GMV</th>
                <th className="text-right">Owner share</th><th className="text-right">Payouts</th><th className="text-right">Open payable</th>
              </tr></thead>
              <tbody>{rows.map((r) => (
                <tr key={r.partner_id} className="border-b border-border last:border-0">
                  <td className="py-1.5 font-medium">{r.display_name || r.partner_id.slice(0, 8)}</td>
                  <td><Badge variant="outline">{r.kind}</Badge></td>
                  <td className="text-right tabular-nums">{r.active_listings}</td>
                  <td className="text-right tabular-nums">{r.items_booked}</td>
                  <td className="text-right tabular-nums">{locked ? '—' : fmtPaise(r.rent_gmv)}</td>
                  <td className="text-right tabular-nums">{locked ? '—' : fmtPaise(r.owner_share)}</td>
                  <td className="text-right tabular-nums">{locked ? '—' : fmtPaise(r.payouts_completed)}</td>
                  <td className="text-right tabular-nums">{locked ? '—' : fmtPaise(r.open_payable)}</td>
                </tr>
              ))}</tbody>
            </table>
          </CardContent></Card>
      ) : null}
    </>
  );
}
export default function PartnersPage() {
  return <Suspense><Inner /></Suspense>;
}
