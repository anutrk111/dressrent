'use client';
import { useEffect, useState } from 'react';
import { adminApi, type AdminAuditEvent } from '../../../lib/api';
import { fmtDate } from '../../../lib/format';

export default function AdminAudit() {
  const [events, setEvents] = useState<AdminAuditEvent[]>([]);
  const [err, setErr] = useState('');
  useEffect(() => {
    adminApi.audit().then(r => setEvents(r.events)).catch(e => setErr(e.message));
  }, []);
  return (
    <>
      <div className="console-top"><h1>Audit log</h1><button className="chip" onClick={() => adminApi.audit().then(r => setEvents(r.events)).catch(e => setErr(e.message))}>Refresh</button></div>
      {err && <p className="error">{err}</p>}
      <table className="data">
        <thead><tr><th>When</th><th>Actor</th><th>Action</th><th>Entity</th><th>Detail</th></tr></thead>
        <tbody>
          {events.map((e, i) => (
            <tr key={i}>
              <td className="muted">{fmtDate(e.at)}</td>
              <td>{e.actor}</td>
              <td><span className="status">{e.action}</span></td>
              <td className="muted">{e.entity} {e.entity_id?.slice(0, 8)}</td>
              <td className="muted" style={{ fontSize: 11 }}>{JSON.stringify(e.detail)}</td>
            </tr>
          ))}
          {events.length === 0 && <tr><td colSpan={5} className="muted">No admin actions recorded yet — they appear as orders, products, deposits and inventory change.</td></tr>}
        </tbody>
      </table>
    </>
  );
}
