'use client';
import { Suspense, useEffect, useState } from 'react';
import Image from 'next/image';
import { Cormorant_Garamond, Jost } from 'next/font/google';
import { useSearchParams } from 'next/navigation';
import { safeInternalPath } from '@dressrent/api-client';

const display = Cormorant_Garamond({ subsets: ['latin'], weight: ['500', '600'] });
const sans = Jost({ subsets: ['latin'], weight: ['400', '500'] });

const fieldClass =
  'mt-1.5 w-full border border-[#e4d3b4] bg-[#fffdf8] px-3 py-2.5 text-sm text-[#1a1a1a] outline-none placeholder:text-[#b3a48f] focus:border-[#8a6a32]';
const usernameFieldClass =
  'w-full border border-[#e4d3b4] bg-[#fffdf8] px-3 py-2.5 pr-10 text-sm text-[#1a1a1a] outline-none placeholder:text-[#b3a48f] focus:border-[#8a6a32]';
const passwordFieldClass =
  'w-full border border-[#e4d3b4] bg-[#fffdf8] py-2.5 pr-10 pl-3 text-sm text-[#1a1a1a] outline-none placeholder:text-[#b3a48f] focus:border-[#8a6a32]';

function PasswordField({ open, onToggle, children }: { open: boolean; onToggle: () => void; children: React.ReactNode }) {
  return (
    <div className="mt-1.5">
      <div className="relative">
        {children}
        <button
          type="button"
          className="absolute top-1/2 right-2.5 flex size-[18px] -translate-y-1/2 items-center justify-center rounded-full border border-[#8a6a32] text-[11px] leading-none text-[#8a6a32] outline-none focus-visible:outline focus-visible:outline-1 focus-visible:outline-offset-2 focus-visible:outline-[#8a6a32]"
          aria-expanded={open}
          aria-controls="password-rules"
          onClick={onToggle}
        >
          <span className="sr-only">{open ? 'Hide password rules' : 'Show password rules'}</span>
          <span aria-hidden>!</span>
        </button>
      </div>
      {open ? (
        <div id="password-rules" role="region" aria-label="Password rules" className="mt-2 border border-[#e4d3b4] bg-[#fffdf8] px-3 py-2.5 text-[12px] leading-5 text-[#3a2a22]">
          <ul className="grid gap-0.5">
            <li>At least 10 characters</li>
            <li>No more than 128 characters</li>
            <li>Letters, numbers and symbols, such as @ # !</li>
            <li>Different from the username</li>
          </ul>
        </div>
      ) : null}
    </div>
  );
}
const labelClass = 'text-[15px] italic tracking-wide text-[#3a2a22]';

function usernameShape(raw: string): 'empty' | 'invalid' | 'check' {
  const id = raw.trim().toLowerCase();
  if (!id) return 'empty';
  if (id.length > 64 || !/^[a-z0-9._@+-]+$/.test(id)) return 'invalid';
  if (id.length < 3) return 'empty';
  return 'check';
}

function UsernameMark({ state }: { state: 'valid' | 'invalid' }) {
  const ok = state === 'valid';
  return (
    <span className={`pointer-events-none absolute top-1/2 right-3 -translate-y-1/2 ${ok ? 'text-[#1f8a4c]' : 'text-[#c23b3b]'}`} aria-hidden>
      {ok ? (
        <svg width="18" height="18" viewBox="0 0 18 18" fill="none">
          <circle cx="9" cy="9" r="8" stroke="currentColor" strokeWidth="1.4" />
          <path d="M5 9.2 7.6 11.8 13 6.2" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
      ) : (
        <svg width="18" height="18" viewBox="0 0 18 18" fill="none">
          <circle cx="9" cy="9" r="8" stroke="currentColor" strokeWidth="1.4" />
          <path d="M6.2 6.2 11.8 11.8M11.8 6.2 6.2 11.8" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
        </svg>
      )}
    </span>
  );
}

