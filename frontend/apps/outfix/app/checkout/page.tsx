'use client';
import { useState } from 'react';
import { useRouter } from 'next/navigation';
import { useCart } from '../../lib/cart';
import { api } from '../../lib/api';
import { inr } from '../../lib/format';

const CITIES = ['New Delhi', 'Gurgaon', 'Noida', 'Ghaziabad', 'Faridabad'];

export default function CheckoutPage() {
  const { items, clear, remove, orderDays, setOrderDays } = useCart();
  const router = useRouter();
  const [f, setF] = useState({ name: '', phone: '', email: '', address: '', city: CITIES[0], state: 'Delhi', pincode: '', event_date: '', days: orderDays, pay: 'DEMO_UPI' });
  const [err, setErr] = useState('');
  const [coupon, setCoupon] = useState('');
  const [couponMsg, setCouponMsg] = useState('');
  const [couponDisc, setCouponDisc] = useState(0);
  const [busy, setBusy] = useState(false);
  const set = (k: string, v: string | number) => setF(p => ({ ...p, [k]: v }));

  const rental = items.reduce((s, i) => s + (f.days === 8 ? i.product.rental_price_8day_paise : i.product.rental_price_4day_paise), 0);
  const deposit = items.reduce((s, i) => s + i.product.security_deposit_paise, 0);

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    setErr(''); setBusy(true);
    try {
      const r = await api.createOrder({
        customer_name: f.name, phone: f.phone, email: f.email || undefined,
        address: f.address, city: f.city, state: f.state, pincode: f.pincode || undefined,
        event_date: f.event_date, rental_days: f.days,
        items: items.map(i => ({ outfit_id: i.product.id, size: i.size })),
        payment_method: f.pay,
        coupon_code: couponDisc > 0 ? coupon : undefined,
      });
      setOrderDays(f.days);
      clear();
      await fetch('/api/order-session', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ order_id: r.order_id, token: r.access_token }) });
      router.push(`/orders/${r.order_id}?placed=1`);
    } catch (e2) { setErr(e2 instanceof Error ? e2.message : 'order failed'); setBusy(false); }
  }

  if (items.length === 0) return <section className="section"><p className="muted">Your bag is empty.</p></section>;

  return (
    <section className="section">
      <h1>Checkout</h1>
      <p className="muted">Demo checkout — payment is simulated; no money moves.</p>
      <form className="stack" onSubmit={submit} style={{ marginTop: 20 }}>
        <label>Full name<input required value={f.name} onChange={e => set('name', e.target.value)} /></label>
        <label>Mobile<input required type="tel" value={f.phone} onChange={e => set('phone', e.target.value)} placeholder="98XXXXXXXX" /></label>
        <label>Email (optional)<input type="email" value={f.email} onChange={e => set('email', e.target.value)} /></label>
        <label>Delivery address<textarea required rows={2} value={f.address} onChange={e => set('address', e.target.value)} /></label>
        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr 1fr', gap: 12 }}>
          <label>City<select value={f.city} onChange={e => set('city', e.target.value)}>{CITIES.map(c => <option key={c}>{c}</option>)}</select></label>
          <label>State<input value={f.state} onChange={e => set('state', e.target.value)} /></label>
          <label>Pincode<input value={f.pincode} onChange={e => set('pincode', e.target.value)} /></label>
        </div>
        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 12 }}>
          <label>Event date<input required type="date" min={new Date(Date.now() + 86400000 * 3).toISOString().slice(0, 10)} value={f.event_date} onChange={e => set('event_date', e.target.value)} /></label>
          <label>Rental window (whole order)
            <select value={f.days} onChange={e => set('days', Number(e.target.value))}>
              <option value={4}>4 days</option><option value={8}>8 days</option>
            </select>
          </label>
        </div>
        <label>Coupon code (optional)
          <span style={{ display: 'flex', gap: 8 }}>
            <input value={coupon} onChange={e => { setCoupon(e.target.value.toUpperCase()); setCouponDisc(0); setCouponMsg(''); }} placeholder="OUTFIX20" style={{ flex: 1 }} />
            <button type="button" className="btn sm ghost" onClick={async () => {
              try { const r = await api.validateCoupon(coupon, rental); setCouponDisc(r.discount_paise); setCouponMsg('✓ ' + inr(r.discount_paise) + ' off'); }
              catch (e2) { setCouponDisc(0); setCouponMsg(e2 instanceof Error ? e2.message : 'invalid'); }
            }}>Apply</button>
          </span>
          {couponMsg && <span className="muted" style={{ fontSize: 12 }}>{couponMsg}</span>}
        </label>
        <label>Payment method (simulated)
          <select value={f.pay} onChange={e => set('pay', e.target.value)}>
            <option value="DEMO_UPI">UPI (demo)</option>
            <option value="DEMO_CARD">Card (demo)</option>
            <option value="DEMO_COD">Pay on delivery (demo)</option>
          </select>
        </label>
        <div className="card" style={{ padding: '14px 18px' }}>
          {items.map((i, idx) => (
            <div key={idx} style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', padding: '6px 0', borderBottom: '1px solid var(--line)' }}>
              <span>{i.product.name} · {i.size}</span>
              <span style={{ display: 'flex', gap: 10, alignItems: 'center' }}>
                <span className="muted">{inr(f.days === 8 ? i.product.rental_price_8day_paise : i.product.rental_price_4day_paise)}</span>
                <button type="button" className="chip" style={{ fontSize: 11 }} onClick={() => remove(idx)}>Remove</button>
              </span>
            </div>
          ))}
        </div>
        {err && <p className="error">{err}</p>}
        <div style={{ maxWidth: 360 }}>
          <div className="summary-row"><span>{items.length} item(s) · {f.days}-day rental</span><span>{inr(rental)}</span></div>
          <div className="summary-row"><span>Refundable deposit</span><span>{inr(deposit)}</span></div>
          {couponDisc > 0 && <div className="summary-row"><span>Coupon {coupon}</span><span>− {inr(couponDisc)}</span></div>}
          <div className="summary-row total"><span>Total</span><span>{inr(rental - couponDisc + deposit)}</span></div>
        </div>
        <button className="btn" disabled={busy || !f.event_date}>{busy ? 'Placing order…' : 'Place order (demo)'}</button>
      </form>
    </section>
  );
}
