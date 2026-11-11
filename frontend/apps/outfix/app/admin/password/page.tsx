'use client';
import { useState } from 'react';
import { adminApi } from '../../../lib/api';

export default function AdminPassword() {
  const [f, setF] = useState({ current: '', next: '', confirm: '' });
  const [msg, setMsg] = useState('');
  const [err, setErr] = useState('');
  const [busy, setBusy] = useState(false);
  return (
    <>
      <div className="console-top"><h1>Change password</h1></div>
      {err && <p className="error">{err}</p>}{msg && <p className="success">{msg}</p>}
      <form className="card" style={{ maxWidth: 420, padding: 24 }} onSubmit={async e => {
        e.preventDefault(); setErr(''); setMsg('');
        if (f.next !== f.confirm) { setErr('New passwords do not match'); return; }
        setBusy(true);
        try { await adminApi.changePassword(f.current, f.next); setMsg('Password updated — use it on next login.'); setF({ current: '', next: '', confirm: '' }); }
        catch (e2) { setErr(e2 instanceof Error ? e2.message : 'failed'); }
        finally { setBusy(false); }
      }}>
        <div className="stack">
          <label>Current password<input type="password" required value={f.current} onChange={e => setF({ ...f, current: e.target.value })} /></label>
          <label>New password (min 8 chars)<input type="password" required minLength={8} value={f.next} onChange={e => setF({ ...f, next: e.target.value })} /></label>
          <label>Confirm new password<input type="password" required value={f.confirm} onChange={e => setF({ ...f, confirm: e.target.value })} /></label>
          <button className="btn" disabled={busy}>{busy ? 'Updating…' : 'Update password'}</button>
        </div>
      </form>
    </>
  );
}
