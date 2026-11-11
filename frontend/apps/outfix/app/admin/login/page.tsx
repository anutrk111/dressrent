'use client';
import { useState } from 'react';
import { useRouter } from 'next/navigation';
import Image from 'next/image';
import { adminApi } from '../../../lib/api';

export default function AdminLogin() {
  const router = useRouter();
  const [loginId, setLoginId] = useState('');
  const [password, setPassword] = useState('');
  const [err, setErr] = useState('');
  const [busy, setBusy] = useState(false);

  async function submit(e: React.FormEvent) {
    e.preventDefault(); setErr(''); setBusy(true);
    try { await adminApi.login(loginId, password); router.push('/admin'); }
    catch { setErr('Invalid password'); setBusy(false); }
  }

  return (
    <div className="admin-login">
      <Image src="/assets/brand/outfix-logo.png" alt="Outfix" width={200} height={88} />
      <h1 style={{ fontSize: 20, margin: '0 0 6px' }}>Admin console</h1>
      <p className="muted" style={{ marginBottom: 18 }}>Demo specimen — enter the admin password.</p>
      <form className="stack" onSubmit={submit}>
        <input required placeholder="Login ID" value={loginId} onChange={e => setLoginId(e.target.value)} autoComplete="username" />
        <input type="password" required placeholder="Password" value={password} onChange={e => setPassword(e.target.value)} autoComplete="current-password" />
        {err && <p className="error">{err}</p>}
        <button className="btn" disabled={busy}>{busy ? 'Signing in…' : 'Sign in'}</button>
      </form>
    </div>
  );
}
