'use client';
import Image from 'next/image';
import Link from 'next/link';
import { createContext, useContext, useEffect, useMemo, useState, type ReactNode } from 'react';
import { getLook, inr, type Look } from '../lib/looks';

export type BagLine = { id: string; size: string; qty: number; start: string; end: string };

function formatWindow(iso: string) {
  const [year, month, day] = iso.split('-').map(Number);
  if (!year || !month || !day) return iso;
  return new Date(year, month - 1, day).toLocaleDateString('en-GB', { day: 'numeric', month: 'short', year: 'numeric' });
}

function readBag(raw: string): BagLine[] {
  const parsed: unknown = JSON.parse(raw);
  if (!Array.isArray(parsed)) return [];
  return parsed.flatMap((item) => {
    if (!item || typeof item !== 'object') return [];
    const row = item as Partial<BagLine>;
    if (typeof row.id !== 'string' || typeof row.size !== 'string' || typeof row.qty !== 'number') return [];
    if (typeof row.start !== 'string' || typeof row.end !== 'string' || !(row.end > row.start)) return [];
    return [{ id: row.id, size: row.size, qty: Math.min(3, Math.max(1, row.qty)), start: row.start, end: row.end }];
  });
}

type Shop = {
  ready: boolean;
  looks: Look[];
  saved: string[];
  toggleSaved: (id: string) => void;
  bag: BagLine[];
  bagOpen: boolean;
  setBagOpen: (open: boolean) => void;
  addToBag: (line: BagLine) => void;
  setLineQty: (id: string, size: string, qty: number) => void;
  removeLine: (id: string, size: string) => void;
};

const Ctx = createContext<Shop | null>(null);
const SAVED_KEY = 'outfix-saved';
const BAG_KEY = 'outfix-bag';

export function useShop() {
  const value = useContext(Ctx);
  if (!value) throw new Error('ShopProvider missing');
  return value;
}

export function ShopProvider({ children, looks }: { children: ReactNode; looks: Look[] }) {
  const [ready, setReady] = useState(false);
  const [saved, setSaved] = useState<string[]>([]);
  const [bag, setBag] = useState<BagLine[]>([]);
  const [bagOpen, setBagOpen] = useState(false);

  useEffect(() => {
    try {
      const savedRaw = localStorage.getItem(SAVED_KEY);
      const bagRaw = localStorage.getItem(BAG_KEY);
      if (savedRaw) setSaved(JSON.parse(savedRaw) as string[]);
      if (bagRaw) setBag(readBag(bagRaw));
    } catch {
      /* ignore a bad local copy */
    }
    setReady(true);
  }, []);

  useEffect(() => {
    if (ready) localStorage.setItem(SAVED_KEY, JSON.stringify(saved));
  }, [ready, saved]);

  useEffect(() => {
    if (ready) localStorage.setItem(BAG_KEY, JSON.stringify(bag));
  }, [ready, bag]);

  const value = useMemo<Shop>(() => ({
    ready,
    looks,
    saved,
    toggleSaved: (id) => setSaved((current) => (current.includes(id) ? current.filter((item) => item !== id) : [...current, id])),
    bag,
    bagOpen,
    setBagOpen,
    addToBag: (line) => {
      setBag((current) => {
        const index = current.findIndex((item) => item.id === line.id && item.size === line.size);
        if (index === -1) return [...current, line];
        return current.map((item, i) => (i === index ? { ...item, qty: Math.min(3, item.qty + line.qty), start: line.start, end: line.end } : item));
      });
      setBagOpen(true);
    },
    setLineQty: (id, size, qty) => setBag((current) => current.map((item) => (item.id === id && item.size === size ? { ...item, qty } : item))),
    removeLine: (id, size) => setBag((current) => current.filter((item) => !(item.id === id && item.size === size))),
  }), [ready, looks, saved, bag, bagOpen]);

  return (
    <Ctx.Provider value={value}>
      {children}
      <BagDrawer />
    </Ctx.Provider>
  );
}

