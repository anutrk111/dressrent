'use client';
import { getMe } from '@dressrent/api-client';
import { BFF } from '../lib/session';
import Link from 'next/link';
import { Badge, Button, Card, CardContent, CardDescription, CardHeader, CardTitle, EmptyState, MoneyText, Separator } from '@dressrent/ui';
import { ArrowLeft } from 'lucide-react';

interface Detail { category: string; rent_paise: number; deposit_paise: number; term_revision: number; commitment_end: string | null; units: { unit_id: string; size_label: string }[] }

export function ListingDetailClient({ detail, failed, listingId }: { detail: Detail | null; failed: boolean; listingId: string }) {
  if (failed || !detail) {
    return <EmptyState title="Listing unavailable" hint="This listing could not be loaded — it may have been delisted." action={<Link href="/"><Button variant="secondary">Back to catalog</Button></Link>} />;
  }
  return (
    <>
      <Link href="/" className="mb-6 inline-flex items-center gap-1 text-sm text-muted-foreground hover:text-foreground"><ArrowLeft className="size-4" />Back to catalog</Link>
      <div className="grid gap-6 md:grid-cols-[1fr_360px]">
        <div>
          <div className="flex aspect-[4/3] items-center justify-center rounded-lg bg-muted text-muted-foreground">
            <Badge variant="primary" className="text-base">{detail.category}</Badge>
          </div>
          <h1 className="mt-4 text-2xl font-semibold tracking-tight">{detail.category}</h1>
          <p className="mt-1 text-sm text-muted-foreground">Terms v{detail.term_revision}{detail.commitment_end ? ` · committed until ${new Date(detail.commitment_end).toLocaleDateString('en-IN', { dateStyle: 'medium' })}` : ''}</p>
          <Separator className="my-6" />
          <h2 className="mb-3 text-sm font-semibold">Available sizes</h2>
          <div className="flex flex-wrap gap-2">
            {detail.units.map((u) => <Badge key={u.unit_id} variant="outline" className="px-3 py-1.5">{u.size_label}</Badge>)}
          </div>
        </div>
        <Card className="h-fit"><CardHeader><CardTitle className="text-lg"><MoneyText paise={detail.rent_paise} /> <span className="text-sm font-normal text-muted-foreground">/day</span></CardTitle>
          <CardDescription>Refundable deposit <MoneyText paise={detail.deposit_paise} /></CardDescription></CardHeader>
          <CardContent className="grid gap-3">
            <div className="rounded-md bg-muted p-3 text-xs text-muted-foreground">
              Server-calculated quote at checkout — dates and slots picked next. Identity verification required after payment.
            </div>
            <Button size="lg" onClick={() => {
              const dest = '/checkout?listing=' + listingId;
              void getMe(BFF, '').then(() => location.assign(dest)).catch(() => location.assign('/login?next=' + encodeURIComponent(dest)));
            }}>Rent this</Button>
          </CardContent></Card>
      </div>
    </>
  );
}
