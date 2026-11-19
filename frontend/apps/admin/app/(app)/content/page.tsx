'use client';
import { createCategory, createDesign, listCategories, listDesigns, listVariants } from '@dressrent/api-client';
import type { Category, Design, Variant } from '@dressrent/api-client';
import { Badge, Button, Column, DataTable, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogRoot, DialogTitle, FormField, IdChip, Input, PageHeader, SelectContent, SelectItem, SelectRoot, SelectTrigger, SelectValue, TabsContent, TabsList, TabsRoot, TabsTrigger, toast } from '@dressrent/ui';
import { useCallback, useEffect, useState } from 'react';
import { BFF } from '../../../lib/session';
import { DressesTab } from './dresses-tab';
import { LandingTab } from './landing-tab';

export default function Content() {
  const [categories, setCategories] = useState<Category[] | null>(null);
  const [designs, setDesigns] = useState<Design[] | null>(null);
  const [variants, setVariants] = useState<Variant[] | null>(null);
  const [error, setError] = useState('');
  const [adding, setAdding] = useState<'category' | 'design' | null>(null);
  const [form, setForm] = useState({ name: '', parent: '', category: '', photos: '4' });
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
        <TabsList><TabsTrigger value="categories">Categories</TabsTrigger><TabsTrigger value="designs">Designs</TabsTrigger><TabsTrigger value="variants">Variants</TabsTrigger>
            <TabsTrigger value="landing">Landing page</TabsTrigger><TabsTrigger value="dresses">Website dresses</TabsTrigger></TabsList>
        <TabsContent value="categories">
          <div className="mb-3"><Button size="sm" onClick={() => { setAdding('category'); setForm({ name: '', parent: '', category: '', photos: '4' }); }}>+ Category</Button></div>
          <DataTable columns={catCols} rows={categories} loading={categories === null && !error} rowKey={(c) => c.id} empty={{ title: 'No categories' }} />
        </TabsContent>
        <TabsContent value="designs">
          <div className="mb-3"><Button size="sm" onClick={() => { setAdding('design'); setForm({ name: '', parent: '', category: '', photos: '4' }); }}>+ Design</Button></div>
          <DataTable columns={desCols} rows={designs} loading={designs === null && !error} rowKey={(d) => d.id} empty={{ title: 'No designs' }} />
        </TabsContent>
        <TabsContent value="landing">
          <LandingTab />
        </TabsContent>
        <TabsContent value="dresses">
          <DressesTab />
        </TabsContent>
        <TabsContent value="variants">
          <DataTable columns={varCols} rows={variants} loading={variants === null && !error} rowKey={(v) => v.id} empty={{ title: 'No size variants' }} />
        </TabsContent>
      </TabsRoot>
      <DialogRoot open={adding !== null} onOpenChange={(o) => !o && setAdding(null)}>
        <DialogContent>
          <DialogHeader><DialogTitle>{adding === 'category' ? 'New category' : 'New design'}</DialogTitle><DialogDescription>{adding === 'category' ? 'Measurement rules drive evidence photo requirements.' : 'A design groups variants under a category.'}</DialogDescription></DialogHeader>
          <FormField label="Name"><Input value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} /></FormField>
          {adding === 'category' ? (
            <>
              <FormField label="Parent category (optional)">
                <SelectRoot value={form.parent} onValueChange={(v) => setForm({ ...form, parent: v === 'none' ? '' : v })}>
                  <SelectTrigger><SelectValue placeholder="None" /></SelectTrigger>
                  <SelectContent><SelectItem value="none">None</SelectItem>{(categories ?? []).map((c) => <SelectItem key={c.id} value={c.id}>{c.name}</SelectItem>)}</SelectContent>
                </SelectRoot>
              </FormField>
              <FormField label="Required photos"><Input inputMode="numeric" value={form.photos} onChange={(e) => setForm({ ...form, photos: e.target.value })} /></FormField>
            </>
          ) : (
            <FormField label="Category">
              <SelectRoot value={form.category} onValueChange={(v) => setForm({ ...form, category: v })}>
                <SelectTrigger><SelectValue placeholder="Pick a category" /></SelectTrigger>
                <SelectContent>{(categories ?? []).map((c) => <SelectItem key={c.id} value={c.id}>{c.name}</SelectItem>)}</SelectContent>
              </SelectRoot>
            </FormField>
          )}
          <DialogFooter>
            <Button variant="secondary" onClick={() => setAdding(null)}>Cancel</Button>
            <Button disabled={!form.name || (adding === 'design' && !form.category)} onClick={() => {
              const p = adding === 'category'
                ? createCategory(BFF, '', { name: form.name, ...(form.parent ? { parent_id: form.parent } : {}), measurement_rules: { required_photos: Number(form.photos) } })
                : createDesign(BFF, '', { category_id: form.category, name: form.name });
              void p.then(() => { toast.success('Created'); setAdding(null); load(); }).catch((e) => toast.error(e instanceof Error ? e.message : 'FAILED'));
            }}>Create</Button>
          </DialogFooter>
        </DialogContent>
      </DialogRoot>
    </>
  );
}
