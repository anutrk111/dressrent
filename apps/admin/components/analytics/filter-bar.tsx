'use client';
import { listCities } from '@dressrent/api-client';
import type { AdminCity, AnalyticsQuery } from '@dressrent/api-client';
import {
  Button,
  Input,
  SelectContent,
  SelectItem,
  SelectRoot,
  SelectTrigger,
  SelectValue,
  SelectViewport,
  SwitchRoot,
} from '@dressrent/ui';
import { Download } from 'lucide-react';
import { usePathname, useRouter, useSearchParams } from 'next/navigation';
import { useEffect, useMemo, useState } from 'react';
import { downloadCsv } from '../../lib/csv';
import { BFF } from '../../lib/session';

const IST = 'Asia/Kolkata';
function istDay(d = new Date()): string {
  return d.toLocaleDateString('en-CA', { timeZone: IST });
}
function shift(day: string, days: number): string {
  const t = new Date(`${day}T00:00:00+05:30`);
  t.setUTCDate(t.getUTCDate() + days);
  return t.toLocaleDateString('en-CA', { timeZone: IST });
}
const PRESETS = [
  { key: '1', label: 'Today', days: 1 },
  { key: '7', label: '7D', days: 7 },
  { key: '30', label: '30D', days: 30 },
  { key: '90', label: '90D', days: 90 },
];

export function useAnalyticsQuery(): AnalyticsQuery & { page: string } {
  const p = useSearchParams();
  const today = istDay();
  const from = p.get('from') ?? shift(today, -29);
  const to = p.get('to') ?? today;
  return useMemo(() => ({
    from,
    to,
    city: p.get('city') ?? undefined,
    compare: p.get('compare') === '1',
    page: p.toString(),
  }), [from, to, p]);
}

export function FilterBar({
  exportName,
  rows,
  columns,
}: {
  exportName: string;
  rows?: Record<string, unknown>[];
  columns?: { key: string; label: string }[];
}) {
  const router = useRouter();
  const pathname = usePathname();
  const q = useAnalyticsQuery();
  const [cities, setCities] = useState<AdminCity[]>([]);
  useEffect(() => {
    void listCities(BFF, '').then((r) => setCities(r.cities)).catch(() => {});
  }, []);

  const set = (patch: Record<string, string | null>) => {
    const p = new URLSearchParams(q.page);
    for (const [k, v] of Object.entries(patch)) {
      if (v === null) p.delete(k);
      else p.set(k, v);
    }
    router.replace(`${pathname}?${p.toString()}`);
  };
  const preset = (days: number) => {
    const to = istDay();
    set({ from: shift(to, -(days - 1)), to });
  };
  const custom = (q.page.includes('from=') || q.page.includes('to=')) &&
    !PRESETS.some((pr) => pr.key === q.page.split('preset=')[1]);
  void custom;

  return (
    <div className="mb-4 flex flex-wrap items-end gap-3 rounded-lg border border-border bg-card p-3">
      <div className="flex gap-1">
        {PRESETS.map((p) => {
          const to = istDay();
          const active = q.from === shift(to, -(p.days - 1)) && q.to === to;
          return (
            <Button key={p.key} size="sm" variant={active ? 'primary' : 'secondary'} onClick={() => preset(p.days)}>
              {p.label}
            </Button>
          );
        })}
      </div>
      <div className="flex items-end gap-1">
        <div>
          <span className="mb-1 block text-xs text-muted-foreground">From (IST)</span>
          <Input type="date" value={q.from} onChange={(e) => set({ from: e.target.value })} className="w-36" />
        </div>
        <div>
          <span className="mb-1 block text-xs text-muted-foreground">To (IST)</span>
          <Input type="date" value={q.to} onChange={(e) => set({ to: e.target.value })} className="w-36" />
        </div>
      </div>
      <div>
        <span className="mb-1 block text-xs text-muted-foreground">City</span>
        <SelectRoot value={q.city ?? 'all'} onValueChange={(v) => set({ city: v === 'all' ? null : v })}>
          <SelectTrigger className="w-40"><SelectValue /></SelectTrigger>
          <SelectContent><SelectViewport>
            <SelectItem value="all">All cities</SelectItem>
            <SelectItem value="unassigned">Unassigned</SelectItem>
            {cities.map((c) => <SelectItem key={c.id} value={c.id}>{c.name}</SelectItem>)}
          </SelectViewport></SelectContent>
        </SelectRoot>
      </div>
      <div className="flex items-center gap-2 pb-2 text-sm">
        <SwitchRoot checked={q.compare} onCheckedChange={(v) => set({ compare: v ? '1' : null })} />
        Compare previous
      </div>
      {rows && columns ? (
        <Button
          size="sm"
          variant="secondary"
          className="ml-auto"
          onClick={() => downloadCsv(`outfix-${exportName}-${q.from}_${q.to}.csv`, rows, columns)}
        >
          <Download className="size-4" /> Export CSV
        </Button>
      ) : null}
    </div>
  );
}
