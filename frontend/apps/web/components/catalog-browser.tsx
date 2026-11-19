'use client';
import Link from 'next/link';
import { Badge, Button, Card, CardContent, EmptyState, Input, MoneyText, cn } from '@dressrent/ui';
import { Search } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { track } from '../lib/analytics';

export interface CatalogItem { listing_id: string; category: string; rent_paise: number; deposit_paise: number }

export function CatalogBrowser({ items, failed, initialQuery = '', embedded = false }: { items: CatalogItem[]; failed: boolean; initialQuery?: string; embedded?: boolean }) {
  const [q, setQ] = useState(initialQuery);
  const [cat, setCat] = useState<string | null>(null);
  // Debounced search analytics — consent-gated inside track().
  useEffect(() => {
    const t = setTimeout(() => {
      if (q.trim().length >= 3) {
        track('catalog_search', 'discovery', { query_len: q.trim().length });
      }
    }, 800);
    return () => clearTimeout(t);
  }, [q]);
  const categories = useMemo(() => [...new Set(items.map((i) => i.category))].sort(), [items]);
  const filtered = items.filter((i) =>
    (!cat || i.category === cat) && (!q || i.category.toLowerCase().includes(q.toLowerCase())),
  );
  return (
    <>
      {embedded ? null : (
        <section className="border-b border-border bg-surface">
          <div className="mx-auto max-w-6xl px-4 py-14">
            <h1 className="text-3xl font-semibold tracking-tight">Occasion wear, on rent.</h1>
            <p className="mt-2 max-w-xl text-sm text-muted-foreground">Premium sherwanis, lehengas and suits in Raipur — verified units, insured deposits, scheduled delivery.</p>
            <div className="relative mt-6 max-w-md">
              <Search className="absolute left-3 top-2.5 size-4 text-muted-foreground" aria-hidden />
              <Input className="pl-9" placeholder="Search categories" value={q} onChange={(e) => setQ(e.target.value)} aria-label="Search categories" />
            </div>
          </div>
        </section>
      )}
      <section className={embedded ? 'mt-10' : 'mx-auto max-w-6xl px-4 py-8'}>
        <div className="mb-6 flex flex-wrap gap-2">
          <button className={cn('rounded-full border px-3 py-1 text-xs font-medium', !cat ? 'border-primary bg-primary text-primary-foreground' : 'border-border text-muted-foreground hover:border-input')} onClick={() => setCat(null)}>All</button>
          {categories.map((c) => (
            <button key={c} className={cn('rounded-full border px-3 py-1 text-xs font-medium', cat === c ? 'border-primary bg-primary text-primary-foreground' : 'border-border text-muted-foreground hover:border-input')} onClick={() => setCat(c)}>{c}</button>
          ))}
        </div>
        {failed ? (
          embedded ? (
            <p className="text-center text-sm text-[#6b6b6b]">The live edit is offline right now. The looks above stay available to browse.</p>
          ) : (
            <EmptyState title="Catalog unavailable" hint="The service is unreachable right now — retry in a moment." />
          )
        ) : filtered.length === 0 ? (
          <EmptyState title="Nothing found" hint="Try a different category or clear the search." />
        ) : (
          <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
            {filtered.map((i) => (
              <Link key={i.listing_id} href={`/listing/${i.listing_id}`}>
                <Card className="h-full overflow-hidden transition-shadow hover:shadow-md">
                  <div className="flex h-36 items-center justify-center bg-muted text-muted-foreground">
                    <Badge variant="primary">{i.category}</Badge>
                  </div>
                  <CardContent className="p-4">
                    <div className="flex items-baseline justify-between">
                      <span className="text-sm font-medium">{i.category}</span>
                      <span className="text-sm font-semibold"><MoneyText paise={i.rent_paise} /><span className="text-xs font-normal text-muted-foreground">/day</span></span>
                    </div>
                    <p className="mt-1 text-xs text-muted-foreground">Refundable deposit <MoneyText paise={i.deposit_paise} /></p>
                    <Button className="mt-3 w-full" variant="secondary" size="sm">View details</Button>
                  </CardContent>
                </Card>
              </Link>
            ))}
          </div>
        )}
      </section>
    </>
  );
}
