import { api } from '../../../lib/api';
import { cookies } from 'next/headers';
import { inr, fmtDate } from '../../../lib/format';
import { notFound } from 'next/navigation';
import CancelOrderButton from '../../../components/cancel-order-button';
import ReviewForm from '../../../components/review-form';

export const dynamic = 'force-dynamic';

const FLOW = ['CONFIRMED', 'ALTERATION', 'DISPATCHED', 'DELIVERED', 'RETURN_DUE', 'QC', 'COMPLETED'];

export default async function OrderPage({ params, searchParams }: { params: Promise<{ id: string }>; searchParams: Promise<{ placed?: string }> }) {
  const { id } = await params;
  const { placed } = await searchParams;
  let o;
  const token = (await cookies()).get(`outfix_ot_${id}`)?.value;
  try { o = await api.order(id, token); } catch { notFound(); }
  const idx = Math.max(0, FLOW.indexOf(o.order_status));
  return (
    <section className="section">
      {placed === '1' && <p className="success">Order placed — this is a demo; no payment was processed.</p>}
      <h1>Order {o.order_number}</h1>
      <p className="muted">Placed {fmtDate(o.created_at)} · {o.customer_name} · {o.city}</p>
      <p><CancelOrderButton id={o.id} status={o.order_status} />{' '}
        {o.order_status === 'COMPLETED' && o.phone && <ReviewForm orderId={o.id} phone={o.phone} outfitName={o.items[0]?.outfit_name} />}</p>
      <div className="timeline">
        {FLOW.map((s, i) => (
          <div key={s} className={`t ${i < idx ? 'done' : ''} ${i === idx ? 'now' : ''}`}>{s.replace('_', ' ')}</div>
        ))}
      </div>
      {o.shipments && o.shipments.length > 0 && (
        <>
          <h2>Shipping</h2>
          <table className="data" style={{ maxWidth: 640 }}>
            <thead><tr><th>Direction</th><th>Courier</th><th>Waybill</th><th>Status</th><th>Scheduled</th></tr></thead>
            <tbody>
              {o.shipments.map((s, i) => (
                <tr key={i}>
                  <td>{s.direction === 'OUTBOUND' ? 'To you' : 'Return pickup'}</td>
                  <td>{s.courier}</td><td className="muted">{s.waybill ?? '—'}</td>
                  <td><span className="status">{s.status.replace('_', ' ')}</span></td>
                  <td>{fmtDate(s.scheduled)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      )}
      <h2>Items</h2>
      <table className="data">
        <thead><tr><th>Outfit</th><th>Size</th><th>Event</th><th>Delivery</th><th>Return pickup</th><th>Status</th></tr></thead>
        <tbody>
          {o.items.map(i => (
            <tr key={i.id}>
              <td>{i.outfit_name}</td><td>{i.size_label}</td>
              <td>{fmtDate(i.event_date)}</td><td>{fmtDate(i.delivery_date)}</td>
              <td>{fmtDate(i.return_pickup_date)}</td><td><span className="status">{i.booking_status}</span></td>
            </tr>
          ))}
        </tbody>
      </table>
      <h2 style={{ marginTop: 28 }}>Payment & deposit</h2>
      <table className="data" style={{ maxWidth: 560 }}>
        <tbody>
          <tr><td>Rental</td><td>{inr(o.subtotal_rental_paise)}</td></tr>
          <tr><td>Deposit held</td><td>{inr(o.security_deposit_total_paise)}</td></tr>
          <tr><td>Grand total</td><td>{inr(o.grand_total_paise)}</td></tr>
          {o.deposits.map(d => (
            <tr key={d.id}>
              <td>Deposit {d.refund_status.toLowerCase().replace('_', ' ')}</td>
              <td>{inr(d.amount_refunded_paise)} refunded{d.deduction_reason ? ` · ${d.deduction_reason}` : ''}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </section>
  );
}
