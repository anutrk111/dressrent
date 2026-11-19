'use client';
import Image from 'next/image';
import Link from 'next/link';
import { useRef, useState } from 'react';
import { createDressBooking, idemKeyFor, requestTryon, uploadMedia } from '@dressrent/api-client';
import type { Look } from '../lib/looks';
import { inr } from '../lib/looks';
import { BFF } from '../lib/session';
import { useShop } from './shop';

const SIZES = ['XS', 'S', 'M', 'L', 'XL'];
const VIEWS = ['center', 'top', 'center bottom'] as const;

function isoDate(date: Date) {
  const month = String(date.getMonth() + 1).padStart(2, '0');
  const day = String(date.getDate()).padStart(2, '0');
  return `${date.getFullYear()}-${month}-${day}`;
}

function dayAfter(iso: string) {
  const [year, month, day] = iso.split('-').map(Number);
  return isoDate(new Date(year, month - 1, day + 1));
}

export function LookDetail({ look }: { look: Look }) {
  const [size, setSize] = useState('XS');
  const [custom, setCustom] = useState(false);
  const [qty, setQty] = useState(1);
  const [view, setView] = useState(0);
  const [guide, setGuide] = useState(false);
  const [startDate, setStartDate] = useState('');
  const [endDate, setEndDate] = useState('');
  const [trying, setTrying] = useState(false);
  const today = isoDate(new Date());
  const windowReady = startDate >= today && endDate > startDate;
  const { saved, toggleSaved, addToBag } = useShop();
  const kept = saved.includes(look.id);
  const [consent, setConsent] = useState(false);
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState('');
  const [step, setStep] = useState<1 | 2>(1);
  const [preview, setPreview] = useState('');
  const fileRef = useRef<HTMLInputElement>(null);
  const cameraRef = useRef<HTMLInputElement>(null);

  function closeTryon() {
    setTrying(false);
    setStep(1);
    setNote('');
    setPreview((current) => {
      if (current) URL.revokeObjectURL(current);
      return '';
    });
  }

  function explain(message: string) {
    if (message === 'FEATURE_DISABLED') return 'Try-on is not switched on for this site yet.';
    if (message === 'IMAGE_SIZE_INVALID') return 'Use a photo under 10 MB.';
    if (message === 'IMAGE_TYPE_INVALID') return 'Use a JPEG, PNG, or WebP photo.';
    if (message === 'QUEUED') return 'Your photo is in. The try-on is being prepared.';
    if (message === 'API_UNAVAILABLE' || message === 'UPLOAD_FAILED') return 'The photo could not be sent. Try again.';
    return 'The photo could not be sent. Try again.';
  }

  async function start(file: File) {
    setBusy(true);
    setNote('');
    try {
      if (!file.size || file.size > 10 * 1024 * 1024) throw new Error('IMAGE_SIZE_INVALID');
      if (!['image/jpeg', 'image/png', 'image/webp'].includes(file.type)) throw new Error('IMAGE_TYPE_INVALID');
      setPreview((current) => {
        if (current) URL.revokeObjectURL(current);
        return URL.createObjectURL(file);
      });
      setStep(2);
      const bytes = new Uint8Array(await file.arrayBuffer());
      const mediaId = await uploadMedia(BFF, '', 'TRYON_INPUT', bytes, file.type || 'image/jpeg');
      const session = await requestTryon(BFF, '', mediaId, look.id, idemKeyFor(`tryon:${mediaId}:${look.id}`));
      setNote(explain(session.state));
    } catch (error) {
      const message = error instanceof Error ? error.message : 'FAILED';
      setStep(2);
      setNote(explain(message));
    } finally {
      setBusy(false);
      if (fileRef.current) fileRef.current.value = '';
    }
  }

  const remote = look.image.startsWith('http');
  return (
    <div className="bg-white text-[#1a1a1a]">
      <div className="mx-auto grid max-w-[1200px] gap-8 px-4 py-8 lg:grid-cols-[1.15fr_0.85fr] lg:px-6">
        <div className="flex gap-3">
          <div className="flex w-14 shrink-0 flex-col gap-2 sm:w-16">
            {VIEWS.map((position, index) => (
              <button key={position} type="button" aria-label={`View ${index + 1}`} className={`relative aspect-[3/4] overflow-hidden border ${view === index ? 'border-[#1a1a1a]' : 'border-[#e6e6e6]'}`} onClick={() => setView(index)}>
                <Image src={look.image} alt="" fill sizes="64px" unoptimized={remote} className="object-cover" style={{ objectPosition: position }} />
              </button>
            ))}
          </div>
          <div className="relative min-h-[520px] flex-1 overflow-hidden bg-[#f3f1ee]">
            <Image src={look.image} alt={look.name} fill priority sizes="(min-width: 1024px) 55vw, 100vw" unoptimized={remote} className="object-cover" style={{ objectPosition: VIEWS[view] }} />
          </div>
        </div>
        <div>
          <p className="text-sm text-[#6b6b6b]">{look.category}</p>
          <div className="mt-2 flex items-start justify-between gap-4">
            <h1 className="font-[family-name:var(--font-display)] text-3xl leading-tight">{look.name}</h1>
            <button type="button" aria-pressed={kept} aria-label={kept ? 'Remove from saved' : 'Save'} className="p-1" onClick={() => toggleSaved(look.id)}>
              <svg viewBox="0 0 24 24" className="size-5" fill={kept ? 'currentColor' : 'none'} stroke="currentColor" strokeWidth="1.4" aria-hidden>
                <path d="M12 20s-7-4.4-7-9a4 4 0 0 1 7-2 4 4 0 0 1 7 2c0 4.6-7 9-7 9z" />
              </svg>
            </button>
          </div>
          <p className="mt-4 max-w-md text-sm leading-6 text-[#5c5c5c]">{look.description}</p>
          <p className="mt-6 text-lg">Rent {inr(look.rentPaise)} <span className="text-sm text-[#6b6b6b]">/ day</span></p>
          <p className="mt-1 text-sm text-[#6b6b6b]">Refundable deposit {inr(look.depositPaise)}</p>
          <p className="mt-5 text-sm">Colour: {look.colour}</p>
          <div className="mt-6 flex items-center justify-between">
            <p className="text-[12px] tracking-[0.16em] uppercase">Size</p>
            <button type="button" className="text-sm underline" onClick={() => setGuide((open) => !open)}>Size guide</button>
          </div>
          <div className="mt-3 flex flex-wrap gap-2">
            {SIZES.map((item) => (
              <button key={item} type="button" className={`min-w-11 border px-3 py-2 text-sm ${!custom && size === item ? 'border-[#1a1a1a] bg-[#1a1a1a] text-white' : 'border-[#d0d0d0]'}`} onClick={() => { setSize(item); setCustom(false); }}>
                {item}
              </button>
            ))}
          </div>
          <button type="button" className={`mt-2 border px-4 py-2 text-sm ${custom ? 'border-[#1a1a1a] bg-[#1a1a1a] text-white' : 'border-[#d0d0d0]'}`} onClick={() => setCustom(true)}>
            Custom size
          </button>
          {guide ? (
            <div className="mt-4 border border-[#e6e6e6] p-4 text-sm">
              <p className="text-[11px] tracking-[0.16em] uppercase">Size guide</p>
              <p className="mt-2 text-[#5c5c5c]">XS to XL follow the atelier block. Custom size is measured at the fitting in Raipur before the hold is confirmed.</p>
            </div>
          ) : null}
          <div className="mt-6 flex items-center gap-4">
            <p className="text-[12px] tracking-[0.16em] uppercase">Quantity</p>
            <div className="flex items-center border border-[#d0d0d0]">
              <button type="button" className="px-3 py-2" aria-label="Decrease quantity" onClick={() => setQty((value) => Math.max(1, value - 1))}>−</button>
              <span className="min-w-8 text-center text-sm">{qty}</span>
              <button type="button" className="px-3 py-2" aria-label="Increase quantity" onClick={() => setQty((value) => Math.min(3, value + 1))}>+</button>
            </div>
          </div>
          <p className="mt-5 text-sm text-[#6b6b6b]">Reserved for your dates. Delivery in Raipur.</p>
          <div className="mt-4 grid grid-cols-2 gap-3">
            <label className="grid gap-2 text-sm">
              <span className="text-[12px] tracking-[0.16em] uppercase">Start date</span>
              <input
                type="date"
                required
                value={startDate}
                min={today}
                className="border border-[#d0d0d0] px-3 py-2"
                onChange={(event) => {
                  const next = event.target.value;
                  setStartDate(next);
                  setEndDate((current) => (next && current > next ? current : ''));
                }}
              />
            </label>
            <label className="grid gap-2 text-sm">
              <span className="text-[12px] tracking-[0.16em] uppercase">End date</span>
              <input
                type="date"
                required
                value={endDate}
                min={startDate ? dayAfter(startDate) : dayAfter(today)}
                disabled={!startDate}
                className="border border-[#d0d0d0] px-3 py-2 disabled:bg-[#f6f6f6]"
                onChange={(event) => setEndDate(event.target.value)}
              />
            </label>
          </div>
          <p className="mt-5 text-sm leading-6 text-[#5c5c5c]">
            Please note: the refundable deposit for this outfit is {inr(look.depositPaise)}. It is confirmed with your booking. Whatever remains is returned after the outfit comes back to Raipur and is checked. Damage or a late return can be taken from this deposit.
          </p>
          <button type="button" className="mt-6 flex w-full items-center justify-center gap-2 bg-[#111] py-4 text-[12px] tracking-[0.18em] text-white uppercase" onClick={() => setTrying(true)}>
            Virtual try-on
          </button>
          <button
            type="button"
            disabled={!windowReady}
            className="mt-3 flex w-full items-center justify-center border border-[#111] bg-[#111] py-4 text-[12px] tracking-[0.18em] text-white uppercase disabled:opacity-40"
            onClick={() => {
              if (!windowReady) return;
              const chosen = custom ? 'Custom' : size;
              addToBag({ id: look.id, size: chosen, qty, start: startDate, end: endDate });
              void createDressBooking(BFF, {
                dress_id: look.id,
                name: look.name,
                size: chosen,
                qty,
                start_date: startDate,
                end_date: endDate,
              }).catch(() => undefined);
            }}
          >
            Enquire now
          </button>
          {trying ? (
            <div className="fixed inset-0 z-50 flex items-center justify-center bg-[#d9d9d9]/80 p-3 sm:p-6" role="dialog" aria-modal="true" aria-labelledby="tryon-title" onClick={closeTryon}>
              <div className="grid max-h-[92vh] w-full max-w-5xl overflow-hidden rounded-[28px] bg-white shadow-2xl md:grid-cols-[1.15fr_0.9fr]" onClick={(event) => event.stopPropagation()}>
                <div className="relative min-h-64 bg-black md:min-h-[640px]">
                  {step === 2 && preview ? (
                    <img src={preview} alt="Your try-on photo" className="absolute inset-0 h-full w-full object-cover" />
                  ) : (
                    <Image src={look.image} alt={look.name} fill sizes="(min-width: 768px) 55vw, 100vw" unoptimized={remote} className="object-cover" />
                  )}
                </div>
                <div className="relative flex max-h-[92vh] flex-col overflow-y-auto px-6 py-5 sm:px-8">
                  <div className="flex items-start justify-between gap-4">
                    <div>
                      <h2 id="tryon-title" className="text-lg font-semibold">Try It On</h2>
                      <p className="text-sm text-[#8a8a8a]">See how it looks on you</p>
                    </div>
                    <button type="button" className="grid size-9 place-items-center rounded-full text-xl text-[#6b6b6b] hover:bg-[#f3f3f3]" aria-label="Close try-on" onClick={closeTryon}>×</button>
                  </div>
                  <div className="mt-8 flex items-center justify-center gap-3" aria-label={`Step ${step} of 2`}>
                    <span className={`grid size-8 place-items-center rounded-full text-sm ${step === 1 ? 'bg-[#1a1a1a] text-white' : 'bg-[#ececec] text-[#6b6b6b]'}`}>1</span>
                    <span className="h-px w-16 bg-[#e4e4e4]" />
                    <span className={`grid size-8 place-items-center rounded-full text-sm ${step === 2 ? 'bg-[#1a1a1a] text-white' : 'bg-[#ececec] text-[#6b6b6b]'}`}>2</span>
                  </div>
                  {step === 1 ? (
                    <div className="mt-8 text-center">
                      <p className="text-2xl font-semibold">Ready to try it on?</p>
                      <p className="mx-auto mt-2 max-w-xs text-sm text-[#8a8a8a]">Upload your photo and see how it looks on you.</p>
                      <p className="mx-auto mt-5 max-w-sm rounded-xl bg-[#f3f4f6] px-4 py-3 text-sm text-[#6b6b6b]">Please upload a full-length photo for the best try-on.</p>
                      <div className="relative mx-auto mt-6 size-24 overflow-hidden rounded-full border border-[#ececec]">
                        <Image src={look.image} alt="" fill sizes="96px" unoptimized={remote} className="object-cover object-top" />
                      </div>
                      <input ref={fileRef} type="file" accept="image/jpeg,image/png,image/webp" className="hidden" aria-label="Choose your photo" onChange={(event) => { const file = event.target.files?.[0]; if (file) void start(file); }} />
                      <input ref={cameraRef} type="file" accept="image/jpeg,image/png,image/webp" capture="environment" className="hidden" aria-label="Take a photo in a mirror" onChange={(event) => { const file = event.target.files?.[0]; if (file) void start(file); }} />
                      <button type="button" disabled={!consent || busy} className="mt-6 flex w-full items-center justify-center gap-2 rounded-full bg-[#1a1a1a] py-3.5 text-sm font-medium text-white disabled:opacity-40" onClick={() => fileRef.current?.click()}>
                        + {busy ? 'Uploading…' : 'Choose Your Photo'}
                      </button>
                      <button type="button" disabled={!consent || busy} className="mt-3 flex w-full items-center justify-center gap-2 rounded-full border border-[#e4e4e4] py-3.5 text-sm disabled:opacity-40" onClick={() => cameraRef.current?.click()}>
                        Take a photo in a mirror
                      </button>
                      <label className="mt-5 flex items-start justify-center gap-2 text-left text-xs leading-5 text-[#8a8a8a]">
                        <input type="checkbox" className="mt-0.5" checked={consent} onChange={(event) => setConsent(event.target.checked)} />
                        <span>I agree to use my photo only for this try-on. The picture can be wrong.</span>
                      </label>
                    </div>
                  ) : (
                    <div className="mt-8 text-center">
                      <p className="text-2xl font-semibold">Your photo</p>
                      {preview ? (
                        <div className="mx-auto mt-6 size-28 overflow-hidden rounded-full">
                          <img src={preview} alt="" className="h-full w-full object-cover" />
                        </div>
                      ) : null}
                      <p className="mx-auto mt-5 max-w-xs text-sm text-[#6b6b6b]" role="status">{note}</p>
                      <button type="button" className="mt-6 w-full rounded-full border border-[#e4e4e4] py-3.5 text-sm" onClick={() => { setStep(1); setNote(''); }}>
                        Choose another photo
                      </button>
                    </div>
                  )}
                </div>
              </div>
            </div>
          ) : null}
        </div>
      </div>
      <section className="border-t border-[#e6e6e6]">
        <div className="mx-auto max-w-[1200px] px-4 lg:px-6">
          <details open className="border-b border-[#e6e6e6] py-5">
            <summary className="cursor-pointer text-[12px] tracking-[0.18em] uppercase">Product details</summary>
            <dl className="mt-4 grid max-w-lg gap-3 text-sm">
              <div className="flex justify-between gap-6"><dt className="text-[#6b6b6b]">Style</dt><dd>{look.group}</dd></div>
              <div className="flex justify-between gap-6"><dt className="text-[#6b6b6b]">Colour</dt><dd>{look.colour}</dd></div>
              <div className="flex justify-between gap-6"><dt className="text-[#6b6b6b]">Fabric</dt><dd>{look.fabric}</dd></div>
              <div className="flex justify-between gap-6"><dt className="text-[#6b6b6b]">Size</dt><dd>{custom ? 'Custom' : size}</dd></div>
            </dl>
          </details>
          <details className="border-b border-[#e6e6e6] py-5">
            <summary className="cursor-pointer text-[12px] tracking-[0.18em] uppercase">Rental</summary>
            <p className="mt-4 max-w-lg text-sm leading-6 text-[#5c5c5c]">One verified unit. The refundable deposit of {inr(look.depositPaise)} is confirmed with the booking. Whatever remains is returned after the outfit comes back to Raipur and is checked. Damage or a late return can be taken from this deposit.</p>
          </details>
          <p className="py-6 text-sm">
            <Link href={look.audience === 'men' ? '/collections/men' : '/collections/women'} className="underline">Back to the edit</Link>
          </p>
        </div>
      </section>
    </div>
  );
}
