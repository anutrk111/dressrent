'use client';
import Link from 'next/link';
import { useRouter } from 'next/navigation';
import { useCallback, useEffect, useState } from 'react';
import { getMe, myOrders } from '@dressrent/api-client';
import type { MyOrder } from '@dressrent/api-client';
import { Button, Column, DataTable, DateTimeText, PageHeader, StatusBadge } from '@dressrent/ui';
import { BFF } from '../../lib/session';
import { SiteHeader } from '../../components/site-header';

export default function Account() {
  const router = useRouter();
  const [me, setMe] = useState<{ mobile: string } | null>(null);
  const [orders, setOrders] = useState<MyOrder[] | null>(null);
  const [error, setError] = useState('');
  useEffect(() => {
    void getMe(BFF, '').then((m) => setMe(m as { mobile: string })).catch(() => router.replace('/login?next=/account'));
  }, [router]);
  const load = useCallback(() => {
    void myOrders(BFF, '').then((r) => setOrders(r.orders)).catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
  }, []);
  useEffect(() => { if (me) load(); }, [me, load]);
  const cols: Column<MyOrder>[] = [
    { key: 'ref', header: 'Order', cell: (o) => <Link href={`/orders/${o.order_id}`} className="font-medium text-primary hover:underline">{o.order_ref}</Link> },
    { key: 'items', header: 'Items', cell: (o) => o.item_count },
    { key: 'state', header: 'State', cell: (o) => <StatusBadge state={o.state} /> },
    { key: 'created', header: 'Placed', cell: (o) => <DateTimeText iso={o.created_at} /> },
  ];
  return (
    <>
      <SiteHeader />
      <main className="mx-auto max-w-4xl px-4 py-8">
        <PageHeader title="My orders" description={me ? `Signed in as ${me.mobile}` : undefined} />
        {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
        <DataTable columns={cols} rows={orders} loading={orders === null && !error && !!me} rowKey={(o) => o.order_id}
          empty={{ title: 'No orders yet', hint: 'Your rentals appear here after checkout.' }} />
        {orders !== null && orders.length === 0 ? <div className="mt-4"><Link href="/"><Button variant="secondary">Browse catalog</Button></Link></div> : null}
      </main>
    </>
  );
}
