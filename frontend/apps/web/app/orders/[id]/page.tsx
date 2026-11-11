'use client';
import { useParams, useRouter } from 'next/navigation';
import { useCallback, useEffect, useRef, useState } from 'react';
import { cancelItem, getMe, getOrder, idemKeyFor, submitIdentity, uploadMedia } from '@dressrent/api-client';
import type { OrderView } from '@dressrent/api-client';
import { AlertDialogAction, AlertDialogCancel, AlertDialogContent, AlertDialogDescription, AlertDialogFooter, AlertDialogRoot, AlertDialogTitle, AlertDialogTrigger, Button, Card, CardContent, CardDescription, CardHeader, CardTitle, Column, DataTable, DateTimeText, MoneyText, PageHeader, StatusBadge, toast } from '@dressrent/ui';
import { BFF } from '../../../lib/session';
import { SiteHeader } from '../../../components/site-header';

export default function OrderPage() {
  const { id } = useParams<{ id: string }>();
  const router = useRouter();
  const fileRef = useRef<HTMLInputElement>(null);
  const [order, setOrder] = useState<OrderView | null>(null);
  const [error, setError] = useState('');
  const [uploading, setUploading] = useState(false);
  useEffect(() => { void getMe(BFF, '').catch(() => router.replace(`/login?next=/orders/${id}`)); }, [id, router]);
  const load = useCallback(() => {
    void getOrder(BFF, '', id).then(setOrder).catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
  }, [id]);
  useEffect(load, [load]);

  async function uploadId(file: File) {
    setUploading(true); setError('');
    try {
      if (!file.size || file.size > 10 * 1024 * 1024) throw new Error('IMAGE_SIZE_INVALID');
      if (!['image/jpeg', 'image/png', 'image/webp'].includes(file.type)) throw new Error('IMAGE_TYPE_INVALID');
      const bytes = new Uint8Array(await file.arrayBuffer());
      const mediaId = await uploadMedia(BFF, '', 'IDENTITY_DOCUMENT', bytes, file.type || 'image/jpeg');
      await submitIdentity(BFF, '', mediaId, 'CUSTOMER_BOOKING', id, idemKeyFor(`identity:${id}:${mediaId}`));
      toast.success('Identity submitted for review');
    } catch (e) { setError(e instanceof Error ? e.message : 'FAILED'); }
    finally { setUploading(false); if (fileRef.current) fileRef.current.value = ''; }
  }

  const cols: Column<OrderView['item_details'][number]>[] = [
    { key: 'id', header: 'Item', cell: (i) => <span className="font-mono text-xs">{i.order_item_id.slice(0, 8)}…</span> },
    { key: 'state', header: 'State', cell: (i) => <StatusBadge state={i.state} /> },
    { key: 'dates', header: 'Rental', cell: (i) => <span className="text-xs"><DateTimeText iso={i.rental_start} /> → <DateTimeText iso={i.rental_end} /></span> },
    { key: 'rent', header: 'Rent', cell: (i) => <MoneyText paise={i.rent_paise} /> },
    { key: 'dep', header: 'Deposit', cell: (i) => <MoneyText paise={i.deposit_paise} /> },
    { key: 'act', header: '', cell: (i) => i.state === 'CONFIRMED' ? (
      <AlertDialogRoot>
        <AlertDialogTrigger asChild><Button size="sm" variant="secondary">Cancel</Button></AlertDialogTrigger>
        <AlertDialogContent>
          <AlertDialogTitle>Cancel this item?</AlertDialogTitle>
          <AlertDialogDescription>Refund (if any) is calculated server-side to your original payment method — the amount shown in your account after processing.</AlertDialogDescription>
          <AlertDialogFooter>
            <AlertDialogCancel />
            <AlertDialogAction destructive onClick={() => void cancelItem(BFF, '', i.order_item_id, idemKeyFor(`cancel:${id}:${i.order_item_id}`)).then(() => { toast.success('Item cancelled'); load(); }).catch((e) => toast.error(e instanceof Error ? e.message : 'FAILED'))}>Cancel item</AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialogRoot>
    ) : null },
  ];
  return (
    <>
      <SiteHeader />
      <main className="mx-auto max-w-4xl px-4 py-8">
        <PageHeader title={order ? `Order ${order.order_ref}` : 'Order'} description={order ? `${order.items} item(s) — payment verified server-side` : undefined} actions={order ? <StatusBadge state={order.state} /> : null} />
        {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
        <div className="grid gap-6">
          <DataTable columns={cols} rows={order?.item_details ?? null} loading={order === null && !error} rowKey={(i) => i.order_item_id} empty={{ title: 'No items' }} />
          <Card><CardHeader><CardTitle className="text-base">Identity verification</CardTitle>
            <CardDescription>Required before delivery — a photo ID is reviewed by staff. Never emailed or shown publicly.</CardDescription></CardHeader>
            <CardContent>
              <input ref={fileRef} type="file" accept="image/*" className="hidden" aria-label="Upload identity document" onChange={(e) => { const f = e.target.files?.[0]; if (f) void uploadId(f); }} />
              <Button loading={uploading} onClick={() => fileRef.current?.click()}>Upload photo ID</Button>
            </CardContent></Card>
        </div>
      </main>
    </>
  );
}
