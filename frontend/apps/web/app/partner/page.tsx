'use client';
import { createListingRequest, getMe, uploadMedia } from '@dressrent/api-client';
import { useEffect, useState } from 'react';
import { SiteFooter } from '../../components/home-landing';
import { SiteHeader } from '../../components/site-header';
import { BFF } from '../../lib/session';

const OUTFITS = ['Lehenga', 'Saree', 'Fusion wear', 'Sherwani', 'Bandhgala'] as const;
const fieldClass = 'border border-[#d0d0d0] px-3 py-2';

export default function PartnerHome() {
  const [ready, setReady] = useState(false);
  const [signedIn, setSignedIn] = useState(false);
  const [name, setName] = useState('');
  const [email, setEmail] = useState('');
  const [phone, setPhone] = useState('');
  const [city, setCity] = useState('Raipur');
  const [outfit, setOutfit] = useState<(typeof OUTFITS)[number]>('Lehenga');
  const [size, setSize] = useState('');
  const [note, setNote] = useState('');
  const [file, setFile] = useState<File | null>(null);
  const [saving, setSaving] = useState(false);
  const [sent, setSent] = useState(false);
  const [error, setError] = useState('');

  useEffect(() => {
    let gone = false;
    void getMe(BFF, '')
      .then((me) => {
        if (gone) return;
        const digits = me.mobile.replace(/\D/g, '').slice(-10);
        setName(me.display_name ?? '');
        setEmail(me.email ?? '');
        setPhone(digits);
        setSignedIn(true);
        setReady(true);
      })
      .catch(() => {
        if (!gone) setReady(true);
      });
    return () => { gone = true; };
  }, []);

  const canSend = name.trim().length > 0 && email.includes('@') && phone.length === 10 && city.trim().length > 0 && size.trim().length > 0;

  return (
    <div className="bg-white text-[#1c1c1c]">
      <SiteHeader />
      <main className="mx-auto max-w-xl px-6 py-16">
        <p className="text-[11px] tracking-[0.28em] text-[#9a9a9a] uppercase">Partner with us</p>
        <h1 className="mt-3 font-[family-name:var(--font-display)] text-4xl tracking-[0.08em]">Your pieces</h1>
        {!ready ? null : !signedIn ? (
          <p className="mt-8 text-sm leading-6">
            Sign in to send a piece. <a className="underline" href="/partner/register">Create account</a>
          </p>
        ) : sent ? (
          <p className="mt-10 font-[family-name:var(--font-display)] text-3xl tracking-[0.14em] uppercase">Cloth Owner Registration</p>
        ) : (
          <form
            className="mt-10 grid gap-4"
            onSubmit={(event) => {
              event.preventDefault();
              if (!canSend || saving) return;
              setSaving(true);
              setError('');
              void (async () => {
                let photo: string | undefined;
                if (file) {
                  const bytes = new Uint8Array(await file.arrayBuffer());
                  photo = await uploadMedia(BFF, '', 'LISTING_EVIDENCE', bytes, file.type);
                }
                await createListingRequest(BFF, {
                  name: name.trim(),
                  phone,
                  city: city.trim(),
                  outfit,
                  size: size.trim(),
                  note: note.trim(),
                  email: email.trim(),
                  ...(photo ? { photo_media_id: photo } : {}),
                });
                setSent(true);
              })().catch(() => setError('Could not save this piece.')).finally(() => setSaving(false));
            }}
          >
            <p className="text-sm text-[#6b6b6b]">This sends a request. It does not publish the piece or take a payment.</p>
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
            <label className="grid gap-2 text-sm">
              <span className="text-[12px] tracking-[0.16em] uppercase">Photo</span>
              <input
                type="file"
                accept="image/jpeg,image/png,image/webp"
                onChange={(event) => setFile(event.target.files?.[0] ?? null)}
                className={fieldClass}
              />
            </label>
            {error ? <p className="text-sm text-[#8d234c]">{error}</p> : null}
            <button type="submit" disabled={!canSend || saving} className="mt-2 flex w-full items-center justify-center bg-[#111] py-4 text-[12px] tracking-[0.18em] text-white uppercase disabled:opacity-40">
              Send this piece
            </button>
          </form>
        )}
      </main>
      <SiteFooter />
    </div>
  );
}
