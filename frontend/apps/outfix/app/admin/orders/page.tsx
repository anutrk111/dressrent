'use client';
import { useEffect, useState } from 'react';
import { adminApi, type AdminOrder, type AdminOrderDetail } from '../../../lib/api';
import { inr, fmtDate } from '../../../lib/format';

const FLOW = ['CONFIRMED', 'ALTERATION', 'DISPATCHED', 'DELIVERED', 'RETURN_DUE', 'QC', 'COMPLETED'];
const NEXT: Record<string, string> = { CONFIRMED: 'ALTERATION', ALTERATION: 'DISPATCHED', DISPATCHED: 'DELIVERED', DELIVERED: 'RETURN_DUE', RETURN_DUE: 'QC', QC: 'COMPLETED' };

export default function AdminOrders() {
  const [orders, setOrders] = useState<AdminOrder[]>([]);
  const [err, setErr] = useState('');
  const [msg, setMsg] = useState('');
  const [openId, setOpenId] = useState<string | null>(null);
  const [detail, setDetail] = useState<AdminOrderDetail | null>(null);

  async function load() {
    try { setOrders((await adminApi.orders()).orders); } catch (e) { setErr(e instanceof Error ? e.message : 'load failed'); }
  }
  useEffect(() => { void load(); }, []);

  async function toggleDetail(o: AdminOrder) {
    if (openId === o.id) { setOpenId(null); setDetail(null); return; }
    setOpenId(o.id); setDetail(null);
    try { setDetail(await adminApi.orderDetail(o.id)); } catch (e) { setErr(e instanceof Error ? e.message : 'failed'); }
  }
  async function cancel(o: AdminOrder) {
    if (!window.confirm(`Cancel ${o.order_number}? Units will be restocked and deposit queued for refund.`)) return;
    try { await adminApi.cancelOrder(o.id); setMsg(`${o.order_number} cancelled`); setOpenId(null); setDetail(null); await load(); }
    catch (e) { setErr(e instanceof Error ? e.message : 'cancel failed'); }
  }
  async function advance(o: AdminOrder) {
    const next = NEXT[o.status];
    if (!next) return;
    try { await adminApi.setOrderStatus(o.id, next); setMsg(`${o.order_number} → ${next}`); await load(); }
    catch (e) { setErr(e instanceof Error ? e.message : 'failed'); }
  }

  return (
    <>
      <div className="console-top"><h1>Orders</h1><button className="chip" onClick={() => void load()}>Refresh</button></div>
      {err && <p className="error">{err}</p>}
      {msg && <p className="success">{msg}</p>}
      <div className="kanban">
        {FLOW.map(stage => {
          const list = orders.filter(o => o.status === stage);
          return (
            <div className="col" key={stage}>
              <h4>{stage.replace('_', ' ')}</h4>
              {list.map(o => (
                <div className="card-mini" key={o.id}>
                  <strong>{o.order_number}</strong>{' '}
                  <button className="chip" style={{ fontSize: 10, padding: '2px 8px' }} onClick={() => void toggleDetail(o)}>details</button><br />{o.customer} · {o.phone}<br />
                  <span className="muted">{inr(o.total_paise)} · {fmtDate(o.created_at)}</span>
                  {NEXT[o.status] && <button className="btn sm" style={{ display: 'block', marginTop: 6 }} onClick={() => void advance(o)}>→ {NEXT[o.status]}</button>}
                  {['CONFIRMED','ALTERATION'].includes(o.status) && <button className="btn sm ghost" style={{ display: 'block', marginTop: 4 }} onClick={() => void cancel(o)}>Cancel</button>}
                </div>
              ))}
              {openId && orders.some(o => o.id === openId) && (
                <div className="card" style={{ padding: 12, fontSize: 12, background: '#fff' }}>
                  {!detail ? <span className="muted">Loading…</span> : (
                    <>
                      <strong>{detail.order_number}</strong> · {detail.customer} · {detail.phone}<br />
                      <span className="muted">{detail.address}, {detail.city} {detail.pincode}</span><br />
                      {detail.items.map((it, i) => <div key={i}>{it.name} · {it.size} · event {it.event_date} · dispatch {it.dispatch_date} · deliver {it.delivery_date} · pickup {it.pickup_date}</div>)}
                      <div style={{ marginTop: 6 }}>Total {inr(detail.total_paise)} · {detail.payment_method} · {detail.payment_status}</div>
                    </>
                  )}
                </div>
              )}
              {list.length === 0 && <p className="muted" style={{ fontSize: 12 }}>—</p>}
            </div>
          );
        })}
      </div>
    </>
  );
}
