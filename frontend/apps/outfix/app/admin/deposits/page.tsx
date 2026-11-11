'use client';
import { useEffect, useState } from 'react';
import { adminApi, type AdminDeposit } from '../../../lib/api';
import { inr, fmtDate } from '../../../lib/format';

export default function AdminDeposits() {
  const [deposits, setDeposits] = useState<AdminDeposit[]>([]);
  const [err, setErr] = useState('');
  const [msg, setMsg] = useState('');

  async function load() {
    try { setDeposits((await adminApi.deposits()).deposits); } catch (e) { setErr(e instanceof Error ? e.message : 'load failed'); }
  }
  useEffect(() => { void load(); }, []);

  async function settle(id: string, refund_status: 'FULL_REFUND' | 'PARTIAL_REFUND' | 'FORFEITED', damage_paise?: number, reason?: string) {
    setErr(''); setMsg('');
    try {
      const r = await adminApi.settleDeposit(id, { refund_status, damage_deductions_paise: damage_paise, deduction_reason: reason, refund_mode: 'DEMO_UPI' });
      setMsg(`Deposit settled: ${r.refund_status} — ${inr(r.amount_refunded_paise)} refunded`);
      await load();
    } catch (e) { setErr(e instanceof Error ? e.message : 'settle failed'); }
  }

  return (
    <>
      <div className="console-top"><h1>Deposits</h1><button className="chip" onClick={() => void load()}>Refresh</button></div>
      {err && <p className="error">{err}</p>}
      {msg && <p className="success">{msg}</p>}
      <table className="data">
        <thead><tr><th>Order</th><th>Customer</th><th>Held</th><th>Damage</th><th>Late</th><th>Refunded</th><th>Status</th><th>Actions</th></tr></thead>
        <tbody>
          {deposits.map(d => (
            <tr key={d.id}>
              <td>{d.order_number}</td><td>{d.customer}</td>
              <td>{inr(d.held_paise)}</td><td>{inr(d.damage_paise)}</td><td>{inr(d.late_paise)}</td>
              <td>{inr(d.refunded_paise)}</td>
              <td><span className="status">{d.status}</span>{d.reason ? <div className="muted" style={{ fontSize: 11 }}>{d.reason}</div> : null}</td>
              <td>
                {d.status === 'HELD' ? (
                  <span style={{ display: 'flex', gap: 6 }}>
                    <button className="btn sm" onClick={() => void settle(d.id, 'FULL_REFUND')}>Refund</button>
                    <button className="btn sm ghost" onClick={async () => {
                      const reason = window.prompt('Deduction reason (damage/late)?');
                      if (reason === null) return;
                      const lines: { kind: 'damage' | 'late'; amount_paise: number; label?: string }[] = [];
                      let total = 0;
                      for (;;) {
                        const kind = window.prompt('Deduction kind — damage or late (blank to finish)?');
                        if (!kind) break;
                        const amtR = Number(window.prompt('Amount in ₹?') ?? 0);
                        const lbl = window.prompt('Label (e.g. torn sleeve)?') ?? undefined;
                        if (amtR > 0) { lines.push({ kind: kind.trim().toLowerCase().startsWith('late') ? 'late' : 'damage', amount_paise: Math.round(amtR * 100), label: lbl }); total += Math.round(amtR * 100); }
                      }
                      if (total > 0) {
                        const r = await adminApi.settleDeposit(d.id, { refund_status: 'PARTIAL_REFUND', deductions: lines, refund_mode: 'DEMO_UPI' });
                        setMsg(`Deposit settled: ${r.refund_status} — ${inr(r.amount_refunded_paise)} refunded`);
                        await load();
                      }
                    }}>Deduct…</button>
                    <button className="btn sm ghost" onClick={() => {
                      if (window.confirm('Forfeit entire deposit?')) void settle(d.id, 'FORFEITED');
                    }}>Forfeit</button>
                  </span>
                ) : <span className="muted">{fmtDate(d.refunded_at)}</span>}
              </td>
            </tr>
          ))}
          {deposits.length === 0 && <tr><td colSpan={8} className="muted">No deposits yet — they appear after the first order.</td></tr>}
        </tbody>
      </table>
    </>
  );
}
