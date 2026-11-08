'use client';
import { decideEvidence, listListingApplications, listOffers } from '@dressrent/api-client';
import type { ListingApplication, Offer } from '@dressrent/api-client';
import { Button, Column, DataTable, DateTimeText, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogRoot, DialogTitle, FormField, IdChip, Input, MoneyText, PageHeader, StatusBadge, TabsContent, TabsList, TabsRoot, TabsTrigger, toast } from '@dressrent/ui';
import { useCallback, useEffect, useState } from 'react';
import { BFF } from '../../../lib/session';

const PIPELINE = ['SUBMITTED', 'NEEDS_INFORMATION', 'VALUATION_PENDING', 'OFFERED', 'OWNER_ACCEPTED', 'COMPLIANCE_PENDING', 'APPROVAL_PENDING', 'APPROVED'];

export default function Valuation() {
  const [apps, setApps] = useState<ListingApplication[] | null>(null);
  const [offers, setOffers] = useState<Offer[] | null>(null);
  const [error, setError] = useState('');
  const [deciding, setDeciding] = useState<{ app: ListingApplication; decision: string } | null>(null);
  const [reason, setReason] = useState('');
  const [busy, setBusy] = useState(false);
  const load = useCallback(() => {
    setError('');
    void Promise.all([listListingApplications(BFF, ''), listOffers(BFF, '')])
      .then(([a, o]) => { setApps(a.applications); setOffers(o.offers); })
      .catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
  }, []);
  useEffect(() => load(), [load]);
  const cols: Column<ListingApplication>[] = [
    { key: 'id', header: 'Application', cell: (a) => <IdChip value={a.id} /> },
    { key: 'partner', header: 'Partner', cell: (a) => <IdChip value={a.partner_profile_id} /> },
    { key: 'state', header: 'State', cell: (a) => <StatusBadge state={a.state} /> },
    { key: 'evidence', header: 'Evidence', cell: (a) => `${a.evidence_count} item${a.evidence_count === 1 ? '' : 's'}` },
    { key: 'rev', header: 'Rev', cell: (a) => a.revision },
    { key: 'created', header: 'Submitted', cell: (a) => <DateTimeText iso={a.created_at} /> },
    { key: 'act', header: 'Evidence review', cell: (a) => a.state === 'SUBMITTED' || a.state === 'NEEDS_INFORMATION' ? (
      <div className="flex gap-1">
        <Button size="sm" variant="secondary" onClick={() => { setDeciding({ app: a, decision: 'APPROVED' }); setReason(''); }}>Approve</Button>
        <Button size="sm" variant="secondary" onClick={() => { setDeciding({ app: a, decision: 'NEEDS_INFORMATION' }); setReason(''); }}>Request info</Button>
        <Button size="sm" variant="destructive" onClick={() => { setDeciding({ app: a, decision: 'REJECTED' }); setReason(''); }}>Reject</Button>
      </div>
    ) : null },
  ];
  const offerCols: Column<Offer>[] = [
    { key: 'app', header: 'Application', cell: (o) => <IdChip value={o.application_id} /> },
    { key: 'ver', header: 'v', cell: (o) => o.version },
    { key: 'rent', header: 'Rent', cell: (o) => <MoneyText paise={o.rent_paise} /> },
    { key: 'deposit', header: 'Deposit', cell: (o) => <MoneyText paise={o.deposit_paise} /> },
    { key: 'share', header: 'Owner share', cell: (o) => `${(o.owner_share_bps / 100).toFixed(0)}%` },
    { key: 'late', header: 'Late/day', cell: (o) => <MoneyText paise={o.daily_late_paise} /> },
    { key: 'min', header: 'Min days', cell: (o) => o.min_commitment_days },
    { key: 'state', header: 'State', cell: (o) => <StatusBadge state={o.state} /> },
    { key: 'expires', header: 'Expires', cell: (o) => <DateTimeText iso={o.expires_at} /> },
  ];
  return (
    <>
      <PageHeader title="Valuation desk" description="Listing applications pipeline — evidence review, valuation and offers." />
      {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
      <TabsRoot defaultValue="pipeline">
        <TabsList><TabsTrigger value="pipeline">Pipeline</TabsTrigger><TabsTrigger value="offers">Offers</TabsTrigger></TabsList>
        <TabsContent value="pipeline">
          <DataTable columns={cols} rows={apps} loading={apps === null && !error} rowKey={(a) => a.id}
            empty={{ title: 'No applications in pipeline', hint: PIPELINE.join(' → ') }} />
        </TabsContent>
        <TabsContent value="offers">
          <DataTable columns={offerCols} rows={offers} loading={offers === null && !error} rowKey={(o) => o.id}
            empty={{ title: 'No offers yet', hint: 'Offers are created after evidence + valuation approval.' }} />
        </TabsContent>
      </TabsRoot>
      <DialogRoot open={deciding !== null} onOpenChange={(o) => !o && setDeciding(null)}>
        {deciding ? (
          <DialogContent>
            <DialogHeader>
              <DialogTitle>
                {deciding.decision === 'APPROVED' ? 'Approve evidence?' : deciding.decision === 'NEEDS_INFORMATION' ? 'Request more information?' : 'Reject application?'}
              </DialogTitle>
              <DialogDescription>
                {deciding.decision === 'APPROVED' ? 'Application moves to valuation.' : deciding.decision === 'NEEDS_INFORMATION' ? 'Supplier must add the requested evidence.' : 'Supplier can resubmit a new revision.'}
              </DialogDescription>
            </DialogHeader>
            {deciding.decision !== 'APPROVED' ? (
              <FormField label={deciding.decision === 'REJECTED' ? 'Rejection reason' : 'What is needed'}>
                <Input value={reason} onChange={(e) => setReason(e.target.value)} />
              </FormField>
            ) : null}
            <DialogFooter>
              <Button variant="secondary" onClick={() => setDeciding(null)}>Cancel</Button>
              <Button variant={deciding.decision === 'REJECTED' ? 'destructive' : 'primary'} loading={busy} disabled={deciding.decision !== 'APPROVED' && !reason.trim()} onClick={() => {
                setBusy(true);
                void decideEvidence(BFF, '', deciding.app.id, deciding.decision, reason || undefined)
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
