'use client';
import { listAdminOrders } from '@dressrent/api-client';
import type { AdminOrder } from '@dressrent/api-client';
import { Card, CardContent, DateTimeText, IdChip, PageHeader, StatusBadge } from '@dressrent/ui';
import Link from 'next/link';
import { useEffect, useState } from 'react';
import { BFF } from '../../../../lib/session';

/** PDF P2 booking lanes — orders grouped by real state into columns. */
const LANE_ORDER = ['PENDING', 'CONFIRMED', 'DISPATCHED', 'DELIVERED', 'RETURNED', 'CANCELLED'];
const LANE_LABEL: Record<string, string> = {
  PENDING: 'Awaiting confirmation', CONFIRMED: 'Confirmed', DISPATCHED: 'Out for delivery',
  DELIVERED: 'With customer', RETURNED: 'Returned', CANCELLED: 'Cancelled',
};

export default function Orders() {
  const [rows, setRows] = useState<AdminOrder[] | null>(null);
  const [error, setError] = useState('');
  useEffect(() => {
    void listAdminOrders(BFF, '').then((r) => setRows(r.orders)).catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
  }, []);
  const lanes = new Map<string, AdminOrder[]>();
  for (const o of rows ?? []) {
    const k = o.state.toUpperCase();
    lanes.set(k, [...(lanes.get(k) ?? []), o]);
  }
  const ordered = [...lanes.keys()].sort((a, b) => {
    const ia = LANE_ORDER.indexOf(a), ib = LANE_ORDER.indexOf(b);
    return (ia === -1 ? 99 : ia) - (ib === -1 ? 99 : ib);
  });
  return (
    <>
      <PageHeader title="Bookings" description="Rental bookings grouped into lanes by order state — open a booking for items, visits, payments and timeline." />
      {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
      {rows === null && !error ? <p className="text-sm text-muted-foreground">Loading…</p> : null}
      {rows !== null && rows.length === 0 ? (
        <Card><CardContent className="p-6 text-sm text-muted-foreground">No bookings yet.</CardContent></Card>
      ) : null}
      <div className="flex gap-4 overflow-x-auto pb-4">
        {ordered.map((state) => (
          <div key={state} className="w-72 shrink-0">
            <p className="mb-2 text-xs font-semibold uppercase tracking-wide text-muted-foreground">
              {LANE_LABEL[state] ?? state} · {lanes.get(state)!.length}
            </p>
            <div className="grid gap-3">
              {lanes.get(state)!.map((o) => (
                <Link key={o.id} href={`/finance/orders/${o.id}`} className="block">
                <Card className="transition-colors hover:border-primary/50">
                  <CardContent className="p-3">
                    <div className="mb-1 flex items-center justify-between">
                      <span className="font-mono text-xs font-medium">{o.order_ref}</span>
                      <StatusBadge state={o.state} />
                    </div>
                    <p className="mb-1 text-xs text-muted-foreground">Customer <IdChip value={o.user_id} /></p>
                    <DateTimeText iso={o.created_at} />
                  </CardContent>
                </Card>
                </Link>
              ))}
            </div>
          </div>
        ))}
      </div>
    </>
  );
}
