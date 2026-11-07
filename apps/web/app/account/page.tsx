'use client';
import { useCallback, useEffect, useState } from 'react';
import Link from 'next/link';
import { getMe, myOrders } from '@dressrent/api-client';
import type { MyOrder } from '@dressrent/api-client';
import { BFF, day, signOut } from '../../lib/session';

export default function Account() {
  const [signedIn, setSignedIn] = useState<boolean | null>(null);
  const [orders, setOrders] = useState<MyOrder[] | null>(null);
  const [error, setError] = useState('');

  useEffect(() => {
    void getMe(BFF, '').then(() => setSignedIn(true)).catch(() => setSignedIn(false));
  }, []);
  const load = useCallback(() => {
    if (signedIn !== true) { setError('SIGN_IN_REQUIRED'); return; }
    void myOrders(BFF, '').then((r) => setOrders(r.orders)).catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
  }, [signedIn]);
  useEffect(load, [load]);

  return (
    <main style={{ padding: 24, maxWidth: 640, margin: '0 auto' }}>
      <p><Link href="/">← Catalog</Link></p>
      <h1>My orders</h1>
      {signedIn === false ? (
        <p><Link href="/login">Sign in</Link> to see your orders.</p>
      ) : signedIn ? (
        <p><button onClick={() => void signOut().then(() => location.reload())}>Sign out</button></p>
      ) : null}
      {orders ? (
        orders.length === 0 ? <p>No orders yet.</p> : (
          <ul style={{ display: 'grid', gap: 12, padding: 0, listStyle: 'none' }}>
            {orders.map((o) => (
              <li key={o.order_id} style={{ border: '1px solid #ccc', padding: 12 }}>
                <Link href={`/orders/${o.order_id}`}>{o.order_ref}</Link>
                <p>{o.state} · {o.item_count} item(s) · {day(o.created_at)}</p>
              </li>
            ))}
          </ul>
        )
      ) : null}
      {error && signedIn ? <p role="alert">Error: {error}</p> : null}
    </main>
  );
}
