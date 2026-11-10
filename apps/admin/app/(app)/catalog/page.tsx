'use client';
import { decidePublication, getListingApplication, listAdminListings, listListingApplications, listUnits } from '@dressrent/api-client';
import type { AdminListing, ListingApplication, ListingApplicationDetail, Unit } from '@dressrent/api-client';
import { AlertDialogAction, AlertDialogCancel, AlertDialogContent, AlertDialogDescription, AlertDialogFooter, AlertDialogRoot, AlertDialogTitle, AlertDialogTrigger, Badge, Button, Column, DataTable, DateTimeText, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogRoot, DialogTitle, IdChip, MoneyText, PageHeader, StatusBadge, TabsContent, TabsList, TabsRoot, TabsTrigger, toast } from '@dressrent/ui';
import { useCallback, useEffect, useState } from 'react';
import { BFF } from '../../../lib/session';

export default function Catalog() {
  const [listings, setListings] = useState<AdminListing[] | null>(null);
  const [units, setUnits] = useState<Unit[] | null>(null);
  const [pending, setPending] = useState<ListingApplication[] | null>(null);
  const [error, setError] = useState('');
  const load = useCallback(() => {
    setError('');
    void Promise.all([listAdminListings(BFF, ''), listUnits(BFF, ''), listListingApplications(BFF, '', 'APPROVAL_PENDING')])
      .then(([l, u, a]) => { setListings(l.listings); setUnits(u.units); setPending(a.applications); })
      .catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
  }, []);
  useEffect(() => load(), [load]);
  const listCols: Column<AdminListing>[] = [
    { key: 'id', header: 'Listing', cell: (l) => <IdChip value={l.id} /> },
    { key: 'app', header: 'Application', cell: (l) => <IdChip value={l.application_id} /> },
    { key: 'state', header: 'State', cell: (l) => <StatusBadge state={l.publication_state} /> },
    { key: 'rent', header: 'Rent', cell: (l) => <MoneyText paise={l.rent_paise} /> },
    { key: 'deposit', header: 'Deposit', cell: (l) => <MoneyText paise={l.deposit_paise} /> },
    { key: 'share', header: 'Owner %', cell: (l) => l.owner_share_bps == null ? '—' : `${(l.owner_share_bps / 100).toFixed(0)}%` },
    { key: 'created', header: 'Published', cell: (l) => <DateTimeText iso={l.created_at} /> },
  ];
  const unitCols: Column<Unit>[] = [
    { key: 'serial', header: 'Serial', cell: (u) => <span className="font-mono text-xs font-medium">{u.serial}</span> },
    { key: 'variant', header: 'Variant', cell: (u) => <IdChip value={u.variant_id} /> },
    { key: 'custody', header: 'Custody', cell: (u) => <StatusBadge state={u.custody} /> },
    { key: 'readiness', header: 'Readiness', cell: (u) => <StatusBadge state={u.readiness} /> },
    { key: 'cond', header: 'Condition rev', cell: (u) => u.condition_revision },
    { key: 'created', header: 'Added', cell: (u) => <DateTimeText iso={u.created_at} /> },
  ];
  const [detail, setDetail] = useState<ListingApplicationDetail | null | 'loading'>(null);
  const openDetail = (app: string) => {
    setDetail('loading');
    void getListingApplication(BFF, '', app)
      .then((r) => setDetail(r.application))
      .catch((e) => { setDetail(null); toast.error(e instanceof Error ? e.message : 'FAILED'); });
  };
  const decide = (app: string, approve: boolean) =>
    void decidePublication(BFF, '', app, approve)
      .then(() => { toast.success('Decision recorded'); setDetail(null); load(); })
      .catch((e) => toast.error(e instanceof Error ? e.message : 'FAILED'));
  const pubCols: Column<ListingApplication>[] = [
    { key: 'id', header: 'Application', cell: (a) => <button className="text-primary underline-offset-2 hover:underline" onClick={() => openDetail(a.id)}><IdChip value={a.id} /></button> },
    { key: 'partner', header: 'Partner', cell: (a) => <IdChip value={a.partner_profile_id} /> },
    { key: 'state', header: 'State', cell: (a) => <StatusBadge state={a.state} /> },
    { key: 'created', header: 'Submitted', cell: (a) => <DateTimeText iso={a.created_at} /> },
    { key: 'act', header: 'Decision', cell: (a) => (
      <div className="flex gap-1">
        {([true, false] as const).map((approve) => (
          <AlertDialogRoot key={String(approve)}>
            <AlertDialogTrigger asChild><Button size="sm" variant={approve ? 'primary' : 'destructive'}>{approve ? 'Publish' : 'Reject'}</Button></AlertDialogTrigger>
            <AlertDialogContent>
              <AlertDialogTitle>{approve ? 'Publish listing?' : 'Reject publication?'}</AlertDialogTitle>
              <AlertDialogDescription>{approve ? 'Listing becomes visible in the public catalog with accepted terms.' : 'Application returns to the supplier; agreement terms stay immutable.'}</AlertDialogDescription>
              <AlertDialogFooter>
                <AlertDialogCancel />
                <AlertDialogAction destructive={!approve} onClick={() => decide(a.id, approve)}>Confirm</AlertDialogAction>
              </AlertDialogFooter>
            </AlertDialogContent>
          </AlertDialogRoot>
        ))}
      </div>
    ) },
  ];
  return (
    <>
      <PageHeader title="Catalog & inventory" description="Published listings, physical units and the publication queue." />
      {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
      <TabsRoot defaultValue="listings">
        <TabsList><TabsTrigger value="listings">Listings</TabsTrigger><TabsTrigger value="units">Units</TabsTrigger><TabsTrigger value="queue">Publication queue</TabsTrigger></TabsList>
        <TabsContent value="listings">
          <DataTable columns={listCols} rows={listings} loading={listings === null && !error} rowKey={(l) => l.id}
            empty={{ title: 'No listings', hint: 'Approved applications become listings.' }} />
        </TabsContent>
        <TabsContent value="units">
          <DataTable columns={unitCols} rows={units} loading={units === null && !error} rowKey={(u) => u.id}
            empty={{ title: 'No units', hint: 'Physical units are added after supplier intake.' }} />
        </TabsContent>
        <TabsContent value="queue">
          <DataTable columns={pubCols} rows={pending} loading={pending === null && !error} rowKey={(a) => a.id}
            empty={{ title: 'Nothing awaiting publication', hint: 'Applications pass compliance before reaching this queue.' }} />
        </TabsContent>
      </TabsRoot>
      <DialogRoot open={detail !== null} onOpenChange={(o) => !o && setDetail(null)}>
        <DialogContent>
          <DialogHeader><DialogTitle>Publication review</DialogTitle><DialogDescription>Application context before the publish decision.</DialogDescription></DialogHeader>
          {detail === 'loading' ? <p className="text-sm text-muted-foreground">Loading…</p> : detail ? (
            <div className="grid gap-3 text-sm">
              <div className="flex items-center gap-2"><Badge variant="outline">{detail.partner_type}</Badge><span className="font-medium">{detail.partner_display_name || '—'}</span><Badge variant="outline">{detail.category_name}</Badge></div>
              <div className="text-xs text-muted-foreground">State <StatusBadge state={detail.state} /> · rev {detail.revision} · submitted <DateTimeText iso={detail.created_at} /></div>
              <div><p className="mb-1 font-medium">Evidence media</p><div className="flex flex-wrap gap-1">{Array.isArray(detail.evidence) && detail.evidence.length > 0 ? (detail.evidence as string[]).map((m) => <IdChip key={m} value={m} />) : <span className="text-muted-foreground">None</span>}</div></div>
              {detail.valuations.length > 0 ? <div><p className="mb-1 font-medium">Valuations</p>{detail.valuations.map((v) => <p key={v.id} className="text-xs">v{v.version} — <MoneyText paise={v.valuation_paise} /> · <DateTimeText iso={v.created_at} /></p>)}</div> : null}
              {detail.offers.length > 0 ? <div><p className="mb-1 font-medium">Offers</p>{detail.offers.map((o) => <p key={o.id} className="text-xs">v{o.version} — <MoneyText paise={o.rent_paise} /> rent · <MoneyText paise={o.deposit_paise} /> dep · {(o.owner_share_bps / 100).toFixed(0)}% · <StatusBadge state={o.state} /></p>)}</div> : null}
            </div>
          ) : null}
          {detail && detail !== 'loading' && detail.state === 'APPROVAL_PENDING' ? (
            <DialogFooter>
              <Button variant="destructive" onClick={() => decide(detail.id, false)}>Reject</Button>
              <Button onClick={() => decide(detail.id, true)}>Publish</Button>
            </DialogFooter>
          ) : null}
        </DialogContent>
      </DialogRoot>
    </>
  );
}
