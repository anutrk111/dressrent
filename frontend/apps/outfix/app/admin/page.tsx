'use client';
import { useEffect, useState } from 'react';
import { adminApi, type AdminOrder, type OpsTask } from '../../lib/api';
import { inr } from '../../lib/format';

const FLOW = ['CONFIRMED', 'ALTERATION', 'DISPATCHED', 'DELIVERED', 'RETURN_DUE', 'QC', 'COMPLETED'];
const NEXT: Record<string, string> = { CONFIRMED: 'ALTERATION', ALTERATION: 'DISPATCHED', DISPATCHED: 'DELIVERED', DELIVERED: 'RETURN_DUE', RETURN_DUE: 'QC', QC: 'COMPLETED' };

export default function AdminDashboard() {
  const [kpis, setKpis] = useState<Record<string, number> | null>(null);
  const [orders, setOrders] = useState<AdminOrder[]>([]);
  const [queue, setQueue] = useState<OpsTask[]>([]);
  const [err, setErr] = useState('');
  const [msg, setMsg] = useState('');

  async function load() {
    try {
      const [d, o] = await Promise.all([adminApi.dashboard(), adminApi.orders()]);
      setKpis(d.kpis); setOrders(o.orders); setQueue(d.ops_queue ?? []);
    } catch (e) { setErr(e instanceof Error ? e.message : 'load failed'); }
  }
  useEffect(() => { void load(); }, []);

  async function advance(o: AdminOrder) {
    const next = NEXT[o.status];
    if (!next) return;
    try { await adminApi.setOrderStatus(o.id, next); setMsg(`${o.order_number} → ${next}`); await load(); }
    catch (e) { setErr(e instanceof Error ? e.message : 'failed'); }
  }

  return (
    <>
      <div className="console-top"><h1>Dashboard</h1><button className="chip" onClick={() => void load()}>Refresh</button></div>
      {err && <p className="error">{err}</p>}
      {msg && <p className="success">{msg}</p>}
      {kpis && (
        <div className="kpis">
          <div className="kpi"><div className="v">{kpis.active_rentals}</div><div className="l">Active rentals</div></div>
          <div className="kpi"><div className="v">{kpis.orders_total}</div><div className="l">Orders</div></div>
          <div className="kpi"><div className="v">{inr(kpis.revenue_paise)}</div><div className="l">Rental revenue</div></div>
          <div className="kpi"><div className="v">{inr(kpis.deposits_held_paise)}</div><div className="l">Deposits held</div></div>
          <div className="kpi"><div className="v">{kpis.pending_pickups}</div><div className="l">Pending pickups</div></div>
          <div className="kpi"><div className="v">{kpis.published_products}</div><div className="l">Published products</div></div>
          <div className="kpi"><div className="v">{kpis.inventory_units}</div><div className="l">Inventory units</div></div>
        </div>
      )}
      {!kpis && !err && <p className="muted">Loading…</p>}
      <h2 style={{ fontSize: 18, margin: '28px 0 12px' }}>Today's ops queue</h2>
      <div className="card" style={{ padding: '14px 18px', marginBottom: 24 }}>
        {queue.length === 0 ? <p className="muted" style={{ margin: 0 }}>No pickups/dispatches due in the next day.</p> :
          queue.map((t, i) => (
            <div key={i} style={{ display: 'flex', gap: 14, padding: '6px 0', borderBottom: '1px solid var(--line)', fontSize: 13, flexWrap: 'wrap' }}>
              <strong>{t.order}</strong><span>{t.customer}</span><span className="muted">{t.outfit}</span>
              <span className="muted">dispatch {t.dispatch} · deliver {t.delivery} · pickup {t.pickup}</span>
            </div>
          ))}
      </div>
      <h2 style={{ fontSize: 18, margin: '28px 0 12px' }}>Order pipeline</h2>
      <div className="kanban">
        {FLOW.map(stage => {
          const list = orders.filter(o => o.status === stage);
          return (
            <div className="col" key={stage}>
              <h4>{stage.replace('_', ' ')}</h4>
              {list.map(o => (
                <div className="card-mini" key={o.id}>
                  <strong>{o.order_number}</strong><br />{o.customer} · {o.items} item(s)<br />
                  <span className="muted">{inr(o.total_paise)}</span>
                  {NEXT[o.status] && <button className="btn sm" style={{ display: 'block', marginTop: 6 }} onClick={() => void advance(o)}>→ {NEXT[o.status]}</button>}
                </div>
              ))}
              {list.length === 0 && <p className="muted" style={{ fontSize: 12 }}>—</p>}
            </div>
          );
        })}
      </div>
    </>
  );
}
