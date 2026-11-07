'use client';
import { useEffect, useState } from 'react';
import { useParams } from 'next/navigation';
import Link from 'next/link';
import {
  createCheckout,
  createPaymentOrder,
  createQuote,
  currentAgreement,
  getListing,
  listSlots,
} from '@dressrent/api-client';
import type { ListingDetail, OpenSlot } from '@dressrent/api-client';
import { getMe } from '@dressrent/api-client';
import { BFF, day, paise } from '../../../lib/session';

export default function ListingPage() {
  const { id } = useParams<{ id: string }>();
  const [signedIn, setSignedIn] = useState<boolean | null>(null);
  const [detail, setDetail] = useState<ListingDetail | null>(null);
  const [slots, setSlots] = useState<OpenSlot[]>([]);
  const [unit, setUnit] = useState('');
  const [slot, setSlot] = useState('');
  const [pincode, setPincode] = useState('');
  const [start, setStart] = useState('');
  const [end, setEnd] = useState('');
  const [accepted, setAccepted] = useState(false);
  const [done, setDone] = useState<{ order: string; note: string } | null>(null);
  const [error, setError] = useState('');

  useEffect(() => {
    void getListing(BFF, id).then((d) => setDetail(d.detail)).catch(() => setError('NOT_FOUND'));
  }, [id]);
  useEffect(() => { void getMe(BFF, '').then(() => setSignedIn(true)).catch(() => setSignedIn(false)); }, []);
  useEffect(() => {
    if (signedIn) void listSlots(BFF, '', 'DELIVERY').then((s) => setSlots(s.slots)).catch(() => {});
  }, [signedIn]);

  async function book() {
    setError('');
    if (!signedIn) { setError('SIGN_IN_REQUIRED'); return; }
    try {
      const q = await createQuote(BFF, '', [{
        unit_id: unit,
        rental_start: `${start}T00:00:00Z`,
        rental_end: `${end}T00:00:00Z`,
        delivery_slot_id: slot || undefined,
        delivery_pincode: pincode || undefined,
      }]);
      const ag = await currentAgreement(BFF, '', 'CUSTOMER');
      const c = await createCheckout(BFF, '', q.quote_id, ag.agreement_id);
      const p = await createPaymentOrder(BFF, '', c.checkout_session_id);
      setDone({ order: c.checkout_session_id, note: `Payment initiated for ${paise(p.amount_paise)}. Confirmation arrives via the payment provider webhook.` });
    } catch (e) {
      setError(e instanceof Error ? e.message : 'FAILED');
    }
  }

  if (!detail) return <main style={{ padding: 24 }}><p>{error || 'Loading…'}</p></main>;
  return (
    <main style={{ padding: 24, maxWidth: 560, margin: '0 auto' }}>
      <p><Link href="/">← Catalog</Link></p>
      <h1>{detail.category}</h1>
      <p>Rent {paise(detail.rent_paise)} · Deposit {paise(detail.deposit_paise)} · terms v{detail.term_revision}</p>
      {detail.commitment_end ? <p>Available until {day(detail.commitment_end)}</p> : null}
      {done ? (
        <section>
          <h2>Checkout started</h2>
          <p>{done.note}</p>
          <p><Link href="/account">Track in My orders</Link></p>
        </section>
      ) : (
        <section style={{ display: 'grid', gap: 12 }}>
          {signedIn === false ? <p role="alert"><Link href="/login">Sign in</Link> to book.</p> : null}
          <label>Size/unit
            <select value={unit} onChange={(e) => setUnit(e.target.value)}>
              <option value="">Select…</option>
              {detail.units.map((u) => <option key={u.unit_id} value={u.unit_id}>{u.size_label}</option>)}
            </select>
          </label>
          <label>Rental start<input type="date" value={start} onChange={(e) => setStart(e.target.value)} /></label>
          <label>Rental end<input type="date" value={end} onChange={(e) => setEnd(e.target.value)} /></label>
          <label>Delivery slot
            <select value={slot} onChange={(e) => setSlot(e.target.value)}>
              <option value="">Select…</option>
              {slots.map((s) => <option key={s.slot_id} value={s.slot_id}>{day(s.starts_at)} – {day(s.ends_at)}</option>)}
            </select>
          </label>
          <label>Delivery pincode<input value={pincode} onChange={(e) => setPincode(e.target.value)} inputMode="numeric" /></label>
          <label><input type="checkbox" checked={accepted} onChange={(e) => setAccepted(e.target.checked)} /> I accept the rental agreement</label>
          <button disabled={!signedIn || !unit || !start || !end || !accepted} onClick={() => void book()}>Book and pay</button>
        </section>
      )}
      {error ? <p role="alert">Error: {error}</p> : null}
    </main>
  );
}
