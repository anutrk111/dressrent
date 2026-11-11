'use client';
import {
  Bar,
  BarChart,
  CartesianGrid,
  Legend,
  Line,
  LineChart,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from 'recharts';

const P = 'var(--primary)';
const S = 'var(--success)';
const W = 'var(--warning)';
const GRID = 'var(--border)';
const TICK = { fontSize: 11, fill: 'var(--muted-foreground)' };
const INR = (v: number) => `₹${(v / 100).toLocaleString('en-IN', { maximumFractionDigits: 0 })}`;

export function TrendChart({
  data,
  lines,
  money,
  height = 240,
}: {
  data: Record<string, unknown>[];
  lines: { key: string; label: string; color?: string; dashed?: boolean; axis?: 'left' | 'right' }[];
  money?: boolean;
  height?: number;
}) {
  const hasRight = lines.some((l) => l.axis === 'right');
  return (
    <ResponsiveContainer width="100%" height={height}>
      <LineChart data={data} margin={{ top: 8, right: 8, bottom: 0, left: 8 }}>
        <title>Trend over the selected window</title>
        <CartesianGrid stroke={GRID} strokeDasharray="3 3" vertical={false} />
        <XAxis dataKey="bucket" tick={TICK} tickLine={false} />
        <YAxis yAxisId="left" tick={TICK} tickLine={false} axisLine={false}
          tickFormatter={money ? INR : undefined} allowDecimals={false} width={64} />
        {hasRight ? (
          <YAxis yAxisId="right" orientation="right" tick={TICK} tickLine={false} axisLine={false} tickFormatter={INR} width={64} />
        ) : null}
        <Tooltip formatter={(v) => (money ? INR(Number(v)) : Number(v))} />
        <Legend />
        {lines.map((l) => (
          <Line
            key={l.key}
            type="monotone"
            dataKey={l.key}
            name={l.label}
            stroke={l.color ?? P}
            strokeWidth={2}
            yAxisId={l.axis === 'right' ? 'right' : 'left'}
            strokeDasharray={l.dashed ? '6 4' : undefined}
            dot={false}
            isAnimationActive={false}
          />
        ))}
      </LineChart>
    </ResponsiveContainer>
  );
}

export function StackedBars({
  data,
  a,
  b,
  height = 240,
}: {
  data: Record<string, unknown>[];
  a: { key: string; label: string };
  b: { key: string; label: string };
  height?: number;
}) {
  return (
    <ResponsiveContainer width="100%" height={height}>
      <BarChart data={data} margin={{ top: 8, right: 8, bottom: 0, left: 8 }}>
        <title>{a.label} vs {b.label}</title>
        <CartesianGrid stroke={GRID} strokeDasharray="3 3" vertical={false} />
        <XAxis dataKey="bucket" tick={TICK} tickLine={false} />
        <YAxis tick={TICK} tickLine={false} axisLine={false} tickFormatter={INR} width={64} />
        <Tooltip formatter={(v) => INR(Number(v))} />
        <Legend />
        <Bar dataKey={a.key} name={a.label} stackId="s" fill={P} isAnimationActive={false} />
        <Bar dataKey={b.key} name={b.label} stackId="s" fill={W} isAnimationActive={false} />
      </BarChart>
    </ResponsiveContainer>
  );
}

export function MixBar({ data, height = 200 }: { data: { key: string; count: number }[]; height?: number }) {
  return (
    <ResponsiveContainer width="100%" height={height}>
      <BarChart data={data} layout="vertical" margin={{ top: 4, right: 12, bottom: 0, left: 8 }}>
        <title>Mix</title>
        <XAxis type="number" tick={TICK} tickLine={false} axisLine={false} allowDecimals={false} />
        <YAxis type="category" dataKey="key" tick={TICK} tickLine={false} axisLine={false} width={140} />
        <Tooltip />
        <Bar dataKey="count" fill={P} isAnimationActive={false} radius={[0, 3, 3, 0]} />
      </BarChart>
    </ResponsiveContainer>
  );
}

export function FunnelChart({ stages }: { stages: { label: string; count: number }[] }) {
  const first = stages[0]?.count || 1;
  const data = stages.map((s, i) => ({
    ...s,
    conv: i === 0 ? 100 : Math.round((s.count / first) * 100),
  }));
  return (
    <ResponsiveContainer width="100%" height={data.length * 56 + 24}>
      <BarChart data={data} layout="vertical" margin={{ top: 4, right: 48, bottom: 0, left: 8 }}>
        <title>Funnel</title>
        <XAxis type="number" hide />
        <YAxis type="category" dataKey="label" tick={TICK} tickLine={false} axisLine={false} width={150} />
        <Tooltip formatter={(v, _n, item) => [`${v} (${(item as { payload?: { conv?: number } })?.payload?.conv ?? ''}%)`, 'count']} />
        <Bar dataKey="count" fill={S} isAnimationActive={false} radius={[0, 4, 4, 0]}
          label={{ position: 'right', fill: 'var(--muted-foreground)', fontSize: 11 }} />
      </BarChart>
    </ResponsiveContainer>
  );
}