const MESSAGES: Record<string, string> = {
  INVALID_CREDENTIALS: 'Incorrect username or password.',
  LOGIN_LOCKED: 'Too many failed attempts. Try again in 15 minutes.',
  CHANGE_TOKEN_INVALID: 'Session expired — sign in again.',
  WEAK_PASSWORD: 'New password must be at least 10 characters and not equal to your username.',
  PASSWORD_REUSED: 'New password must differ from the current one.',
  CSRF: 'Open the panel directly at its own address — the request origin does not match.',
  UPSTREAM: 'Service unavailable. Try again shortly.',
};

function LoginInner() {
  const params = useSearchParams();
  const safeNext = safeInternalPath(params.get('next'));
  const [step, setStep] = useState<'login' | 'change'>('login');
  const [changeToken, setChangeToken] = useState('');
  const [loginId, setLoginId] = useState('');
  const [password, setPassword] = useState('');
  const [newPw, setNewPw] = useState('');
  const [confirmPw, setConfirmPw] = useState('');
  const [show, setShow] = useState(false);
  const [rulesOpen, setRulesOpen] = useState(false);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const [nameState, setNameState] = useState<'empty' | 'valid' | 'invalid'>('empty');

  useEffect(() => {
    const shape = usernameShape(loginId);
    if (shape !== 'check') {
      setNameState(shape);
      return;
    }
    setNameState('empty');
    const controller = new AbortController();
    const timer = setTimeout(() => {
      void fetch('/api/login-id', {
        method: 'POST',
        headers: { 'content-type': 'application/json', 'x-csrf': '1' },
        body: JSON.stringify({ login_id: loginId.trim() }),
        signal: controller.signal,
      })
        .then(async (response) => {
          const body = (await response.json().catch(() => ({}))) as { known?: boolean };
          if (!controller.signal.aborted) setNameState(body.known ? 'valid' : 'invalid');
        })
        .catch(() => {
          if (!controller.signal.aborted) setNameState('empty');
        });
    }, 400);
    return () => {
      clearTimeout(timer);
      controller.abort();
    };
  }, [loginId]);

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
      const v = (await r.json().catch(() => ({}))) as { code?: string; password_change_required?: boolean; change_token?: string };
      if (!r.ok) {
        setError(MESSAGES[v.code ?? ''] ?? 'Sign-in failed. Try again.');
        setPassword('');
        return;
      }
      if (v.password_change_required && typeof v.change_token === 'string') {
        setChangeToken(v.change_token);
        setStep('change');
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

  async function submitChange(e: React.FormEvent) {
    e.preventDefault();
    if (busy) return;
    if (newPw !== confirmPw) {
      setError('Passwords do not match.');
      return;
    }
    setError('');
    setBusy(true);
    try {
      const r = await fetch('/api/session', {
        method: 'POST',
        headers: { 'content-type': 'application/json', 'x-csrf': '1' },
        body: JSON.stringify({ change_token: changeToken, new_password: newPw }),
      });
      const v = (await r.json().catch(() => ({}))) as { code?: string };
      if (!r.ok) {
        if (v.code === 'CHANGE_TOKEN_INVALID') {
          // The one-shot token died — restart from the sign-in step.
          setStep('login');
          setChangeToken('');
          setNewPw('');
          setConfirmPw('');
        }
        setError(MESSAGES[v.code ?? ''] ?? 'Password change failed. Try again.');
        return;
      }
      location.assign(safeNext ?? '/');
    } catch {
      setError(MESSAGES.UPSTREAM);
    } finally {
      setBusy(false);
    }
  }

  const title = step === 'login' ? 'Sign in' : 'New password';

  return (
    <main className={`${sans.className} flex min-h-dvh items-center justify-center bg-[#f4efe6] px-4 text-[#1a1a1a]`}>
      <div className="w-full max-w-[400px] border border-[#c6a15b] bg-[#fbf7f0] px-7 py-7 shadow-[0_0_0_5px_#f4efe6,0_0_0_6px_#c6a15b]">
        <Image src="/brand/outfix-logo-black.png" alt="Outfix — Dress · Rent · Repeat" width={1054} height={241} priority className="mx-auto h-9 w-auto" />
        <div className="mt-3 flex items-center justify-center gap-2.5 text-[#b08948]" aria-hidden>
          <span className="h-px w-10 bg-[#c6a15b]" />
          <span className="text-[8px] leading-none">◆</span>
          <span className="h-px w-10 bg-[#c6a15b]" />
        </div>
        <p className="mt-2.5 text-center text-[10px] tracking-[0.32em] text-[#8a7349] uppercase">Operations</p>
        <h1 className={`${display.className} mt-3 text-center text-[2.6rem] leading-none font-medium tracking-[0.08em]`}>{title}</h1>
        {step === 'login' ? (
          <form onSubmit={(e) => void submit(e)} className="mt-5" aria-label="Sign in">
            <p className="mb-4 text-center text-[13px] text-[#6d6256]">Use your username and password.</p>
            <label className={`${display.className} ${labelClass}`} htmlFor="login-id">Username</label>
            <div className="relative mt-1.5">
              <input id="login-id" value={loginId} onChange={(e) => setLoginId(e.target.value)} autoComplete="username" autoCapitalize="none" spellCheck={false} placeholder="username" required aria-invalid={nameState === 'invalid'} className={usernameFieldClass} />
              {nameState === 'empty' ? null : <UsernameMark state={nameState} />}
            </div>
            <div className="mt-3 flex items-end justify-between">
              <label className={`${display.className} ${labelClass}`} htmlFor="login-password">Password</label>
              <button type="button" className="mb-0.5 text-[12px] text-[#8a6a32] underline-offset-2 hover:underline" onClick={() => setShow((s) => !s)} aria-pressed={show}>
                {show ? 'Hide' : 'Show'}
              </button>
            </div>
            <PasswordField open={rulesOpen} onToggle={() => setRulesOpen((open) => !open)}>
              <input id="login-password" type={show ? 'text' : 'password'} value={password} onChange={(e) => setPassword(e.target.value)} autoComplete="current-password" required className={passwordFieldClass} />
            </PasswordField>
            {error ? <p role="alert" className="mt-2.5 text-sm text-[#8a3a3a]">{error}</p> : null}
            <button type="submit" disabled={busy || nameState !== 'valid' || password.length < 1} className="mt-4 w-full bg-[#cbb89a] py-3 text-[12px] tracking-[0.22em] text-white uppercase enabled:bg-[#6e2433]">
              {busy ? 'Please wait' : 'Sign in'}
            </button>
          </form>
        ) : (
          <form onSubmit={(e) => void submitChange(e)} className="mt-5" aria-label="Set a new password">
            <p className="mb-4 text-center text-[13px] text-[#6d6256]">A new password is required before continuing. At least 10 characters.</p>
            <div className="flex items-end justify-between">
              <label className={`${display.className} ${labelClass}`} htmlFor="new-password">New password</label>
              <button type="button" className="mb-0.5 text-[12px] text-[#8a6a32] underline-offset-2 hover:underline" onClick={() => setShow((s) => !s)} aria-pressed={show}>
                {show ? 'Hide' : 'Show'}
              </button>
            </div>
            <PasswordField open={rulesOpen} onToggle={() => setRulesOpen((open) => !open)}>
              <input id="new-password" type={show ? 'text' : 'password'} value={newPw} onChange={(e) => setNewPw(e.target.value)} autoComplete="new-password" required className={passwordFieldClass} />
            </PasswordField>
            <label className={`${display.className} ${labelClass} mt-3 block`} htmlFor="confirm-password">Confirm password</label>
            <input id="confirm-password" type={show ? 'text' : 'password'} value={confirmPw} onChange={(e) => setConfirmPw(e.target.value)} autoComplete="new-password" required className={fieldClass} />
            {error ? <p role="alert" className="mt-2.5 text-sm text-[#8a3a3a]">{error}</p> : null}
            <button type="submit" disabled={busy || newPw.length < 10 || confirmPw.length < 1} className="mt-4 w-full bg-[#cbb89a] py-3 text-[12px] tracking-[0.22em] text-white uppercase enabled:bg-[#6e2433]">
              {busy ? 'Please wait' : 'Set password and sign in'}
            </button>
          </form>
        )}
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