function BagDrawer() {
  const { bag, bagOpen, looks, setBagOpen, setLineQty, removeLine } = useShop();
  const lines = bag.map((line) => ({ line, look: getLook(line.id, looks) })).filter((row): row is { line: BagLine; look: Look } => Boolean(row.look));
  const rent = lines.reduce((sum, row) => sum + row.look.rentPaise * row.line.qty, 0);

  if (!bagOpen) return null;

  return (
    <div className="fixed inset-0 z-50">
      <button type="button" aria-label="Close bag" className="absolute inset-0 bg-black/45" onClick={() => setBagOpen(false)} />
      <aside className="absolute top-0 right-0 flex h-full w-full max-w-md flex-col bg-white text-[#1a1a1a] shadow-xl" aria-label="Your bag">
        <div className="flex items-center justify-between border-b border-[#ececec] px-5 py-4">
          <h2 className="text-[12px] tracking-[0.2em] uppercase">Your bag</h2>
          <button type="button" className="text-sm" onClick={() => setBagOpen(false)}>Close</button>
        </div>
        {lines.length === 0 ? (
          <div className="flex flex-1 flex-col items-center justify-center gap-4 px-6 text-center">
            <p className="text-sm text-[#6b6b6b]">Your bag is empty.</p>
            <Link href="/collections/women" className="bg-[#111] px-5 py-3 text-[11px] tracking-[0.18em] text-white uppercase" onClick={() => setBagOpen(false)}>
              Browse women
            </Link>
          </div>
        ) : (
          <>
            <ul className="flex-1 space-y-5 overflow-y-auto px-5 py-5">
              {lines.map(({ line, look }) => (
                <li key={`${line.id}-${line.size}`} className="flex gap-4">
                  <Link href={`/tryon/${look.id}`} className="relative h-28 w-20 shrink-0 overflow-hidden bg-[#f3f1ee]" onClick={() => setBagOpen(false)}>
                    <Image src={look.image} alt="" fill sizes="80px" unoptimized={look.image.startsWith('http')} className="object-cover" />
                  </Link>
                  <div className="min-w-0 flex-1">
                    <Link href={`/tryon/${look.id}`} className="text-sm" onClick={() => setBagOpen(false)}>{look.name}</Link>
                    <p className="mt-1 text-xs tracking-[0.12em] text-[#6b6b6b] uppercase">Size {line.size}</p>
                    <p className="mt-1 text-xs text-[#6b6b6b]">{formatWindow(line.start)} – {formatWindow(line.end)}</p>
                    <p className="mt-1 text-sm">{inr(look.rentPaise)} <span className="text-[#8a8a8a]">/ day</span></p>
                    <div className="mt-3 flex items-center gap-3">
                      <div className="flex items-center border border-[#d0d0d0]">
                        <button type="button" className="px-2 py-1" aria-label={`Decrease ${look.name}`} onClick={() => setLineQty(line.id, line.size, Math.max(1, line.qty - 1))}>−</button>
                        <span className="min-w-6 text-center text-sm">{line.qty}</span>
                        <button type="button" className="px-2 py-1" aria-label={`Increase ${look.name}`} onClick={() => setLineQty(line.id, line.size, Math.min(3, line.qty + 1))}>+</button>
                      </div>
                      <button type="button" className="text-xs underline" onClick={() => removeLine(line.id, line.size)}>Remove</button>
                    </div>
                  </div>
                </li>
              ))}
            </ul>
            <div className="border-t border-[#ececec] px-5 py-5">
              <p className="flex justify-between text-sm">
                <span>Rent</span>
                <span>{inr(rent)} / day</span>
              </p>
              <p className="mt-1 text-xs leading-5 text-[#6b6b6b]">The refundable deposit is confirmed with the booking. Whatever remains is returned after the outfit is checked back in Raipur.</p>
              <Link href="/login?next=/account" className="mt-4 flex w-full items-center justify-center bg-[#111] py-4 text-[12px] tracking-[0.18em] text-white uppercase" onClick={() => setBagOpen(false)}>
                Sign in to enquire
              </Link>
            </div>
          </>
        )}
      </aside>
    </div>
  );
}
