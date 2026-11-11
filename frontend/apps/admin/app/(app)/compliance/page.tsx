'use client';
import { decidePartnerApplication, listPartnerApplications } from '@dressrent/api-client';
import type { PartnerApplication } from '@dressrent/api-client';
import { Button, Column, DataTable, DateTimeText, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogRoot, DialogTitle, FormField, IdChip, Input, PageHeader, StatusBadge, toast } from '@dressrent/ui';
import { useCallback, useEffect, useState } from 'react';
import { BFF } from '../../../lib/session';

const DECISIONS = [
  { key: 'APPROVED', label: 'Approve', destructive: false },
  { key: 'NEEDS_INFORMATION', label: 'Request info', destructive: false },
  { key: 'REJECTED', label: 'Reject', destructive: true },
] as const;

export default function Compliance() {
  const [rows, setRows] = useState<PartnerApplication[] | null>(null);
  const [error, setError] = useState('');
  const [deciding, setDeciding] = useState<{ app: PartnerApplication; decision: string } | null>(null);
  const [reason, setReason] = useState('');
  const [busy, setBusy] = useState(false);
  const load = useCallback(() => {
    setError('');
    void listPartnerApplications(BFF, '').then((r) => setRows(r.applications)).catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
  }, []);
  useEffect(() => load(), [load]);
  const decide = (d: string) => DECISIONS.find((x) => x.key === d)!;
  const needsReason = deciding ? deciding.decision !== 'APPROVED' : false;
  const cols: Column<PartnerApplication>[] = [
    { key: 'kind', header: 'Type', cell: (a) => <span className="font-medium">{a.kind}</span> },
    { key: 'name', header: 'Boutique', cell: (a) => a.boutique_name ?? '—' },
    { key: 'applicant', header: 'Applicant', cell: (a) => <IdChip value={a.applicant_user_id} /> },
    { key: 'rev', header: 'Rev', cell: (a) => a.revision },
    { key: 'state', header: 'State', cell: (a) => <StatusBadge state={a.state} /> },
    { key: 'created', header: 'Submitted', cell: (a) => <DateTimeText iso={a.created_at} /> },
    { key: 'act', header: 'Review', cell: (a) => a.state === 'SUBMITTED' || a.state === 'NEEDS_INFORMATION' ? (
      <div className="flex gap-1">{DECISIONS.map((d) => (
        <Button key={d.key} size="sm" variant={d.destructive ? 'destructive' : 'secondary'} onClick={() => { setDeciding({ app: a, decision: d.key }); setReason(''); }}>{d.label}</Button>
      ))}</div>
    ) : <span className="text-xs text-muted-foreground">{a.decision_reason ?? 'decided'}</span> },
  ];
  return (
    <>
      <PageHeader title="Partner compliance" description="Owner & boutique applications — decisions are audited and recorded with reason." />
      {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
      <DataTable columns={cols} rows={rows} loading={rows === null && !error} rowKey={(a) => a.id}
        empty={{ title: 'No applications', hint: 'New owner/boutique applications appear here.' }} />
      <DialogRoot open={deciding !== null} onOpenChange={(o) => !o && setDeciding(null)}>
        {deciding ? (
          <DialogContent>
            <DialogHeader>
              <DialogTitle>{decide(deciding.decision).label} {deciding.app.kind.toLowerCase()} application?</DialogTitle>
              <DialogDescription>
                {deciding.decision === 'APPROVED' ? 'Creates the partner profile and grants supplier capabilities.'
                  : deciding.decision === 'NEEDS_INFORMATION' ? 'Applicant must submit additional documents (reason is shown to them).'
                  : 'Permanently rejects this application revision.'}
              </DialogDescription>
            </DialogHeader>
            {needsReason ? (
              <FormField label={deciding.decision === 'REJECTED' ? 'Rejection reason (required)' : 'What information is needed'}>
                <Input value={reason} onChange={(e) => setReason(e.target.value)} />
              </FormField>
            ) : null}
            <DialogFooter>
              <Button variant="secondary" onClick={() => setDeciding(null)}>Cancel</Button>
              <Button variant={decide(deciding.decision).destructive ? 'destructive' : 'primary'} loading={busy} disabled={needsReason && !reason.trim()} onClick={() => {
                setBusy(true);
                void decidePartnerApplication(BFF, '', deciding.app.id, deciding.decision, reason || undefined)
                  .then(() => { toast.success('Decision recorded'); setDeciding(null); load(); })
                  .catch((e) => toast.error(e instanceof Error ? e.message : 'FAILED'))
                  .finally(() => setBusy(false));
              }}>Confirm</Button>
            </DialogFooter>
          </DialogContent>
        ) : null}
      </DialogRoot>
    </>
  );
}
