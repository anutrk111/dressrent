'use client';
import { cn } from '@dressrent/ui';
import { Lock } from 'lucide-react';
import { paise } from '../../lib/session';

const inr = new Intl.NumberFormat('en-IN', { style: 'currency', currency: 'INR', maximumFractionDigits: 0 });

export function fmtPaise(v: number | null | undefined): string {
  return v == null ? '—' : inr.format(v / 100);
}
export function pct(v: number | null | undefined): string {
  return v == null ? '—' : `${(v * 100).toFixed(1)}%`;
}

export function Kpi({
  label,
  value,
  current,
  previous,
  hint,
  locked,
}: {
  label: string;
  /** Formatted display value (or pass `current` with default INR fmt). */
  value?: string;
  current?: number | null;
  previous?: number | null;
  hint?: string;
  locked?: boolean;
}) {
  const display = locked ? null : (value ?? fmtPaise(current));
  const delta =
    !locked && current != null && previous != null && previous !== 0
      ? (current - previous) / previous
      : null;
  return (
    <div className="rounded-lg border border-border bg-card p-4">
      <p className="flex items-center gap-1 text-xs text-muted-foreground">
        {label}
        {hint ? <span title={hint} className="cursor-help text-muted-foreground/70">?</span> : null}
      </p>
      {locked ? (
        <p className="mt-1 flex items-center gap-1 text-sm text-muted-foreground">
          <Lock className="size-3.5" /> Requires finance access
        </p>
      ) : (
        <>
          <p className="mt-1 text-xl font-semibold tabular-nums">{display}</p>
          {delta !== null ? (
            <span className={cn('mt-1 inline-block rounded px-1.5 py-0.5 text-xs font-medium',
              delta >= 0 ? 'bg-success/10 text-success' : 'bg-destructive/10 text-destructive')}>
              {delta >= 0 ? '▲' : '▼'} {Math.abs(delta * 100).toFixed(1)}% vs previous
            </span>
          ) : previous === 0 && current != null && current !== 0 ? (
            <span className="mt-1 inline-block text-xs text-muted-foreground">new vs previous</span>
          ) : null}
        </>
      )}
    </div>
  );
}

export { paise };
