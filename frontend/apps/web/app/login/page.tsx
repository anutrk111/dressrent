'use client';
import Link from 'next/link';
import { Suspense, useState } from 'react';
import { useSearchParams } from 'next/navigation';
import { getMe, requestOtp, safeInternalPath } from '@dressrent/api-client';
import { SiteFooter } from '../../components/home-landing';
import { SiteHeader } from '../../components/site-header';
import { BFF, signOut } from '../../lib/session';

function normalizeMobile(raw: string) {
  const compact = raw.replace(/[^\d+]/g, '');
  if (/^\d{10}$/.test(compact)) return `+91${compact}`;
  if (/^91\d{10}$/.test(compact)) return `+${compact}`;
  return compact;
}

function messageFor(code: string) {
  if (code === 'OTP_RATE_LIMITED') return 'Too many codes. Wait a moment and try again.';
  if (code === 'OTP_INVALID') return 'That code is not valid.';
  if (code === 'OTP_ALREADY_CONSUMED') return 'That code was already used. Send a new one.';
  if (code === 'OTP_DELIVERY_FAILED') return 'The code could not be sent.';
  return 'Sign-in did not complete.';
}

function LoginInner() {
  const params = useSearchParams();
  const safeNext = safeInternalPath(params.get('next'));
  const [mode, setMode] = useState<'login' | 'register'>('login');
  const [mobile, setMobile] = useState('');
  const [challenge, setChallenge] = useState('');
  const [code, setCode] = useState('');
  const [agreed, setAgreed] = useState(false);
  const [terms, setTerms] = useState(false);
  const [me, setMe] = useState<{ mobile: string } | null>(null);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const normalized = normalizeMobile(mobile);
  const mobileReady = /^\+?\d{8,15}$/.test(normalized);
  const canSend = mobileReady && agreed && !busy;
  const canVerify = Boolean(challenge) && code.trim().length >= 4 && agreed && !busy;

  async function run(fn: () => Promise<void>) {
    setError('');
    setBusy(true);
    try {
      await fn();
    } catch (caught) {
      setError(messageFor(caught instanceof Error ? caught.message : 'FAILED'));
    } finally {
      setBusy(false);
    }
  }

  async function submit() {
    if (!challenge) {
      if (!canSend) return;
      await run(async () => setChallenge((await requestOtp(BFF, normalized)).challenge_id));
      return;
    }
    if (!canVerify) return;
    await run(async () => {
      const response = await fetch('/api/session', {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ challenge_id: challenge, code: code.trim() }),
      });
      const value = await response.json() as { code?: string };
      if (!response.ok) throw new Error(value.code ?? 'FAILED');
      const profile = await getMe(BFF, '');
      setMe({ mobile: profile.mobile });
      if (safeNext) location.assign(safeNext);
    });
  }

  const title = mode === 'register' ? 'Create account' : 'Login';

  return (
    <>
      <SiteHeader />
      <main className="bg-white px-4 pt-16 pb-24 text-[#1a1a1a]">
        <h1 className="text-center font-[family-name:var(--font-display)] text-5xl tracking-[0.16em] uppercase">{title}</h1>
        {me ? (
          <div className="mx-auto mt-12 max-w-[520px] text-center">
            <p className="text-sm text-[#5c5c5c]">Signed in as {me.mobile}</p>
            <Link href="/account" className="mt-8 flex w-full items-center justify-center bg-[#1a1a1a] py-3.5 text-[12px] tracking-[0.2em] text-white uppercase">Orders</Link>
            <button type="button" className="mt-3 w-full border border-[#1a1a1a] py-3.5 text-[12px] tracking-[0.2em] uppercase" onClick={() => void signOut().then(() => setMe(null))}>Sign out</button>
          </div>
        ) : (
          <form
            className="mx-auto mt-12 max-w-[520px]"
            onSubmit={(event) => { event.preventDefault(); void submit(); }}
          >
            <p className="mb-6 text-center text-sm text-[#6b6b6b]">
              {mode === 'register' ? 'A new number is opened with a code sent to that mobile.' : 'Enter the mobile on your account. We send a code.'}
            </p>
            <input
              value={mobile}
              onChange={(event) => { setMobile(event.target.value); setChallenge(''); setCode(''); }}
              inputMode="tel"
              autoComplete="tel"
              placeholder="Mobile number"
              aria-label="Mobile number"
              className="w-full border border-[#d0d0d0] px-3 py-3.5 text-sm outline-none placeholder:text-[#9a9a9a] focus:border-[#1a1a1a]"
            />
            <input
              value={code}
              onChange={(event) => setCode(event.target.value)}
              inputMode="numeric"
              autoComplete="one-time-code"
              placeholder="Code"
              aria-label="Code"
              disabled={!challenge}
              className="mt-4 w-full border border-[#d0d0d0] px-3 py-3.5 text-sm outline-none placeholder:text-[#9a9a9a] focus:border-[#1a1a1a] disabled:bg-[#fafafa]"
            />
            <div className="mt-3 flex items-center justify-between gap-4 text-[13px]">
              <button
                type="button"
                className="text-left underline-offset-2 hover:underline disabled:no-underline disabled:opacity-40"
                disabled={!challenge || busy}
                onClick={() => void run(async () => setChallenge((await requestOtp(BFF, normalized)).challenge_id))}
              >
                Resend code
              </button>
              <Link href="/" className="inline-flex items-center gap-1">‹ Back to store</Link>
            </div>
            <label className="mt-4 flex items-start gap-2 text-sm">
              <input type="checkbox" className="mt-1" checked={agreed} onChange={(event) => setAgreed(event.target.checked)} />
              <span>
                I agree with{' '}
                <button type="button" className="underline" onClick={() => setTerms((open) => !open)}>Terms and conditions</button>
              </span>
            </label>
            {terms ? (
              <p className="mt-3 text-sm leading-6 text-[#5c5c5c]">
                A hold follows the server clock. The deposit is refundable when the piece returns in the booked window. Identity is checked after payment, before the outfit leaves Raipur.
              </p>
            ) : null}
            {error ? <p role="alert" className="mt-3 text-sm text-[#8a3a3a]">{error}</p> : null}
            <button
              type="submit"
              disabled={challenge ? !canVerify : !canSend}
              className="mt-4 w-full bg-[#9a9a9a] py-3.5 text-[12px] tracking-[0.22em] text-white uppercase enabled:bg-[#1a1a1a]"
            >
              {busy ? 'Please wait' : challenge ? 'Sign in' : 'Send code'}
            </button>
            <button
              type="button"
              className="mt-3 w-full bg-[#1a1a1a] py-3.5 text-[12px] tracking-[0.22em] text-white uppercase"
              onClick={() => { setMode((current) => current === 'login' ? 'register' : 'login'); setError(''); }}
            >
              {mode === 'login' ? 'Create account' : 'Sign in'}
            </button>
          </form>
        )}
      </main>
      <SiteFooter />
    </>
  );
}

export default function Login() {
  return <Suspense><LoginInner /></Suspense>;
}
