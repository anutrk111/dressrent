'use client';
import { createUnit, createUnitBlock, createVariant, decidePublication, getAdminListing, getListingApplication, getUnit, listAdminListings, listListingApplications, listUnits, listVariants, updateListingState, updateUnit } from '@dressrent/api-client';
import type { AdminListing, AdminListingDetail, ListingApplication, ListingApplicationDetail, Unit, UnitDetail, Variant } from '@dressrent/api-client';
import { AlertDialogAction, AlertDialogCancel, AlertDialogContent, AlertDialogDescription, AlertDialogFooter, AlertDialogRoot, AlertDialogTitle, AlertDialogTrigger, Badge, Button, Column, DataTable, DateTimeText, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogRoot, DialogTitle, FormField, IdChip, Input, MoneyText, PageHeader, SelectContent, SelectItem, SelectRoot, SelectViewport, SelectTrigger, SelectValue, StatusBadge, TabsContent, TabsList, TabsRoot, TabsTrigger, toast } from '@dressrent/ui';
import { useCallback, useEffect, useState } from 'react';
import { BFF } from '../../../lib/session';

export default function Catalog() {
  const [listings, setListings] = useState<AdminListing[] | null>(null);
  const [units, setUnits] = useState<Unit[] | null>(null);
  const [variants, setVariants] = useState<Variant[]>([]);
  const [pending, setPending] = useState<ListingApplication[] | null>(null);
  const [error, setError] = useState('');
  const load = useCallback(() => {
    setError('');
    void Promise.all([listAdminListings(BFF, ''), listUnits(BFF, ''), listListingApplications(BFF, '', 'APPROVAL_PENDING'), listVariants(BFF, '')])
      .then(([l, u, a, v]) => { setListings(l.listings); setUnits(u.units); setPending(a.applications); setVariants(v.variants); })
      .catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
  }, []);
  useEffect(() => load(), [load]);
  const [listingDetail, setListingDetail] = useState<AdminListingDetail | null | 'loading'>(null);
  const openListing = (id: string) => {
    setListingDetail('loading');
    void getAdminListing(BFF, '', id)
      .then((r) => setListingDetail(r.listing))
      .catch((e) => { setListingDetail(null); toast.error(e instanceof Error ? e.message : 'FAILED'); });
  };
  const listCols: Column<AdminListing>[] = [
    { key: 'id', header: 'Listing', cell: (l) => <button className="text-primary underline-offset-2 hover:underline" onClick={() => openListing(l.id)}><IdChip value={l.id} /></button> },
    { key: 'app', header: 'Application', cell: (l) => <IdChip value={l.application_id} /> },
    { key: 'state', header: 'State', cell: (l) => <StatusBadge state={l.publication_state} /> },
    { key: 'rent', header: 'Rent', cell: (l) => <MoneyText paise={l.rent_paise} /> },
    { key: 'deposit', header: 'Deposit', cell: (l) => <MoneyText paise={l.deposit_paise} /> },
    { key: 'share', header: 'Owner %', cell: (l) => l.owner_share_bps == null ? '—' : `${(l.owner_share_bps / 100).toFixed(0)}%` },
    { key: 'created', header: 'Published', cell: (l) => <DateTimeText iso={l.created_at} /> },
  ];
  const [unitDetail, setUnitDetail] = useState<UnitDetail | null | 'loading'>(null);
  const [adding, setAdding] = useState<'variant' | 'unit' | null>(null);
  const [addForm, setAddForm] = useState({ listing: '', size: '', serial: '', variant: '', bust: '', waist: '', hip: '', length: '' });
  const [addBusy, setAddBusy] = useState(false);
  const [addError, setAddError] = useState('');
  const [blockForm, setBlockForm] = useState({ range: '', reason: '' });
  const openUnit = (id: string) => {
    setUnitDetail('loading');
    void getUnit(BFF, '', id)
      .then((r) => setUnitDetail(r.unit))
      .catch((e) => { setUnitDetail(null); toast.error(e instanceof Error ? e.message : 'FAILED'); });
  };
  const unitCols: Column<Unit>[] = [
    { key: 'serial', header: 'Serial', cell: (u) => <button className="text-primary underline-offset-2 hover:underline" onClick={() => openUnit(u.id)}><span className="font-mono text-xs font-medium">{u.serial}</span></button> },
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
  const [rejecting, setRejecting] = useState<{ id: string } | null>(null);
  const [rejectReason, setRejectReason] = useState('');
  const decide = (app: string, approve: boolean, reason?: string) =>
    void decidePublication(BFF, '', app, approve, reason)
      .then(() => { toast.success('Decision recorded'); setDetail(null); setRejecting(null); setRejectReason(''); load(); })
      .catch((e) => toast.error(e instanceof Error ? e.message : 'FAILED'));
  const pubCols: Column<ListingApplication>[] = [
    { key: 'id', header: 'Application', cell: (a) => <button className="text-primary underline-offset-2 hover:underline" onClick={() => openDetail(a.id)}><IdChip value={a.id} /></button> },
    { key: 'partner', header: 'Partner', cell: (a) => <IdChip value={a.partner_profile_id} /> },
    { key: 'state', header: 'State', cell: (a) => <StatusBadge state={a.state} /> },
    { key: 'created', header: 'Submitted', cell: (a) => <DateTimeText iso={a.created_at} /> },
    { key: 'act', header: 'Decision', cell: (a) => (
      <div className="flex gap-1">
        <AlertDialogRoot>
          <AlertDialogTrigger asChild><Button size="sm" variant="primary">Publish</Button></AlertDialogTrigger>
          <AlertDialogContent>
            <AlertDialogTitle>Publish listing?</AlertDialogTitle>
            <AlertDialogDescription>Listing becomes visible in the public catalog with accepted terms.</AlertDialogDescription>
            <AlertDialogFooter>
              <AlertDialogCancel />
              <AlertDialogAction onClick={() => decide(a.id, true)}>Confirm</AlertDialogAction>
            </AlertDialogFooter>
          </AlertDialogContent>
        </AlertDialogRoot>
        <Button size="sm" variant="destructive" onClick={() => { setRejecting(a); setRejectReason(''); }}>Reject</Button>
      </div>
    ) },
  ];
  return (
    <>
      <PageHeader title="Catalog & inventory" description="Published listings, physical units and the publication queue." />
      <section className="mb-6 rounded-lg border border-border bg-card p-4 text-sm">
        <h2 className="font-medium">What a website listing needs</h2>
        <p className="mt-1 text-muted-foreground">This screen does not create a listing. + Variant and + Unit work only after one already exists.</p>
        <div className="mt-4 grid gap-4 md:grid-cols-3">
          <div>
            <p className="text-xs font-medium uppercase tracking-wide text-muted-foreground">Before publish</p>
            <ul className="mt-2 grid gap-1.5 text-muted-foreground">
              <li>A category, such as Lehenga.</li>
              <li>A supplier or company partner after compliance.</li>
              <li>Photo evidence, a valuation, and an accepted offer: daily rent, refundable deposit, and owner share.</li>
              <li>Publish only when the application is waiting for approval.</li>
            </ul>
          </div>
          <div>
            <p className="text-xs font-medium uppercase tracking-wide text-muted-foreground">After publish</p>
            <ul className="mt-2 grid gap-1.5 text-muted-foreground">
              <li>The listing stays active, with its terms saved.</li>
              <li>An active commitment that still runs past today. Without it the public catalog hides the piece.</li>
              <li>One size variant: size label plus bust, waist, hip, and length.</li>
              <li>One physical unit with a unique serial. Dates can be booked only against that unit.</li>
            </ul>
          </div>
          <div>
            <p className="text-xs font-medium uppercase tracking-wide text-muted-foreground">Customer site</p>
            <ul className="mt-2 grid gap-1.5 text-muted-foreground">
              <li>The public catalog shows the listing id, category, rent, and deposit. It does not include a name, colour, fabric, or photo.</li>
              <li>The dress pages on the customer site are a fixed list. Publishing here does not change them.</li>
              <li>A published piece opens at /listing/ followed by its id, as category and price only.</li>
            </ul>
          </div>
        </div>
      </section>
      {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
      <TabsRoot defaultValue="listings">
        <TabsList><TabsTrigger value="listings">Listings</TabsTrigger><TabsTrigger value="units">Units</TabsTrigger><TabsTrigger value="queue">Publication queue</TabsTrigger></TabsList>
        <TabsContent value="listings">
          <DataTable columns={listCols} rows={listings} loading={listings === null && !error} rowKey={(l) => l.id}
            empty={{ title: 'No listings', hint: 'A listing appears after an application is published. It stays on the public catalog only while its commitment is still active.' }} />
        </TabsContent>
        <TabsContent value="units">
          <div className="mb-3 flex gap-2">
            <Button size="sm" variant="secondary" onClick={() => { setAdding('variant'); setAddForm({ listing: '', size: '', serial: '', variant: '', bust: '', waist: '', hip: '', length: '' }); }}>+ Variant</Button>
            <Button size="sm" onClick={() => { setAdding('unit'); setAddForm({ listing: '', size: '', serial: '', variant: '', bust: '', waist: '', hip: '', length: '' }); }}>+ Unit</Button>
          </div>
          <DataTable columns={unitCols} rows={units} loading={units === null && !error} rowKey={(u) => u.id}
            empty={{ title: 'No units', hint: 'After a listing is published, add a size variant and then a physical unit with a unique serial.' }} />
        </TabsContent>
        <TabsContent value="queue">
          <DataTable columns={pubCols} rows={pending} loading={pending === null && !error} rowKey={(a) => a.id}
            empty={{ title: 'Nothing awaiting publication', hint: 'Publish appears here after evidence, a valuation, an accepted offer, and compliance.' }} />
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
              <Button variant="destructive" onClick={() => { setRejecting(detail); setRejectReason(''); }}>Reject</Button>
              <Button onClick={() => decide(detail.id, true)}>Publish</Button>
            </DialogFooter>
          ) : null}
        </DialogContent>
      </DialogRoot>
      <DialogRoot open={rejecting !== null} onOpenChange={(o) => !o && setRejecting(null)}>
        <DialogContent>
          <DialogHeader><DialogTitle>Reject publication</DialogTitle><DialogDescription>A reason is required and is recorded in the audit trail.</DialogDescription></DialogHeader>
          <FormField label="Reason"><Input value={rejectReason} onChange={(e) => setRejectReason(e.target.value)} placeholder="Why is this application rejected?" /></FormField>
          <DialogFooter>
            <Button variant="secondary" onClick={() => setRejecting(null)}>Cancel</Button>
            <Button variant="destructive" disabled={rejectReason.trim() === ''} onClick={() => rejecting && decide(rejecting.id, false, rejectReason.trim())}>Reject application</Button>
          </DialogFooter>
        </DialogContent>
      </DialogRoot>
      <DialogRoot open={adding !== null} onOpenChange={(o) => !o && setAdding(null)}>
        <DialogContent>
          <DialogHeader><DialogTitle>{adding === 'variant' ? 'Add size variant' : 'Admit garment unit'}</DialogTitle><DialogDescription>{adding === 'variant' ? 'A variant defines the listing\'s size options.' : 'Each physical unit gets a unique serial.'}</DialogDescription></DialogHeader>
          {adding === 'variant' ? (
            <>
              <FormField label="Listing">
                <SelectRoot value={addForm.listing} onValueChange={(v) => setAddForm({ ...addForm, listing: v })}>
                  <SelectTrigger><SelectValue placeholder="Select listing" /></SelectTrigger>
                  <SelectContent><SelectViewport>
                    {(listings ?? []).filter((l) => l.publication_state !== 'EXPIRED_DELISTED').map((l) => (
                      <SelectItem key={l.id} value={l.id}>Listing {l.id.slice(0, 8)}… · {l.publication_state}</SelectItem>
                    ))}
                  </SelectViewport></SelectContent>
                </SelectRoot>
              </FormField>
              <FormField label="Size label"><Input value={addForm.size} onChange={(e) => setAddForm({ ...addForm, size: e.target.value })} placeholder="e.g. M, 34, One Size" maxLength={40} /></FormField>
              <div className="grid grid-cols-2 gap-2">
                {([['bust', 'Bust (cm)'], ['waist', 'Waist (cm)'], ['hip', 'Hip (cm)'], ['length', 'Length (cm)']] as const).map(([k, lbl]) => (
                  <FormField key={k} label={lbl}><Input inputMode="numeric" value={addForm[k]} onChange={(e) => setAddForm({ ...addForm, [k]: e.target.value.replace(/[^0-9.]/g, '') })} placeholder="—" /></FormField>
                ))}
              </div>
            </>
          ) : (
            <>
              <FormField label="Variant">
                <SelectRoot value={addForm.variant} onValueChange={(v) => setAddForm({ ...addForm, variant: v })}>
                  <SelectTrigger><SelectValue placeholder="Select variant" /></SelectTrigger>
                  <SelectContent><SelectViewport>
                    {variants.map((v) => (
                      <SelectItem key={v.id} value={v.id}>Size {v.size_label} · listing {v.listing_id.slice(0, 8)}…</SelectItem>
                    ))}
                  </SelectViewport></SelectContent>
                </SelectRoot>
              </FormField>
              <FormField label="Serial"><Input value={addForm.serial} onChange={(e) => setAddForm({ ...addForm, serial: e.target.value })} placeholder="Unique barcode/serial" maxLength={80} /></FormField>
            </>
          )}
          <DialogFooter>
            <Button variant="secondary" onClick={() => setAdding(null)}>Cancel</Button>
            <Button loading={addBusy} disabled={adding === 'variant' ? (!addForm.listing || addForm.size.trim() === '') : (!addForm.variant || addForm.serial.trim() === '')}
              onClick={() => {
                setAddError('');
                const raw = (['bust', 'waist', 'hip', 'length'] as const)
                  .filter((k) => addForm[k].trim() !== '')
                  .map((k) => [k, addForm[k].trim()] as const);
                const bad = raw.filter(([, v]) => !/^\d+(\.\d+)?$/.test(v) || Number(v) <= 0);
                if (bad.length > 0) {
                  setAddError(`Invalid measurement: ${bad.map(([k]) => k).join(', ')} — enter a positive number`);
                  return;
                }
                setAddBusy(true);
                const measurements = Object.fromEntries(raw.map(([k, v]) => [k, Number(v)]));
                const p = adding === 'variant'
                  ? createVariant(BFF, '', { listing_id: addForm.listing, size_label: addForm.size.trim(), measurements })
                  : createUnit(BFF, '', { variant_id: addForm.variant, serial: addForm.serial.trim() });
                void p.then(() => { toast.success('Created'); setAdding(null); load(); }).catch((e) => toast.error(e instanceof Error ? e.message : 'FAILED')).finally(() => setAddBusy(false));
              }}>Create</Button>
          </DialogFooter>
          {addError ? <p className="text-sm text-destructive">{addError}</p> : null}
        </DialogContent>
      </DialogRoot>
      <DialogRoot open={listingDetail !== null} onOpenChange={(o) => !o && setListingDetail(null)}>
        <DialogContent>
          <DialogHeader><DialogTitle>Listing detail</DialogTitle><DialogDescription>Terms, commitment window and inventory rollup.</DialogDescription></DialogHeader>
          {listingDetail === 'loading' ? <p className="text-sm text-muted-foreground">Loading…</p> : listingDetail ? (
            <div className="grid gap-3 text-sm">
              <div className="flex items-center gap-2"><span className="font-medium">{listingDetail.partner_display_name || '—'}</span><Badge variant="outline">{listingDetail.category_name}</Badge><StatusBadge state={listingDetail.publication_state} /></div>
              <div className="text-xs text-muted-foreground">
                {listingDetail.rent_paise != null ? <><MoneyText paise={listingDetail.rent_paise} /> rent · <MoneyText paise={listingDetail.deposit_paise ?? 0} /> dep · {(listingDetail.owner_share_bps ?? 0) / 100}% · </> : null}
                {listingDetail.commitment_end ? <>commitment to <DateTimeText iso={listingDetail.commitment_end} /> · </> : 'no active commitment · '}
                {listingDetail.variant_count} variants · {listingDetail.unit_count} units
              </div>
            </div>
          ) : null}
          {listingDetail && listingDetail !== 'loading' && listingDetail.publication_state !== 'EXPIRED_DELISTED' ? (
            <DialogFooter>
              {listingDetail.publication_state === 'ACTIVE' ? <Button variant="secondary" onClick={() => void updateListingState(BFF, '', listingDetail.id, 'PAUSE').then(() => { toast.success('Paused'); openListing(listingDetail.id); load(); }).catch((e) => toast.error(e instanceof Error ? e.message : 'FAILED'))}>Pause</Button> : null}
              {listingDetail.publication_state === 'PAUSED' ? <Button onClick={() => void updateListingState(BFF, '', listingDetail.id, 'RESUME').then(() => { toast.success('Resumed'); openListing(listingDetail.id); load(); }).catch((e) => toast.error(e instanceof Error ? e.message : 'FAILED'))}>Resume</Button> : null}
              <Button variant="destructive" onClick={() => void updateListingState(BFF, '', listingDetail.id, 'SUSPEND').then(() => { toast.success('Suspended'); openListing(listingDetail.id); load(); }).catch((e) => toast.error(e instanceof Error ? e.message : 'FAILED'))}>Suspend</Button>
            </DialogFooter>
          ) : null}
        </DialogContent>
      </DialogRoot>
      <DialogRoot open={unitDetail !== null} onOpenChange={(o) => !o && setUnitDetail(null)}>
        <DialogContent>
          <DialogHeader><DialogTitle>Unit detail</DialogTitle><DialogDescription>Custody, readiness, occupancy and admin overrides.</DialogDescription></DialogHeader>
          {unitDetail === 'loading' ? <p className="text-sm text-muted-foreground">Loading…</p> : unitDetail ? (
            <div className="grid gap-3 text-sm">
              <div className="flex items-center gap-2"><span className="font-mono">{unitDetail.serial}</span><StatusBadge state={unitDetail.custody} /><StatusBadge state={unitDetail.readiness} /></div>
              <div className="text-xs text-muted-foreground">variant <IdChip value={unitDetail.variant_id} /> · listing <IdChip value={unitDetail.listing_id} /></div>
              {unitDetail.occupancy.length > 0 ? <div><p className="mb-1 font-medium">Occupancy</p>{unitDetail.occupancy.map((o, i) => <p key={i} className="text-xs">{o.kind} · {o.state} · {o.occupied_range}</p>)}</div> : null}
              <div className="grid grid-cols-2 gap-2">
                <FormField label="Readiness"><SelectRoot value={unitDetail.readiness} onValueChange={(v) => void updateUnit(BFF, '', unitDetail.id, { readiness: v }).then(() => { toast.success('Updated'); openUnit(unitDetail.id); load(); }).catch((e) => toast.error(e instanceof Error ? e.message : 'FAILED'))}><SelectTrigger><SelectValue /></SelectTrigger><SelectContent>{['AWAITING_COLLECTION','CLEANING','READY','IN_USE','INSPECTION','REPAIR','RETIRED'].map((r) => <SelectItem key={r} value={r}>{r}</SelectItem>)}</SelectContent></SelectRoot></FormField>
                <FormField label="Custody"><SelectRoot value={unitDetail.custody} onValueChange={(v) => void updateUnit(BFF, '', unitDetail.id, { custody: v }).then(() => { toast.success('Updated'); openUnit(unitDetail.id); load(); }).catch((e) => toast.error(e instanceof Error ? e.message : 'FAILED'))}><SelectTrigger><SelectValue /></SelectTrigger><SelectContent>{['OWNER','COMPANY','CLEANER','STAFF_IN_TRANSIT','CUSTOMER'].map((c) => <SelectItem key={c} value={c}>{c}</SelectItem>)}</SelectContent></SelectRoot></FormField>
              </div>
              <div className="border-t pt-3"><p className="mb-1 font-medium">Block dates</p>
                <FormField label="Range (e.g. 2026-11-10/2026-11-12)"><Input value={blockForm.range} onChange={(e) => setBlockForm({ ...blockForm, range: e.target.value })} /></FormField>
                <FormField label="Reason"><Input value={blockForm.reason} onChange={(e) => setBlockForm({ ...blockForm, reason: e.target.value })} /></FormField>
                <Button size="sm" className="mt-2" onClick={() => void createUnitBlock(BFF, '', unitDetail.id, blockForm.range, blockForm.reason).then(() => { toast.success('Blocked'); setBlockForm({ range: '', reason: '' }); }).catch((e) => toast.error(e instanceof Error ? e.message : 'FAILED'))}>Block</Button>
              </div>
            </div>
          ) : null}
        </DialogContent>
      </DialogRoot>
    </>
  );
}
