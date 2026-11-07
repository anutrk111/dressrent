'use client';
import { useState } from 'react';
import { adminFactor, getMe, requestOtp, verifyOtp } from '@dressrent/api-client';
import { BFF, signIn, signOut } from '../../lib/session';

const API = process.env.NEXT_PUBLIC_API_URL ?? 'http://127.0.0.1:8787';

export default function Login() {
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
          <button onClick={() => void run(async () => setChallenge((await requestOtp(API, mobile)).challenge_id))}>Send code</button>
          {challenge ? (
            <>
              <label>Code<input value={code} onChange={(e) => setCode(e.target.value)} inputMode="numeric" /></label>
              <button onClick={() => void run(async () => {
                const tokens = await verifyOtp(API, challenge, code);
                if (tokens.admin_factor_required && tokens.factor_token) { setFactor(tokens.factor_token); return; }
                await signIn(tokens.access_token); setMe(await getMe(BFF, ''));
              })}>Verify</button>
            </>
          ) : null}
          {factor ? (
            <>
              <label>Admin PIN<input type="password" value={pin} onChange={(e) => setPin(e.target.value)} /></label>
              <button onClick={() => void run(async () => {
                const tokens = await adminFactor(API, factor, pin);
                await signIn(tokens.access_token); setMe(await getMe(BFF, ''));
              })}>Continue</button>
            </>
          ) : null}
        </section>
      )}
      {error ? <p role="alert">Error: {error}</p> : null}
    </main>
  );
}
