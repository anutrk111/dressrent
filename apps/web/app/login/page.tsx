'use client';
import { Suspense, useState } from 'react';
import { useSearchParams } from 'next/navigation';
import { getMe, requestOtp, safeInternalPath } from '@dressrent/api-client';
import { BFF, signOut } from '../../lib/session';

function LoginInner() {
  const params = useSearchParams();
  const next = params.get('next');
  const safeNext = safeInternalPath(next);
  const [mobile, setMobile] = useState('');
  const [challenge, setChallenge] = useState('');
  const [code, setCode] = useState('');
  const [pin, setPin] = useState('');
  const [factor, setFactor] = useState('');
  const [me, setMe] = useState<{ mobile: string; permissions: string[] } | null>(null);
  const [error, setError] = useState('');

  async function run(fn: () => Promise<void>) {
    setError('');
    try { await fn(); } catch (e) { setError(e instanceof Error ? e.message : 'FAILED'); }
  }

  return (
    <main style={{ padding: 24, maxWidth: 420 }}>
      <h1>Sign in</h1>
      {me ? (
        <section>
          <p>Signed in as {me.mobile} <button onClick={() => void signOut().then(() => setMe(null))}>Sign out</button></p>
          <p>Capabilities: {me.permissions.length ? me.permissions.join(', ') : 'customer'}</p>
        </section>
      ) : (
        <section style={{ display: 'grid', gap: 12 }}>
          <label>Mobile number<input value={mobile} onChange={(e) => setMobile(e.target.value)} inputMode="tel" /></label>
          <button disabled={!/^\+?\d{8,15}$/.test(mobile)} onClick={() => void run(async () => setChallenge((await requestOtp(BFF, mobile)).challenge_id))}>Send code</button>
          {challenge && !factor ? (
            <>
              <label>Code<input value={code} onChange={(e) => setCode(e.target.value)} inputMode="numeric" /></label>
              <button onClick={() => void run(async () => {
                const r = await fetch('/api/session', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ challenge_id: challenge, code }) });
                const v = await r.json();
                if (!r.ok) throw new Error(v.code ?? 'FAILED');
                if (v.admin_factor_required) { setFactor(v.factor_token); return; }
                const m = await getMe(BFF, ''); setMe(m);
                if (safeNext) location.assign(safeNext);
              })}>Verify</button>
            </>
          ) : null}
          {factor ? (
            <>
              <label>Admin PIN<input type="password" value={pin} onChange={(e) => setPin(e.target.value)} /></label>
              <button onClick={() => void run(async () => {
                const r = await fetch('/api/session', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ factor_token: factor, pin }) });
                if (!r.ok) throw new Error(((await r.json()) as { code?: string }).code ?? 'FAILED');
                const m = await getMe(BFF, ''); setMe(m);
                if (safeNext) location.assign(safeNext);
              })}>Continue</button>
            </>
          ) : null}
        </section>
      )}
      {error ? <p role="alert">Error: {error}</p> : null}
    </main>
  );
}

export default function Login() { return <Suspense><LoginInner /></Suspense>; }
