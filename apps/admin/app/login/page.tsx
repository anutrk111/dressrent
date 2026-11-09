'use client';
import { Suspense, useState } from 'react';
import { useSearchParams } from 'next/navigation';
import { getMe, requestOtp, safeInternalPath } from '@dressrent/api-client';
import { Button, Card, CardContent, CardDescription, CardHeader, CardTitle, FormField, Input, Badge } from '@dressrent/ui';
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
  const [busy, setBusy] = useState(false);

  async function run(fn: () => Promise<void>) {
    setError(''); setBusy(true);
    try { await fn(); } catch (e) { setError(e instanceof Error ? e.message : 'FAILED'); }
    finally { setBusy(false); }
  }

  return (
    <main className="flex min-h-dvh items-center justify-center bg-surface p-6">
      <Card className="w-full max-w-sm">
        <CardHeader>
          <CardTitle className="text-lg">DressRent Ops</CardTitle>
          <CardDescription>Sign in with your operations account.</CardDescription>
        </CardHeader>
        <CardContent>
          {me ? (
            <div className="grid gap-3">
              <p className="text-sm">Signed in as <span className="font-medium">{me.mobile}</span></p>
              <div className="flex flex-wrap gap-1">
                {me.permissions.length ? me.permissions.map((p) => <Badge key={p} variant="primary">{p}</Badge>) : <Badge variant="outline">customer</Badge>}
              </div>
              <div className="flex gap-2">
                <Button onClick={() => location.assign('/')}>Open workspace</Button>
                <Button variant="secondary" onClick={() => void signOut().then(() => setMe(null))}>Sign out</Button>
              </div>
            </div>
          ) : (
            <div className="grid gap-4">
              <FormField label="Mobile number">
                <Input value={mobile} onChange={(e) => setMobile(e.target.value)} inputMode="tel" placeholder="+91…" autoComplete="tel" />
              </FormField>
              {!challenge ? (
                <Button loading={busy} disabled={!/^\+?\d{8,15}$/.test(mobile)} onClick={() => void run(async () => setChallenge((await requestOtp(BFF, mobile)).challenge_id))}>
                  Send code
                </Button>
              ) : null}
              {challenge && !factor ? (
                <>
                  <FormField label="Verification code">
                    <Input value={code} onChange={(e) => setCode(e.target.value)} inputMode="numeric" autoComplete="one-time-code" />
                  </FormField>
                  <Button loading={busy} disabled={!code} onClick={() => void run(async () => {
                    const r = await fetch('/api/session', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ challenge_id: challenge, code }) });
                    const v = await r.json();
                    if (!r.ok) throw new Error(v.code ?? 'FAILED');
                    if (v.admin_factor_required) { setFactor(v.factor_token); return; }
                    const m = await getMe(BFF, ''); setMe(m);
                    if (safeNext) location.assign(safeNext);
                  })}>Verify</Button>
                </>
              ) : null}
              {factor ? (
                <>
                  <FormField label="Admin PIN">
                    <Input type="password" value={pin} onChange={(e) => setPin(e.target.value)} autoComplete="off" />
                  </FormField>
                  <Button loading={busy} disabled={!pin} onClick={() => void run(async () => {
                    const r = await fetch('/api/session', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ factor_token: factor, pin }) });
                    if (!r.ok) throw new Error(((await r.json()) as { code?: string }).code ?? 'FAILED');
                    const m = await getMe(BFF, ''); setMe(m);
                    if (safeNext) location.assign(safeNext);
                  })}>Continue</Button>
                </>
              ) : null}
            </div>
          )}
          {error ? <p role="alert" className="mt-3 text-sm text-destructive">Error: {error}</p> : null}
        </CardContent>
      </Card>
    </main>
  );
}

export default function Login() { return <Suspense><LoginInner /></Suspense>; }
