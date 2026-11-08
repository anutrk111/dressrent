'use client';
import { decidePublication, listAdminListings, listListingApplications, listUnits } from '@dressrent/api-client';
import type { AdminListing, ListingApplication, Unit } from '@dressrent/api-client';
import { AlertDialogAction, AlertDialogCancel, AlertDialogContent, AlertDialogDescription, AlertDialogFooter, AlertDialogRoot, AlertDialogTitle, AlertDialogTrigger, Button, Column, DataTable, DateTimeText, IdChip, MoneyText, PageHeader, StatusBadge, TabsContent, TabsList, TabsRoot, TabsTrigger, toast } from '@dressrent/ui';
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
  const pubCols: Column<ListingApplication>[] = [
    { key: 'id', header: 'Application', cell: (a) => <IdChip value={a.id} /> },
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
                <AlertDialogAction destructive={!approve} onClick={() => void decidePublication(BFF, '', a.id, approve).then(() => { toast.success('Decision recorded'); load(); }).catch((e) => toast.error(e instanceof Error ? e.message : 'FAILED'))}>Confirm</AlertDialogAction>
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
    </>
  );
}
