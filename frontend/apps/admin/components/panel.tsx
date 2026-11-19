import type { ReactNode } from 'react';

export function Panel({ children }: { children: ReactNode }) {
  return <div className="mx-auto grid max-w-[1180px] gap-4">{children}</div>;
}

export function Kicker({ children }: { children: ReactNode }) {
  return <p className="text-xs text-[#8d867e]">{children}</p>;
}

export function TitleRow({ title, children }: { title: string; children?: ReactNode }) {
  return (
    <div className="flex flex-wrap items-end justify-between gap-3">
      <h1 className="text-[32px] leading-none font-semibold tracking-tight">{title}</h1>
      <div className="flex flex-wrap items-center gap-2">{children}</div>
    </div>
  );
}

export function Card({ children, className = '' }: { children: ReactNode; className?: string }) {
  return <section className={`rounded-2xl bg-white p-4 shadow-[0_1px_2px_rgba(40,24,16,0.04)] ${className}`}>{children}</section>;
}

export function Stat({ label, value, hint, tone = 'plain' }: { label: string; value: string; hint: string; tone?: 'plain' | 'wine' | 'alert' }) {
  const wine = tone === 'wine';
  return (
    <article className={`rounded-2xl p-4 ${wine ? 'bg-[#7a1846] text-white' : 'bg-white'}`}>
      <p className={`text-sm ${wine ? 'text-white/80' : 'text-[#6f6862]'}`}>{label}</p>
      <p className="mt-2 text-[32px] leading-none font-semibold tracking-tight">{value}</p>
      <p className={`mt-2 text-xs ${tone === 'alert' ? 'text-[#b4233a]' : wine ? 'text-white/75' : 'text-[#8d867e]'}`}>{hint}</p>
    </article>
  );
}

export function Pill({ children, tone = 'plain' }: { children: ReactNode; tone?: 'plain' | 'green' | 'amber' | 'pink' | 'gold' | 'wine' }) {
  const tones = {
    plain: 'bg-[#f3efe8] text-[#5f5954]',
    green: 'bg-[#e5f6ec] text-[#1d7a43]',
    amber: 'bg-[#f8efd4] text-[#8a6412]',
    pink: 'bg-[#fde8ee] text-[#a33b55]',
    gold: 'bg-[#f4efd4] text-[#7a6a22]',
    wine: 'bg-[#f8e7ee] text-[#8d234c]',
  };
  return <span className={`inline-flex rounded-full px-2 py-0.5 text-[11px] font-medium ${tones[tone]}`}>{children}</span>;
}

export function SampleButton({ children, dark = false, onClick, disabled = false }: { children: ReactNode; dark?: boolean; onClick?: () => void; disabled?: boolean }) {
  return (
    <button
      type="button"
      disabled={disabled}
      onClick={onClick}
      className={`rounded-xl px-3.5 py-2 text-sm font-medium disabled:opacity-50 ${dark ? 'bg-[#1c1917] text-white' : 'border border-[#e6dfd4] bg-white text-[#1c1917]'}`}
    >
      {children}
    </button>
  );
}

export function WineButton({ children, onClick }: { children: ReactNode; onClick?: () => void }) {
  return <button type="button" onClick={onClick} className="rounded-xl bg-[#8d234c] px-3.5 py-2 text-sm font-medium text-white">{children}</button>;
}

export function Notice({ children }: { children: ReactNode }) {
  return <p role="status" className="text-sm text-[#8d234c]">{children}</p>;
}

export const fieldClass = 'h-10 w-full rounded-xl border border-[#e6dfd4] bg-white px-3 text-sm outline-none focus:ring-2 focus:ring-[#8d234c]/30';
