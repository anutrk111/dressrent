'use client';
import { getAdminOrder } from '@dressrent/api-client';
import type { AdminOrderDetail } from '@dressrent/api-client';
import { Card, CardContent, CardHeader, CardTitle, DateTimeText, IdChip, PageHeader, StatusBadge } from '@dressrent/ui';
import { useParams } from 'next/navigation';
import { useEffect, useState } from 'react';
import { BFF } from '../../../../../lib/session';

const inr = (p: number) => `₹${(p / 100).toLocaleString('en-IN')}`;

export default function OrderDetail() {
  const { id } = useParams<{ id: string }>();
  const [o, setO] = useState<AdminOrderDetail | null>(null);
  const [missing, setMissing] = useState(false);
  const [error, setError] = useState('');
  const [loading, setLoading] = useState(true);
  useEffect(() => {
    void getAdminOrder(BFF, '', id)
      .then((r) => { if (r.order) setO(r.order); else setMissing(true); })
      .catch((e) => setError(e instanceof Error ? e.message : 'FAILED'))
      .finally(() => setLoading(false));
  }, [id]);
  if (loading) return <p className="text-sm text-muted-foreground">Loading booking…</p>;
  if (missing) return <p className="text-sm text-muted-foreground">Booking not found.</p>;
  if (error) return <p role="alert" className="text-sm text-destructive">Error: {error}</p>;
  if (!o) return null;
  return (
    <>
      <PageHeader title={`Booking ${o.order_ref}`} description={`Order state: ${o.state} · created `} />
      <div className="grid gap-4 lg:grid-cols-3">
        <div className="grid gap-4 lg:col-span-2">
          <Card>
            <CardHeader><CardTitle className="text-sm">Items</CardTitle></CardHeader>
            <CardContent className="grid gap-2">
              {o.items.length === 0 ? <p className="text-xs text-muted-foreground">No items.</p> : null}
              {o.items.map((i) => (
                <div key={i.id} className="rounded-md border border-border p-3 text-sm">
                  <div className="mb-1 flex items-center justify-between">
                    <span className="font-medium">{i.garment_name ?? 'Garment'} {i.size_label ? `· ${i.size_label}` : ''}</span>
                    <StatusBadge state={i.state} />
                  </div>
                  <p className="text-xs text-muted-foreground">
                    Unit {i.unit_serial ?? <IdChip value={i.id} />} · rent {inr(i.rent_paise)} · deposit {inr(i.deposit_paise)}
                  </p>
                  {i.rental_start && i.rental_end ? (
                    <p className="mt-1 text-xs text-muted-foreground">
                      Rental <DateTimeText iso={i.rental_start} /> → <DateTimeText iso={i.rental_end} />
                    </p>
                  ) : null}
                </div>
              ))}
            </CardContent>
          </Card>
          <Card>
            <CardHeader><CardTitle className="text-sm">Visits</CardTitle></CardHeader>
            <CardContent className="grid gap-2">
              {o.visits.length === 0 ? <p className="text-xs text-muted-foreground">No visits scheduled.</p> : null}
              {o.visits.map((v) => (
                <div key={v.id} className="flex items-center justify-between rounded-md border border-border p-3 text-sm">
                  <span className="capitalize">{v.kind.toLowerCase()} · {v.city_name ?? '—'} · {v.item_refcount} item{v.item_refcount === 1 ? '' : 's'}</span>
                  <span className="flex items-center gap-2">
                    {v.slot_start ? <DateTimeText iso={v.slot_start} /> : null}
                    <StatusBadge state={v.state} />
                  </span>
                </div>
              ))}
            </CardContent>
          </Card>
          <Card>
            <CardHeader><CardTitle className="text-sm">Timeline</CardTitle></CardHeader>
            <CardContent>
              <ul className="grid gap-1 text-xs">
                {o.timeline.map((t, i) => (
                  <li key={i} className="flex items-center justify-between gap-2">
                    <span>{t.summary}</span>
                    <DateTimeText iso={t.at} />
                  </li>
                ))}
              </ul>
            </CardContent>
          </Card>
        </div>
        <div className="grid gap-4">
          <Card>
            <CardHeader><CardTitle className="text-sm">Customer</CardTitle></CardHeader>
            <CardContent className="text-sm">
              <p className="mb-1">User <IdChip value={o.user_id} /></p>
              {o.customer_mobile_masked ? <p>Mobile {o.customer_mobile_masked}</p> : <p className="text-xs text-muted-foreground">Mobile not available.</p>}
              <p className="mt-2 text-xs text-muted-foreground">Created <DateTimeText iso={o.created_at} /></p>
            </CardContent>
          </Card>
          <Card>
            <CardHeader><CardTitle className="text-sm">Payments</CardTitle></CardHeader>
            <CardContent className="grid gap-2">
              {o.payments.length === 0 ? <p className="text-xs text-muted-foreground">No payments recorded.</p> : null}
              {o.payments.map((p) => (
                <div key={p.id} className="rounded-md border border-border p-3 text-sm">
                  <div className="mb-1 flex items-center justify-between">
                    <span className="font-medium">{inr(p.amount_paise)}</span>
                    <StatusBadge state={p.state} />
                  </div>
                  <p className="text-xs text-muted-foreground">
                    {p.provider ? `Provider: ${p.provider}` : 'Provider: internal'} · verified {p.verified_by ?? '—'}
                  </p>
                  <p className="mt-1 text-xs text-muted-foreground">Created <DateTimeText iso={p.created_at} /></p>
                </div>
              ))}
            </CardContent>
          </Card>
        </div>
      </div>
    </>
  );
}
