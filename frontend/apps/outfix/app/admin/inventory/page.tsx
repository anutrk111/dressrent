'use client';
import { useEffect, useState } from 'react';
import { adminApi, type AdminUnit } from '../../../lib/api';

const STATUSES = ['ALL', 'AVAILABLE', 'RESERVED', 'IN_TRANSIT', 'WITH_CUSTOMER', 'RETURN_QC', 'DRY_CLEANING', 'ALTERATION', 'RETIRED'];

export default function AdminInventory() {
  const [units, setUnits] = useState<AdminUnit[]>([]);
  const [filter, setFilter] = useState('ALL');
  const [q, setQ] = useState('');
  const [err, setErr] = useState('');
  const [msg, setMsg] = useState('');

  async function load() {
    try { setUnits((await adminApi.inventory()).units); } catch (e) { setErr(e instanceof Error ? e.message : 'load failed'); }
  }
  useEffect(() => { void load(); }, []);

  async function transition(u: AdminUnit, status: 'AVAILABLE' | 'RETIRED') {
    try { await adminApi.unitStatus(u.id, status); setMsg(`${u.outfit} ${u.size} → ${status}`); await load(); }
    catch (e) { setErr(e instanceof Error ? e.message : 'failed'); }
  }

  const shown = units.filter(u =>
    (filter === 'ALL' || u.status === filter) &&
    (!q || u.outfit.toLowerCase().includes(q.toLowerCase()) || (u.barcode ?? '').toLowerCase().includes(q.toLowerCase())));

  return (
    <>
      <div className="console-top"><h1>Inventory</h1><button className="chip" onClick={() => void load()}>Refresh</button></div>
      {err && <p className="error">{err}</p>}
      {msg && <p className="success">{msg}</p>}
      <div style={{ display: 'flex', gap: 10, marginBottom: 14, flexWrap: 'wrap' }}>
        <input placeholder="Search outfit / barcode…" value={q} onChange={e => setQ(e.target.value)} style={{ maxWidth: 260 }} />
        {STATUSES.map(s => <button key={s} className={`chip ${filter === s ? 'on' : ''}`} onClick={() => setFilter(s)}>{s.replace('_', ' ')}</button>)}
      </div>
      <table className="data">
        <thead><tr><th>Unit</th><th>Product</th><th>Size</th><th>Location</th><th>Condition</th><th>Rentals</th><th>Status</th><th>Actions</th></tr></thead>
        <tbody>
          {shown.map(u => (
            <tr key={u.id}>
              <td className="muted">{u.barcode ?? u.id.slice(0, 8)}</td>
              <td><strong>{u.outfit}</strong></td>
              <td>{u.size}</td>
              <td className="muted">{[u.rack, u.bin].filter(Boolean).join(' / ') || '—'}</td>
              <td>{u.condition}/10</td>
              <td>{u.rentals}</td>
              <td><span className="status">{u.status.replace('_', ' ')}</span></td>
              <td>
                {u.status === 'AVAILABLE' && <button className="btn sm ghost" onClick={() => void transition(u, 'RETIRED')}>Retire</button>}
                {u.status === 'RETIRED' && <button className="btn sm ghost" onClick={() => void transition(u, 'AVAILABLE')}>Restore</button>}
                {!['AVAILABLE', 'RETIRED'].includes(u.status) && <span className="muted">locked</span>}
              </td>
            </tr>
          ))}
          {shown.length === 0 && <tr><td colSpan={8} className="muted">No units match.</td></tr>}
        </tbody>
      </table>
    </>
  );
}
