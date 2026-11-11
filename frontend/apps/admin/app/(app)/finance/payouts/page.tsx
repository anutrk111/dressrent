'use client';
import { listPayouts, reservePayout } from '@dressrent/api-client';
import type { PayoutItem } from '@dressrent/api-client';
import { Button, Card, CardContent, CardHeader, CardTitle, Column, DataTable, DateTimeText, FormField, IdChip, Input, MoneyText, PageHeader, StatusBadge, toast } from '@dressrent/ui';
import { useCallback, useEffect, useState } from 'react';
import { BFF } from '../../../../lib/session';

export default function Payouts() {
  const [rows, setRows] = useState<PayoutItem[] | null>(null);
  const [error, setError] = useState('');
  const [form, setForm] = useState({ settlement: '', amount: '', ref: '' });
  const [busy, setBusy] = useState(false);
  const load = useCallback(() => {
    setError('');
    void listPayouts(BFF, '').then((r) => setRows(r.payouts)).catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
  }, []);
  useEffect(() => load(), [load]);
  const cols: Column<PayoutItem>[] = [
    { key: 'ref', header: 'Business ref', cell: (r) => <span className="font-mono text-xs">{r.business_ref}</span> },
    { key: 'owner', header: 'Owner', cell: (r) => <IdChip value={r.owner_id} /> },
    { key: 'settle', header: 'Settlement', cell: (r) => r.settlement_id ? <IdChip value={r.settlement_id} /> : '—' },
    { key: 'amount', header: 'Amount', cell: (r) => <MoneyText paise={r.amount_paise} /> },
    { key: 'state', header: 'State', cell: (r) => <StatusBadge state={r.state} /> },
    { key: 'provider', header: 'Provider id', cell: (r) => r.provider_payout_id ?? '—' },
    { key: 'created', header: 'Created', cell: (r) => <DateTimeText iso={r.created_at} /> },
  ];
  return (
    <>
      <PageHeader title="Owner payouts" description="UPI payout queue — business_ref is the idempotency key; reuse it for retries." />
      {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
      <div className="grid gap-6 xl:grid-cols-[1fr_360px]">
        <DataTable columns={cols} rows={rows} loading={rows === null && !error} rowKey={(r) => r.id} empty={{ title: 'No payouts yet' }} />
        <Card><CardHeader><CardTitle>Reserve payout</CardTitle></CardHeader>
          <CardContent className="grid gap-4">
            <FormField label="Settlement id"><Input value={form.settlement} onChange={(e) => setForm({ ...form, settlement: e.target.value })} placeholder="uuid" /></FormField>
            <FormField label="Amount (paise)"><Input inputMode="numeric" value={form.amount} onChange={(e) => setForm({ ...form, amount: e.target.value })} /></FormField>
            <FormField label="Business reference" hint="Unique per intent — retry reuses the same ref"><Input value={form.ref} onChange={(e) => setForm({ ...form, ref: e.target.value })} placeholder="payout:…" /></FormField>
            <Button loading={busy} disabled={!form.settlement || !form.amount || !form.ref} onClick={() => {
              setBusy(true);
              void reservePayout(BFF, '', form.settlement, Number(form.amount), form.ref)
                .then((r) => { toast.success(`Payout ${r.payout_id} reserved`); setForm({ settlement: '', amount: '', ref: '' }); load(); })
                .catch((e) => toast.error(e instanceof Error ? e.message : 'FAILED'))
                .finally(() => setBusy(false));
            }}>Reserve payout</Button>
          </CardContent></Card>
      </div>
    </>
  );
}
