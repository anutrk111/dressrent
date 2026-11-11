'use client';
import { useCallback, useEffect, useState } from 'react';
import { adminApi, type AdminMe, type AdminUser } from '../../../lib/api';

const ROLES = ['SUPER_ADMIN', 'OPERATIONS', 'CATALOG', 'FINANCE', 'SUPPORT', 'FULFILLMENT'];
const NON_PRIVILEGED = ['OPERATIONS', 'CATALOG', 'FINANCE', 'SUPPORT', 'FULFILLMENT'];

export default function AdminUsers() {
  const [me, setMe] = useState<AdminMe | null>(null);
  const [users, setUsers] = useState<AdminUser[]>([]);
  const [err, setErr] = useState('');
  const [msg, setMsg] = useState('');
  const [busy, setBusy] = useState(false);
  const [f, setF] = useState({ login_id: '', password: '', role: 'FULFILLMENT', display_name: '' });
  const isSuper = me?.role === 'SUPER_ADMIN';

  const load = useCallback(async () => {
    setErr('');
    try {
      const [m, u] = await Promise.all([adminApi.me(), adminApi.users()]);
      setMe(m); setUsers(u.users);
    } catch (e) { setErr(e instanceof Error ? e.message : 'failed to load'); }
  }, []);
  useEffect(() => { void load(); }, [load]);

  const act = async (fn: () => Promise<unknown>, ok: string) => {
    setBusy(true); setErr(''); setMsg('');
    try { await fn(); setMsg(ok); await load(); }
    catch (e) { setErr(e instanceof Error ? e.message : 'action failed'); }
    finally { setBusy(false); }
  };

  return (
    <>
      <div className="console-top"><h1>Users &amp; access</h1></div>
      {err && <p className="error">{err}</p>}{msg && <p className="success">{msg}</p>}
      {me && <p style={{ color: 'var(--muted)', fontSize: 13 }}>Signed in as <b>{me.login_id}</b> · role <b>{me.role}</b></p>}

      {isSuper && (
        <form className="card" style={{ maxWidth: 560, padding: 20, marginBottom: 20 }} onSubmit={e => {
          e.preventDefault();
          if (!confirm(`Create admin user "${f.login_id}" with role ${f.role}?`)) return;
          void act(() => adminApi.userCreate({ login_id: f.login_id, password: f.password, role: f.role, display_name: f.display_name || undefined }), 'User created.');
          setF({ login_id: '', password: '', role: 'FULFILLMENT', display_name: '' });
        }}>
          <h3 style={{ marginTop: 0 }}>Create staff user</h3>
          <div className="stack">
            <label>Login ID<input required minLength={3} value={f.login_id} onChange={e => setF({ ...f, login_id: e.target.value })} /></label>
            <label>Password (min 8)<input required type="password" minLength={8} autoComplete="new-password" value={f.password} onChange={e => setF({ ...f, password: e.target.value })} /></label>
            <label>Role<select value={f.role} onChange={e => setF({ ...f, role: e.target.value })}>
              {NON_PRIVILEGED.map(r => <option key={r} value={r}>{r}</option>)}
            </select></label>
            <label>Display name (optional)<input value={f.display_name} onChange={e => setF({ ...f, display_name: e.target.value })} /></label>
            <button className="btn" disabled={busy}>Create user</button>
          </div>
        </form>
      )}

      <div className="card" style={{ padding: 0, overflow: 'hidden' }}>
        <table style={{ width: '100%', borderCollapse: 'collapse', fontSize: 14 }}>
          <thead><tr style={{ textAlign: 'left', borderBottom: '1px solid var(--line)' }}>
            {['Login ID', 'Name', 'Role', 'Status', ''].map(h => <th key={h} style={{ padding: '10px 14px' }}>{h}</th>)}
          </tr></thead>
          <tbody>
            {users.map(u => (
              <tr key={u.id} style={{ borderBottom: '1px solid var(--line)' }}>
                <td style={{ padding: '10px 14px' }}><b>{u.login_id}</b>{u.login_id === me?.login_id && <span style={{ color: 'var(--muted)' }}> (you)</span>}</td>
                <td style={{ padding: '10px 14px' }}>{u.display_name ?? '—'}</td>
                <td style={{ padding: '10px 14px' }}>
                  {isSuper && u.login_id !== me?.login_id ? (
                    <select defaultValue={u.role} disabled={busy} style={{ padding: '4px 8px' }}
                      onChange={e => {
                        const role = e.target.value;
                        if (!confirm(`Change ${u.login_id} role to ${role}?`)) { e.target.value = u.role; return; }
                        void act(() => adminApi.userUpdate(u.id, { role }), 'Role updated.');
                      }}>
                      {ROLES.map(r => <option key={r} value={r}>{r}</option>)}
                    </select>
                  ) : u.role}
                </td>
                <td style={{ padding: '10px 14px' }}>{u.is_active ? 'Active' : 'Suspended'}</td>
                <td style={{ padding: '10px 14px' }}>
                  {isSuper && u.login_id !== me?.login_id && (
                    <button className="btn ghost" disabled={busy}
                      onClick={() => {
                        const next = !u.is_active;
                        if (!confirm(`${next ? 'Activate' : 'Suspend'} ${u.login_id}?`)) return;
                        void act(() => adminApi.userUpdate(u.id, { is_active: next }), next ? 'Activated.' : 'Suspended.');
                      }}>{u.is_active ? 'Suspend' : 'Activate'}</button>
                  )}
                </td>
              </tr>
            ))}
            {users.length === 0 && <tr><td colSpan={5} style={{ padding: 24, color: 'var(--muted)' }}>No admin users found.</td></tr>}
          </tbody>
        </table>
      </div>
    </>
  );
}
