'use client';
import { googleClient, requestOtp, createListingRequest } from '@dressrent/api-client';
import { useSearchParams } from 'next/navigation';
import { Suspense, useEffect, useRef, useState } from 'react';
import { SiteFooter } from '../../../components/home-landing';
import { SiteHeader } from '../../../components/site-header';
import { BFF } from '../../../lib/session';

const OUTFITS = ['Lehenga', 'Saree', 'Fusion wear', 'Sherwani', 'Bandhgala'] as const;
const fieldClass = 'border border-[#d0d0d0] px-3 py-2';

type GoogleAccounts = {
  accounts: {
    id: {
      initialize: (config: {
        client_id: string;
        callback?: (response: { credential: string }) => void;
        ux_mode?: 'popup' | 'redirect';
        login_uri?: string;
        use_fedcm_for_prompt?: boolean;
        context?: 'signin' | 'signup' | 'use';
      }) => void;
      renderButton: (parent: HTMLElement, options: { theme: string; size: string; text: string; width: number }) => void;
    };
  };
};

function PartnerRegisterForm() {
  const searchParams = useSearchParams();
  const googleSlot = useRef<HTMLDivElement>(null);
  const googleReady = useRef(false);
  const [clientId, setClientId] = useState<string | null | undefined>(undefined);
  const [name, setName] = useState('');
  const [email, setEmail] = useState('');
  const [phone, setPhone] = useState('');
  const [city, setCity] = useState('Raipur');
  const [outfit, setOutfit] = useState<(typeof OUTFITS)[number]>('Lehenga');
  const [size, setSize] = useState('');
  const [note, setNote] = useState('');
  const [challenge, setChallenge] = useState('');
  const [code, setCode] = useState('');
  const [saving, setSaving] = useState(false);
  const [sent, setSent] = useState(false);
  const [error, setError] = useState('');
  const digits = phone.replace(/\D/g, '');
  const ready = name.trim().length > 0 && email.includes('@') && digits.length === 10 && city.trim().length > 0 && size.trim().length > 0 && note.length <= 400;

  useEffect(() => {
    const mode = searchParams.get('google');
    if (mode === 'phone') {
      const fromGoogleName = searchParams.get('name');
      const fromGoogleEmail = searchParams.get('email');
      if (fromGoogleName && fromGoogleName !== 'Owner') setName(fromGoogleName);
      if (fromGoogleEmail) setEmail(fromGoogleEmail);
    } else if (mode === 'failed') {
      setError('Google sign-in did not complete. Use the form below, or try again in Chrome.');
    }
  }, [searchParams]);

  useEffect(() => {
    let gone = false;
    void googleClient(BFF)
      .then((res) => { if (!gone) setClientId(res.client_id); })
      .catch(() => { if (!gone) setClientId(null); });
    return () => { gone = true; };
  }, []);

  useEffect(() => {
    if (!clientId || !googleSlot.current || googleReady.current) return;
    const parent = googleSlot.current;
    const loginUri = `${window.location.origin}/partner/google`;
    const start = () => {
      const google = (window as Window & { google?: GoogleAccounts }).google;
      if (!google) return;
      googleReady.current = true;
      google.accounts.id.initialize({
        client_id: clientId,
        ux_mode: 'redirect',
        login_uri: loginUri,
        use_fedcm_for_prompt: false,
        context: 'signup',
      });
      parent.replaceChildren();
      google.accounts.id.renderButton(parent, { theme: 'outline', size: 'large', text: 'signin_with', width: 360 });
    };
    const existing = document.querySelector<HTMLScriptElement>('script[data-google-gsi]');
    if (existing) {
      start();
      return;
    }
    const script = document.createElement('script');
    script.src = 'https://accounts.google.com/gsi/client';
    script.async = true;
    script.dataset.googleGsi = '1';
    script.onload = start;
    document.body.appendChild(script);
  }, [clientId]);

  return (
    <div className="bg-white text-[#1c1c1c]">
      <SiteHeader />
      <main className="mx-auto max-w-xl px-6 py-16">
        <p className="text-[11px] tracking-[0.28em] text-[#9a9a9a] uppercase">Partner with us</p>
        <h1 className="mt-3 font-[family-name:var(--font-display)] text-4xl tracking-[0.08em]">Create account</h1>
        <p className="mt-4 text-sm leading-6 text-[#6b6b6b]">
          Google brings your name and email. There is no password. The phone still confirms the account, because every owner account needs one.
          Use the same address in the browser bar: <span className="text-[#1c1c1c]">127.0.0.1:3100</span>, not localhost.
        </p>
        {sent ? (
          <div className="mt-12">
            <p className="font-[family-name:var(--font-display)] text-3xl tracking-[0.14em] uppercase">Cloth Owner Registration</p>
            <a href="/partner" className="mt-8 inline-block text-sm tracking-[0.12em] uppercase underline">Send another piece</a>
          </div>
        ) : (
          <>
            <div className="mt-10">
              {clientId ? <div ref={googleSlot} /> : (
                <button type="button" disabled className="w-full border border-[#d0d0d0] py-3 text-[12px] tracking-[0.16em] uppercase disabled:opacity-70">
                  Login with Google
                </button>
              )}
              {clientId === null ? <p className="mt-3 text-sm text-[#6b6b6b]">Google sign-in is not set up yet.</p> : null}
            </div>
            <form
              className="mt-10 grid gap-4"
              onSubmit={(event) => {
                event.preventDefault();
                if (!ready || saving) return;
                setSaving(true);
                setError('');
                const fail = (codeName: string) => {
                  if (codeName === 'PASSWORD_LOGIN_REQUIRED') setError('This number cannot register here.');
                  else if (codeName === 'PHONE_IN_USE') setError('This phone already belongs to another account.');
                  else if (codeName === 'OTP_INVALID' || codeName === 'OTP_ALREADY_CONSUMED') setError('That code is not valid.');
                  else if (codeName === 'OTP_RATE_LIMITED') setError('Too many codes. Wait a moment and try again.');
                  else if (codeName === 'SAVE') setError('Could not save this piece.');
                  else setError('Could not create this account.');
                };
                void (async () => {
                  if (!challenge) {
                    try {
                      const sentCode = await requestOtp(BFF, `+91${digits}`);
                      setChallenge(sentCode.challenge_id);
                    } catch (caught) {
                      fail(caught instanceof Error ? caught.message : 'FAILED');
                    }
                    return;
                  }
                  if (code.trim().length < 4) {
                    setError('That code is not valid.');
                    return;
                  }
                  const session = await fetch('/api/session', {
                    method: 'POST',
                    headers: { 'content-type': 'application/json' },
                    body: JSON.stringify({
                      challenge_id: challenge,
                      code: code.trim(),
                      name: name.trim(),
                      email: email.trim(),
                    }),
                  });
                  const value = await session.json() as { code?: string };
                  if (!session.ok) {
                    fail(value.code ?? 'FAILED');
                    return;
                  }
                  try {
                    await createListingRequest(BFF, {
                      name: name.trim(),
                      phone: digits,
                      city: city.trim(),
                      outfit,
                      size: size.trim(),
                      note: note.trim(),
                      email: email.trim(),
                    });
                    setSent(true);
                  } catch {
                    fail('SAVE');
                  }
                })().finally(() => setSaving(false));
              }}
            >
              <label className="grid gap-2 text-sm">
                <span className="text-[12px] tracking-[0.16em] uppercase">Name</span>
                <input value={name} onChange={(event) => setName(event.target.value)} maxLength={80} required className={fieldClass} />
              </label>
              <label className="grid gap-2 text-sm">
                <span className="text-[12px] tracking-[0.16em] uppercase">Email</span>
                <input value={email} onChange={(event) => setEmail(event.target.value)} type="email" maxLength={120} required className={fieldClass} />
              </label>
              <label className="grid gap-2 text-sm">
                <span className="text-[12px] tracking-[0.16em] uppercase">Phone</span>
                <input value={phone} onChange={(event) => { setPhone(event.target.value); setChallenge(''); setCode(''); }} inputMode="numeric" required className={fieldClass} />
              </label>
              <label className="grid gap-2 text-sm">
                <span className="text-[12px] tracking-[0.16em] uppercase">City</span>
                <input value={city} onChange={(event) => setCity(event.target.value)} maxLength={40} required className={fieldClass} />
              </label>
              <label className="grid gap-2 text-sm">
                <span className="text-[12px] tracking-[0.16em] uppercase">Outfit</span>
                <select value={outfit} onChange={(event) => setOutfit(event.target.value as (typeof OUTFITS)[number])} className={fieldClass}>
                  {OUTFITS.map((item) => <option key={item}>{item}</option>)}
                </select>
              </label>
              <label className="grid gap-2 text-sm">
                <span className="text-[12px] tracking-[0.16em] uppercase">Size</span>
                <input value={size} onChange={(event) => setSize(event.target.value)} maxLength={40} required className={fieldClass} />
              </label>
              <label className="grid gap-2 text-sm">
                <span className="text-[12px] tracking-[0.16em] uppercase">Note</span>
                <textarea value={note} onChange={(event) => setNote(event.target.value)} maxLength={400} rows={4} className={fieldClass} />
              </label>
              {challenge ? (
                <label className="grid gap-2 text-sm">
                  <span className="text-[12px] tracking-[0.16em] uppercase">Code</span>
                  <input value={code} onChange={(event) => setCode(event.target.value)} inputMode="numeric" autoComplete="one-time-code" required className={fieldClass} />
                </label>
              ) : null}
              {error ? <p className="text-sm text-[#8d234c]">{error}</p> : null}
              <button type="submit" disabled={!ready || saving || (Boolean(challenge) && code.trim().length < 4)} className="mt-2 flex w-full items-center justify-center bg-[#111] py-4 text-[12px] tracking-[0.18em] text-white uppercase disabled:opacity-40">
                Create account
              </button>
            </form>
          </>
        )}
      </main>
      <SiteFooter />
    </div>
  );
}

export default function PartnerRegister() {
  return (
    <Suspense fallback={<div className="min-h-screen bg-white" />}>
      <PartnerRegisterForm />
    </Suspense>
  );
}
