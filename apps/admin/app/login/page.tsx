'use client';
import { Suspense, useState } from 'react';
import Image from 'next/image';
import { useSearchParams } from 'next/navigation';
import { safeInternalPath } from '@dressrent/api-client';
import { Button, FormField, Input } from '@dressrent/ui';

const MESSAGES: Record<string, string> = {
  INVALID_CREDENTIALS: 'Incorrect ID or password.',
  LOGIN_LOCKED: 'Too many failed attempts. Try again in 15 minutes.',
  CSRF: 'Open the panel directly at its own address — the request origin does not match.',
  UPSTREAM: 'Service unavailable. Try again shortly.',
};

function LoginInner() {
  const params = useSearchParams();
  const safeNext = safeInternalPath(params.get('next'));
  const [loginId, setLoginId] = useState('');
  const [password, setPassword] = useState('');
  const [show, setShow] = useState(false);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    if (busy) return;
    setError('');
    setBusy(true);
    try {
      const r = await fetch('/api/session', {
        method: 'POST',
        headers: { 'content-type': 'application/json', 'x-csrf': '1' },
        body: JSON.stringify({ login_id: loginId.trim(), password }),
      });
      const v = (await r.json().catch(() => ({}))) as { code?: string };
      if (!r.ok) {
        setError(MESSAGES[v.code ?? ''] ?? 'Sign-in failed. Try again.');
        setPassword('');
        return;
      }
      location.assign(safeNext ?? '/');
    } catch {
      setError(MESSAGES.UPSTREAM);
    } finally {
      setBusy(false);
    }
  }

  return (
    <main className="flex min-h-dvh items-center justify-center bg-surface p-6">
      <div className="w-full max-w-sm">
        <div className="mb-6 flex flex-col items-center gap-2">
          <div className="rounded-xl bg-white px-5 py-3 shadow-sm ring-1 ring-border">
            <Image src="/brand/outfix-logo.png" alt="Outfix — Dress · Rent · Repeat" width={180} height={79} priority />
          </div>
          <p className="text-xs uppercase tracking-widest text-muted-foreground">Operations Console</p>
        </div>
        <form onSubmit={(e) => void submit(e)} className="grid gap-4 rounded-lg border border-border bg-card p-6 shadow-xs" aria-label="Sign in">
          <div>
            <h1 className="text-lg font-semibold">Sign in</h1>
            <p className="text-sm text-muted-foreground">Use your ID and password.</p>
          </div>
          <FormField label="ID">
            <Input value={loginId} onChange={(e) => setLoginId(e.target.value)} autoComplete="username" autoCapitalize="none" spellCheck={false} placeholder="your.id" required />
          </FormField>
          <FormField label="Password">
            <div className="flex gap-2">
              <Input type={show ? 'text' : 'password'} value={password} onChange={(e) => setPassword(e.target.value)} autoComplete="current-password" required />
              <Button type="button" variant="secondary" onClick={() => setShow((s) => !s)} aria-pressed={show}>
                {show ? 'Hide' : 'Show'}
              </Button>
            </div>
          </FormField>
          <Button type="submit" loading={busy} disabled={loginId.trim().length < 3 || password.length < 1}>
            Sign in
          </Button>
          {error ? <p role="alert" className="text-sm text-destructive">{error}</p> : null}
        </form>
      </div>
    </main>
  );
}

export default function Login() {
  return (
    <Suspense>
      <LoginInner />
    </Suspense>
  );
}
