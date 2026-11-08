'use client';
import { listCategories, listDesigns, listVariants } from '@dressrent/api-client';
import type { Category, Design, Variant } from '@dressrent/api-client';
import { Badge, Column, DataTable, IdChip, PageHeader, TabsContent, TabsList, TabsRoot, TabsTrigger } from '@dressrent/ui';
import { useCallback, useEffect, useState } from 'react';
import { BFF } from '../../../lib/session';

export default function Content() {
  const [categories, setCategories] = useState<Category[] | null>(null);
  const [designs, setDesigns] = useState<Design[] | null>(null);
  const [variants, setVariants] = useState<Variant[] | null>(null);
  const [error, setError] = useState('');
  const load = useCallback(() => {
    setError('');
    void Promise.all([listCategories(BFF, ''), listDesigns(BFF, ''), listVariants(BFF, '')])
      .then(([c, d, v]) => { setCategories(c.categories); setDesigns(d.designs); setVariants(v.variants); })
      .catch((e) => setError(e instanceof Error ? e.message : 'FAILED'));
  }, []);
  useEffect(() => load(), [load]);
  const rules = (r: Record<string, unknown>) => Object.entries(r).map(([k, v]) => `${k}: ${v}`).join(' · ') || '—';
  const catCols: Column<Category>[] = [
    { key: 'name', header: 'Category', cell: (c) => <span className="font-medium">{c.name}</span> },
    { key: 'parent', header: 'Parent', cell: (c) => c.parent_id ? categories?.find((x) => x.id === c.parent_id)?.name ?? '—' : '—' },
    { key: 'rules', header: 'Measurement rules', cell: (c) => <span className="text-xs text-muted-foreground">{rules(c.measurement_rules)}</span> },
  ];
  const desCols: Column<Design>[] = [
    { key: 'name', header: 'Design', cell: (d) => <span className="font-medium">{d.name}</span> },
    { key: 'cat', header: 'Category', cell: (d) => <Badge variant="outline">{d.category_name}</Badge> },
    { key: 'id', header: 'Id', cell: (d) => <IdChip value={d.id} /> },
  ];
  const varCols: Column<Variant>[] = [
    { key: 'listing', header: 'Listing', cell: (v) => <IdChip value={v.listing_id} /> },
    { key: 'size', header: 'Size', cell: (v) => <Badge variant="primary">{v.size_label}</Badge> },
    { key: 'meas', header: 'Measurements', cell: (v) => <span className="text-xs text-muted-foreground">{rules(v.measurements)}</span> },
  ];
  return (
    <>
      <PageHeader title="Content" description="Catalog taxonomy — categories, designs and size variants. Accepted agreement terms are not editable here." />
      {error ? <p role="alert" className="mb-4 text-sm text-destructive">Error: {error}</p> : null}
      <TabsRoot defaultValue="categories">
        <TabsList><TabsTrigger value="categories">Categories</TabsTrigger><TabsTrigger value="designs">Designs</TabsTrigger><TabsTrigger value="variants">Variants</TabsTrigger></TabsList>
        <TabsContent value="categories">
          <DataTable columns={catCols} rows={categories} loading={categories === null && !error} rowKey={(c) => c.id} empty={{ title: 'No categories' }} />
        </TabsContent>
        <TabsContent value="designs">
          <DataTable columns={desCols} rows={designs} loading={designs === null && !error} rowKey={(d) => d.id} empty={{ title: 'No designs' }} />
        </TabsContent>
        <TabsContent value="variants">
          <DataTable columns={varCols} rows={variants} loading={variants === null && !error} rowKey={(v) => v.id} empty={{ title: 'No size variants' }} />
        </TabsContent>
      </TabsRoot>
    </>
  );
}
