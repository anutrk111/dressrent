'use client';
import { createOffer, createValuation, decideEvidence, listAgreementVersions, listListingApplications, listOffers } from '@dressrent/api-client';
import type { AgreementVersion, ListingApplication, Offer } from '@dressrent/api-client';
import { Button, Column, DataTable, DateTimeText, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogRoot, DialogTitle, FormField, IdChip, Input, MoneyText, PageHeader, SelectContent, SelectItem, SelectRoot, SelectTrigger, SelectValue, StatusBadge, TabsContent, TabsList, TabsRoot, TabsTrigger, toast } from '@dressrent/ui';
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
  const [valuing, setValuing] = useState<ListingApplication | null>(null);
  const [valuationPaise, setValuationPaise] = useState('');
  const [valuationMedia, setValuationMedia] = useState('');
  const [offering, setOffering] = useState<ListingApplication | null>(null);
  const [agreements, setAgreements] = useState<AgreementVersion[] | null>(null);
  const [offer, setOffer] = useState({ rent: '', deposit: '', share: '50', late: '0', days: '30', agreement: '', ttl: '86400' });
  const load = useCallback(() => {
    setError('');
    void Promise.all([listListingApplications(BFF, ''), listOffers(BFF, ''), listAgreementVersions(BFF, '')])
      .then(([a, o, g]) => { setApps(a.applications); setOffers(o.offers); setAgreements(g.agreements.filter((x) => x.kind === 'SUPPLIER')); })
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
    { key: 'act2', header: 'Valuation / offer', cell: (a) => a.state === 'VALUATION_PENDING' ? (
      <div className="flex gap-1">
        <Button size="sm" onClick={() => { setValuing(a); setValuationPaise(''); setValuationMedia(''); }}>Record valuation</Button>
        <Button size="sm" variant="secondary" onClick={() => { setOffering(a); setOffer({ rent: '', deposit: '', share: '50', late: '0', days: '30', agreement: agreements?.[0]?.id ?? '', ttl: '86400' }); }}>Create offer</Button>
      </div>
    ) : a.state === 'OFFERED' ? (
      <Button size="sm" variant="secondary" onClick={() => { setOffering(a); setOffer({ rent: '', deposit: '', share: '50', late: '0', days: '30', agreement: agreements?.[0]?.id ?? '', ttl: '86400' }); }}>New offer version</Button>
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
      <DialogRoot open={valuing !== null} onOpenChange={(o) => !o && setValuing(null)}>
        {valuing ? (
          <DialogContent>
            <DialogHeader><DialogTitle>Record valuation</DialogTitle><DialogDescription>Valuation value in paise; evidence media ids are attached for audit.</DialogDescription></DialogHeader>
            <FormField label="Valuation (paise)"><Input inputMode="numeric" value={valuationPaise} onChange={(e) => setValuationPaise(e.target.value)} /></FormField>
            <FormField label="Media ids (comma-separated)"><Input value={valuationMedia} onChange={(e) => setValuationMedia(e.target.value)} placeholder="optional" /></FormField>
            <DialogFooter>
              <Button variant="secondary" onClick={() => setValuing(null)}>Cancel</Button>
              <Button loading={busy} disabled={!valuationPaise || Number(valuationPaise) < 0} onClick={() => {
                setBusy(true);
                void createValuation(BFF, '', valuing.id, { valuation_paise: Number(valuationPaise), media: valuationMedia.split(',').map((m) => m.trim()).filter(Boolean) })
                  .then(() => { toast.success('Valuation recorded'); setValuing(null); load(); })
                  .catch((e) => toast.error(e instanceof Error ? e.message : 'FAILED'))
                  .finally(() => setBusy(false));
              }}>Record</Button>
            </DialogFooter>
          </DialogContent>
        ) : null}
      </DialogRoot>
      <DialogRoot open={offering !== null} onOpenChange={(o) => !o && setOffering(null)}>
        {offering ? (
          <DialogContent>
            <DialogHeader><DialogTitle>Create offer</DialogTitle><DialogDescription>Terms are immutable once issued — the owner must accept before publication.</DialogDescription></DialogHeader>
            <div className="grid grid-cols-2 gap-3">
              <FormField label="Rent (paise)"><Input inputMode="numeric" value={offer.rent} onChange={(e) => setOffer({ ...offer, rent: e.target.value })} /></FormField>
              <FormField label="Deposit (paise)"><Input inputMode="numeric" value={offer.deposit} onChange={(e) => setOffer({ ...offer, deposit: e.target.value })} /></FormField>
              <FormField label="Owner share (%)"><Input inputMode="numeric" value={offer.share} onChange={(e) => setOffer({ ...offer, share: e.target.value })} /></FormField>
              <FormField label="Late fee/day (paise)"><Input inputMode="numeric" value={offer.late} onChange={(e) => setOffer({ ...offer, late: e.target.value })} /></FormField>
              <FormField label="Min commitment (days)"><Input inputMode="numeric" value={offer.days} onChange={(e) => setOffer({ ...offer, days: e.target.value })} /></FormField>
              <FormField label="Offer TTL (secs)"><Input inputMode="numeric" value={offer.ttl} onChange={(e) => setOffer({ ...offer, ttl: e.target.value })} /></FormField>
            </div>
            <FormField label="Agreement">
              <SelectRoot value={offer.agreement} onValueChange={(v) => setOffer({ ...offer, agreement: v })}>
                <SelectTrigger><SelectValue placeholder="Supplier agreement" /></SelectTrigger>
                <SelectContent>{(agreements ?? []).map((a) => <SelectItem key={a.id} value={a.id}>{a.version}</SelectItem>)}</SelectContent>
              </SelectRoot>
            </FormField>
            <DialogFooter>
              <Button variant="secondary" onClick={() => setOffering(null)}>Cancel</Button>
              <Button loading={busy} disabled={!offer.rent || !offer.deposit || !offer.agreement} onClick={() => {
                setBusy(true);
                void createOffer(BFF, '', offering.id, { rent_paise: Number(offer.rent), deposit_paise: Number(offer.deposit), owner_share_bps: Math.round(Number(offer.share) * 100), daily_late_paise: Number(offer.late), min_commitment_days: Number(offer.days), agreement_id: offer.agreement, ttl_secs: Number(offer.ttl) })
                  .then(() => { toast.success('Offer issued'); setOffering(null); load(); })
                  .catch((e) => toast.error(e instanceof Error ? e.message : 'FAILED'))
                  .finally(() => setBusy(false));
              }}>Issue offer</Button>
            </DialogFooter>
          </DialogContent>
        ) : null}
      </DialogRoot>
    </>
  );
}
