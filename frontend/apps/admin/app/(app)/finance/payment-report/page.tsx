'use client';
import { getPaymentReport } from '@dressrent/api-client';
import type { PaymentReportRow } from '@dressrent/api-client';
import { Button, Column, DataTable, DateTimeText, IdChip, Input, PageHeader, SelectContent, SelectItem, SelectRoot, SelectTrigger, SelectValue, StatusBadge } from '@dressrent/ui';
import { useCallback, useEffect, useState } from 'react';
import { BFF } from '../../../../lib/session';

const STATES = ['CREATED', 'CAPTURED', 'REFUND_PENDING', 'REFUNDED', 'FAILED'];
const inr = (p: number) => `₹${(p / 100).toLocaleString('en-IN')}`;

export default function PaymentReport() {
  const [rows, setRows] = useState<PaymentReportRow[] | null>(null);
  const [error, setError] = useState('');
  const [f, setF] = useState({ from: '', to: '', state: '', order: '' });
  const filters = useCallback(() => ({
    ...(f.from ? { from: f.from } : {}),
    // Inclusive To date: send YYYY-MM-DD; API treats bare date as through end of day (UTC).
    ...(f.to ? { to: f.to } : {}),
    ...(f.state ? { state: f.state } : {}),
    ...(f.order ? { order: f.order } : {}),
  }), [f]);
  const load = useCallback(() => {
    setError(''); setRows(null);
    void getPaymentReport(BFF, '', { ...filters(), limit: 2000 })
      .then((r) => setRows(r.payments)).catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
  }, [filters]);
  // Server-side CSV export — browser downloads directly; memory stays
  // bounded (no full result set held as JS objects). The endpoint pages
  // through all matching rows and marks explicit truncation if capped.
  const exportUrl = () => {
    const q = new URLSearchParams();
    const fl = filters();
    if (fl.from) q.set('from', fl.from);
    if (fl.to) q.set('to', fl.to);
    if (fl.state) q.set('state', fl.state);
    if (fl.order) q.set('order', fl.order);
    const qs = q.toString();
    return `${BFF}/api/v1/admin/payment-report/export${qs ? `?${qs}` : ''}`;
  };
  useEffect(() => { load(); }, [load]);
  const cols: Column<PaymentReportRow>[] = [
    { key: 'ref', header: 'Payment', cell: (r) => <span className="font-mono text-xs">{r.id.slice(0, 8)}…</span> },
    { key: 'order', header: 'Order', cell: (r) => r.order_ref ? <span className="font-mono text-xs">{r.order_ref}</span> : '—' },
    { key: 'customer', header: 'Customer', cell: (r) => r.customer_mobile_masked ?? <IdChip value={r.user_id} /> },
    { key: 'amount', header: 'Amount', cell: (r) => inr(r.amount_paise) },
    { key: 'state', header: 'State', cell: (r) => <StatusBadge state={r.state} /> },
    { key: 'provider', header: 'Provider', cell: (r) => r.provider ?? 'internal' },
    { key: 'verified', header: 'Verified', cell: (r) => r.verified_by ?? '—' },
    { key: 'created', header: 'Created', cell: (r) => <DateTimeText iso={r.created_at} /> },
    { key: 'captured', header: 'Captured', cell: (r) => <DateTimeText iso={r.captured_at} /> },
  ];
  return (
    <>
      <PageHeader title="Payment report" description="Transaction-level payments — masked PII, provider name only. Export covers all filtered rows." />
      <div className="mb-4 flex flex-wrap items-end gap-3">
        <div className="grid gap-1 text-xs">From<Input aria-label="From date" type="date" value={f.from} onChange={(e) => setF({ ...f, from: e.target.value })} /></div>
        <div className="grid gap-1 text-xs">To<Input aria-label="To date" type="date" value={f.to} onChange={(e) => setF({ ...f, to: e.target.value })} /></div>
        <div className="grid gap-1 text-xs">State
          <SelectRoot value={f.state} onValueChange={(v) => setF({ ...f, state: v })}>
            <SelectTrigger aria-label="Payment state" className="w-40"><SelectValue placeholder="All" /></SelectTrigger>
            <SelectContent>{STATES.map((s) => <SelectItem key={s} value={s}>{s}</SelectItem>)}</SelectContent>
          </SelectRoot>
        </div>
        <div className="grid gap-1 text-xs">Order ref<Input aria-label="Order ref contains" value={f.order} onChange={(e) => setF({ ...f, order: e.target.value })} placeholder="contains…" /></div>
        <Button size="sm" variant="outline" onClick={load}>Apply</Button>
        <Button size="sm" variant="outline" disabled={!rows?.length}
          onClick={() => { const a = document.createElement('a'); a.href = exportUrl(); a.download = 'payment-report.csv'; document.body.appendChild(a); a.click(); a.remove(); }}>Export CSV</Button>
      </div>
      {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
      <DataTable columns={cols} rows={rows} loading={rows === null && !error} rowKey={(r) => r.id}
        empty={{ title: 'No payments match', hint: 'Adjust filters or check the date range.' }} />
    </>
  );
}
