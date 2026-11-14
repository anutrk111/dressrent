'use client';
import { useState } from 'react';
import { useRouter } from 'next/navigation';
import { api } from '../../../lib/api';

export default function OrderLookup() {
  const router = useRouter();
  const [number, setNumber] = useState('');
  const [phone, setPhone] = useState('');
  const [err, setErr] = useState('');
  const [busy, setBusy] = useState(false);

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    setErr(''); setBusy(true);
    try {
      const r = await api.lookupOrder(number.trim(), phone.trim());
      await fetch('/api/order-session', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ order_id: r.order_id, token: r.access_token }) });
      router.push(`/orders/${r.order_id}`);
    } catch (e) {
      setErr(e instanceof Error && e.message.includes('recovery is not available') ? 'Order recovery is not available right now — use the access link from your confirmation or contact support.' : 'Unable to look up that order. Check the number and phone, or contact support.');
    } finally { setBusy(false); }
  }

  return (
    <form onSubmit={submit} className="card" style={{ maxWidth: 460, margin: '0 auto', padding: 28 }}>
      <h1 style={{ fontSize: 22, marginTop: 0 }}>Track your order</h1>
      <p className="muted" style={{ marginTop: -8 }}>Enter your order number and the phone number used at checkout.</p>
      <label>Order number
        <input required placeholder="OUT-20261111-0000" value={number} onChange={e => setNumber(e.target.value)} />
      </label>
      <label>Phone number
        <input required inputMode="tel" placeholder="9876543210" value={phone} onChange={e => setPhone(e.target.value)} />
      </label>
      {err && <p className="error">{err}</p>}
      <button className="btn block" disabled={busy}>{busy ? 'Looking up…' : 'Find my order'}</button>
      <p className="muted" style={{ fontSize: 12, marginTop: 14, textAlign: 'center' }}>
        Just placed an order? <a href="/checkout">Checkout</a> · Browse <a href="/catalog">rentals</a>
      </p>
    </form>
  );
}
