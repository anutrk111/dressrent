'use client';
import { useEffect, useState } from 'react';
import { adminApi, type AdminAlteration } from '../../../lib/api';
import { fmtDate } from '../../../lib/format';

const NEXT: Record<string, string> = { QUEUED: 'IN_PROGRESS', IN_PROGRESS: 'QC_VERIFICATION', QC_VERIFICATION: 'COMPLETED' };

export default function AdminAlterations() {
  const [items, setItems] = useState<AdminAlteration[]>([]);
  const [err, setErr] = useState('');
  const [msg, setMsg] = useState('');
  async function load() { try { setItems((await adminApi.alterations()).alterations); } catch (e) { setErr(e instanceof Error ? e.message : 'load failed'); } }
  useEffect(() => { void load(); }, []);
  async function advance(a: AdminAlteration) {
    const next = NEXT[a.status];
    if (!next) return;
    try { await adminApi.updateAlteration(a.id, next); setMsg(`${a.order} → ${next}`); await load(); }
    catch (e) { setErr(e instanceof Error ? e.message : 'failed'); }
  }
  async function note(a: AdminAlteration) {
    const tailor_notes = window.prompt('Tailor work notes:');
    if (tailor_notes === null) return;
    try { await adminApi.updateAlteration(a.id, a.status, tailor_notes); await load(); }
    catch (e) { setErr(e instanceof Error ? e.message : 'failed'); }
  }
  return (
    <>
      <div className="console-top"><h1>Alterations</h1><button className="chip" onClick={() => void load()}>Refresh</button></div>
      {err && <p className="error">{err}</p>}{msg && <p className="success">{msg}</p>}
      {items.map(a => (
        <div className="card" key={a.id} style={{ padding: '14px 18px', marginBottom: 10 }}>
          <div style={{ display: 'flex', justifyContent: 'space-between', flexWrap: 'wrap', gap: 8 }}>
            <div>
              <strong>{a.order}</strong> · {a.outfit} · size {a.size}<br />
              <span className="muted">deadline {fmtDate(a.deadline)} · measurements B{a.measurements.bust ?? '—'} W{a.measurements.waist ?? '—'} H{a.measurements.hip ?? '—'} L{a.measurements.length ?? '—'}"</span>
              {a.notes && <div className="muted" style={{ fontSize: 12 }}>Customer: {a.notes}</div>}
              {a.tailor_notes && <div style={{ fontSize: 12 }}>Tailor: {a.tailor_notes}</div>}
            </div>
            <div style={{ textAlign: 'right' }}>
              <span className="status">{a.status.replace('_', ' ')}</span>
              <div style={{ marginTop: 8, display: 'flex', gap: 6, justifyContent: 'flex-end' }}>
                {NEXT[a.status] && <button className="btn sm" onClick={() => void advance(a)}>→ {NEXT[a.status]}</button>}
                {a.status !== 'COMPLETED' && <button className="btn sm ghost" onClick={() => void note(a)}>Notes</button>}
              </div>
            </div>
          </div>
        </div>
      ))}
      {items.length === 0 && <p className="muted">No alteration work orders — they're created automatically when an order enters the ALTERATION stage.</p>}
    </>
  );
}
