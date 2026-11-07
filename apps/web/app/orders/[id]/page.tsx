'use client';
import { useCallback, useEffect, useState } from 'react';
import { useParams } from 'next/navigation';
import Link from 'next/link';
import { cancelItem, getMe, getOrder } from '@dressrent/api-client';
import type { OrderView } from '@dressrent/api-client';
import { BFF, day, paise } from '../../../lib/session';

export default function OrderPage() {
  const { id } = useParams<{ id: string }>();
  const [signedIn, setSignedIn] = useState<boolean | null>(null);
  const [order, setOrder] = useState<OrderView | null>(null);
  const [error, setError] = useState('');

  useEffect(() => { void getMe(BFF, '').then(() => setSignedIn(true)).catch(() => setSignedIn(false)); }, []);
  const load = useCallback(() => {
    if (signedIn !== true) { setError('SIGN_IN_REQUIRED'); return; }
    void getOrder(BFF, '', id).then(setOrder).catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
  }, [id, signedIn]);
  useEffect(load, [load]);

  async function cancel(item: string) {
    setError('');
    try {
      await cancelItem(BFF, '', item);
      load();
    } catch (e) {
      setError(e instanceof Error ? e.message : 'FAILED');
    }
  }

  if (!order) return <main style={{ padding: 24 }}><p>{error || 'Loading…'}</p></main>;
  return (
    <main style={{ padding: 24, maxWidth: 640, margin: '0 auto' }}>
      <p><Link href="/account">← My orders</Link></p>
      <h1>Order {order.order_ref}</h1>
      <p>Status: {order.state}</p>
      <ul style={{ display: 'grid', gap: 12, padding: 0, listStyle: 'none' }}>
        {order.item_details.map((it) => (
          <li key={it.order_item_id} style={{ border: '1px solid #ccc', padding: 12 }}>
            <p>{it.state} · rent {paise(it.rent_paise)} · deposit {paise(it.deposit_paise)}</p>
            <p>{day(it.rental_start)} → {day(it.rental_end)}</p>
            {it.state === 'CONFIRMED' ? (
              <button onClick={() => void cancel(it.order_item_id)}>Cancel this item</button>
            ) : null}
          </li>
        ))}
      </ul>
      {error ? <p role="alert">Error: {error}</p> : null}
    </main>
  );
}
