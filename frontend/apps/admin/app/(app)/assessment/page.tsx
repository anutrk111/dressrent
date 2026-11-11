'use client';
import { listInspections, recordInspection } from '@dressrent/api-client';
import type { Inspection } from '@dressrent/api-client';
import { Button, Card, CardContent, CardDescription, CardHeader, CardTitle, Column, DataTable, DateTimeText, FormField, IdChip, Input, MoneyText, PageHeader, SelectContent, SelectItem, SelectRoot, SelectTrigger, SelectValue, StatusBadge, TabsContent, TabsList, TabsRoot, TabsTrigger, toast } from '@dressrent/ui';
import { useCallback, useEffect, useState } from 'react';
import { BFF } from '../../../lib/session';

const OUTCOMES = ['CLEAN', 'DAMAGED', 'MISSING_PART', 'NOT_RETURNED'] as const;
const COMPONENTS = ['LATE_FEE', 'REPAIR', 'CLEANING', 'NON_RETURN'] as const;

export default function Assessment() {
  const [rows, setRows] = useState<Inspection[] | null>(null);
  const [error, setError] = useState('');
  const [itemId, setItemId] = useState('');
  const [outcome, setOutcome] = useState<string>('CLEAN');
  const [deductions, setDeductions] = useState([{ component: 'REPAIR', paise: '' }]);
  const [busy, setBusy] = useState(false);
  const load = useCallback(() => {
    setError('');
    void listInspections(BFF, '').then((r) => setRows(r.inspections)).catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
  }, []);
  useEffect(() => load(), [load]);
  const cols: Column<Inspection>[] = [
    { key: 'id', header: 'Inspection', cell: (i) => <IdChip value={i.id} /> },
    { key: 'item', header: 'Order item', cell: (i) => <IdChip value={i.order_item_id} /> },
    { key: 'outcome', header: 'Outcome', cell: (i) => <StatusBadge state={i.outcome === 'CLEAN' ? 'APPROVED' : i.outcome === 'NOT_RETURNED' ? 'FAILED' : 'PENDING'} /> },
    { key: 'deduct', header: 'Deductions', cell: (i) => i.deduction_count > 0 ? <span>{i.deduction_count} × <MoneyText paise={i.deduction_paise} /></span> : '—' },
    { key: 'evidence', header: 'Evidence', cell: (i) => i.evidence_count },
    { key: 'inspector', header: 'Inspector', cell: (i) => <IdChip value={i.inspector_id} /> },
    { key: 'created', header: 'Recorded', cell: (i) => <DateTimeText iso={i.created_at} /> },
  ];
  return (
    <>
      <PageHeader title="Assessment" description="Return inspections and deposit deductions — capped at funded deposit server-side (BR-51)." />
      {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
      <TabsRoot defaultValue="inspections">
        <TabsList><TabsTrigger value="inspections">Inspections</TabsTrigger><TabsTrigger value="record">Record inspection</TabsTrigger></TabsList>
        <TabsContent value="inspections">
          <DataTable columns={cols} rows={rows} loading={rows === null && !error} rowKey={(i) => i.id}
            empty={{ title: 'No inspections yet', hint: 'Returns are inspected on pickup/return tasks.' }} />
        </TabsContent>
        <TabsContent value="record">
          <Card className="max-w-lg"><CardHeader><CardTitle>Record inspection</CardTitle><CardDescription>Outcome + deductions are validated and capped server-side.</CardDescription></CardHeader>
            <CardContent className="grid gap-4">
              <FormField label="Order item id"><Input value={itemId} onChange={(e) => setItemId(e.target.value)} placeholder="uuid" /></FormField>
              <FormField label="Outcome">
                <SelectRoot value={outcome} onValueChange={setOutcome}>
                  <SelectTrigger><SelectValue /></SelectTrigger>
                  <SelectContent>{OUTCOMES.map((o) => <SelectItem key={o} value={o}>{o.replaceAll('_', ' ')}</SelectItem>)}</SelectContent>
                </SelectRoot>
              </FormField>
              {outcome !== 'CLEAN' ? deductions.map((d, ix) => (
                <div key={ix} className="grid grid-cols-[1fr_120px_36px] items-end gap-2">
                  <FormField label={ix === 0 ? 'Deduction component' : ''}>
                    <SelectRoot value={d.component} onValueChange={(v) => setDeductions(deductions.map((x, i) => i === ix ? { ...x, component: v } : x))}>
                      <SelectTrigger><SelectValue /></SelectTrigger>
                      <SelectContent>{COMPONENTS.map((c) => <SelectItem key={c} value={c}>{c.replaceAll('_', ' ')}</SelectItem>)}</SelectContent>
                    </SelectRoot>
                  </FormField>
                  <FormField label={ix === 0 ? 'Paise' : ''}>
                    <Input inputMode="numeric" value={d.paise} onChange={(e) => setDeductions(deductions.map((x, i) => i === ix ? { ...x, paise: e.target.value } : x))} />
                  </FormField>
                  <Button variant="ghost" size="icon" aria-label="Remove" onClick={() => setDeductions(deductions.filter((_, i) => i !== ix))}>×</Button>
                </div>
              )) : null}
              {outcome !== 'CLEAN' ? (
                <Button variant="ghost" size="sm" onClick={() => setDeductions([...deductions, { component: 'REPAIR', paise: '' }])}>+ Add deduction</Button>
              ) : null}
              <Button loading={busy} disabled={!itemId} onClick={() => {
                setBusy(true);
                void recordInspection(BFF, '', itemId, {
                  outcome,
                  deductions: outcome === 'CLEAN' ? [] : deductions.filter((d) => d.paise).map((d) => ({ component: d.component, paise: Number(d.paise) })),
                }).then(() => { toast.success('Inspection recorded'); setItemId(''); setOutcome('CLEAN'); setDeductions([{ component: 'REPAIR', paise: '' }]); load(); })
                  .catch((e) => toast.error(e instanceof Error ? e.message : 'FAILED'))
                  .finally(() => setBusy(false));
              }}>Record</Button>
            </CardContent></Card>
        </TabsContent>
      </TabsRoot>
    </>
  );
}
