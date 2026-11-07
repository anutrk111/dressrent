'use client';
import { useCallback, useEffect, useState } from 'react';
import Link from 'next/link';
import { myOrders } from '@dressrent/api-client';
import type { MyOrder } from '@dressrent/api-client';
import { API, day, getToken, setToken } from '../../lib/session';

export default function Account() {
  const token = getToken();
  const [orders, setOrders] = useState<MyOrder[] | null>(null);
  const [error, setError] = useState('');

  const load = useCallback(() => {
    if (!token) { setError('SIGN_IN_REQUIRED'); return; }
    void myOrders(API, token).then((r) => setOrders(r.orders)).catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
  }, [token]);
  useEffect(load, [load]);

  return (
    <main style={{ padding: 24, maxWidth: 640, margin: '0 auto' }}>
      <p><Link href="/">← Catalog</Link></p>
      <h1>My orders</h1>
      {!token ? (
        <p><Link href="/login">Sign in</Link> to see your orders.</p>
      ) : (
        <p><button onClick={() => { setToken(null); location.reload(); }}>Sign out</button></p>
      )}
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
      {error && token ? <p role="alert">Error: {error}</p> : null}
    </main>
  );
}
