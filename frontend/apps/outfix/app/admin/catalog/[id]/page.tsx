'use client';
import { useEffect, useState } from 'react';
import { useParams } from 'next/navigation';
import { adminApi } from '../../../../lib/api';

export default function AdminProductForm() {
  const { id } = useParams<{ id: string }>();
  const [cats, setCats] = useState<{ slug: string; name: string }[]>([]);
  const [f, setF] = useState({
    name: '', category_slug: '', sku_code: '', description: '', fabric: '',
    color_primary: '', gender: 'Womens', rental_4: '', rental_8: '', retail: '',
    deposit: '', featured: false, images: '', sizes: 'S,M,L,XL',
  });
  const [err, setErr] = useState('');
  const [msg, setMsg] = useState('');
  const [busy, setBusy] = useState(false);
  const isEdit = !!id && id !== 'new';

  useEffect(() => {
    fetch(`${process.env.NEXT_PUBLIC_OUTFIX_API_URL ?? 'http://127.0.0.1:8788'}/api/v1/categories`)
      .then(r => r.json()).then(d => setCats(d.categories ?? [])).catch(() => {});
  }, []);

  async function submit(e: React.FormEvent) {
    e.preventDefault(); setErr(''); setBusy(true);
    try {
      const body = {
        name: f.name, category_slug: f.category_slug,
        sku_code: f.sku_code || undefined, description: f.description || undefined,
        fabric: f.fabric || undefined, color_primary: f.color_primary || undefined,
        gender: f.gender,
        rental_price_4day_paise: Math.round(Number(f.rental_4) * 100),
        rental_price_8day_paise: f.rental_8 ? Math.round(Number(f.rental_8) * 100) : undefined,
        retail_price_paise: Math.round(Number(f.retail) * 100),
        security_deposit_paise: Math.round(Number(f.deposit) * 100),
        is_featured: f.featured,
        image_urls: f.images.split('\n').map(s => s.trim()).filter(Boolean),
        sizes: f.sizes.split(',').map(s => s.trim()).filter(Boolean).map(s => ({ size_label: s })),
      };
      if (isEdit) {
        const { adminToken } = await import('../../../../lib/api');
        const res = await fetch(`${process.env.NEXT_PUBLIC_OUTFIX_API_URL ?? 'http://127.0.0.1:8788'}/api/v1/admin/products/${id}`, {
          method: 'PUT', headers: { 'content-type': 'application/json', authorization: `Bearer ${adminToken.get()}` },
          body: JSON.stringify(body),
        });
        if (!res.ok) throw new Error((await res.json().catch(() => ({}))).message ?? 'update failed');
        setMsg('Product updated');
      } else {
        await adminApi.createProduct(body);
        setMsg('Product created — it will appear in the catalog as PUBLISHED if backend defaults allow');
      }
    } catch (e2) { setErr(e2 instanceof Error ? e2.message : 'save failed'); }
    finally { setBusy(false); }
  }

  return (
    <>
      <div className="console-top"><h1>{isEdit ? 'Edit product' : 'New product'}</h1></div>
      {err && <p className="error">{err}</p>}
      {msg && <p className="success">{msg}</p>}
      <form className="card" style={{ maxWidth: 720, padding: 24 }} onSubmit={submit}>
        <div className="stack">
          <label>Name<input required value={f.name} onChange={e => setF({ ...f, name: e.target.value })} /></label>
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 12 }}>
            <label>Category
              <select required value={f.category_slug} onChange={e => setF({ ...f, category_slug: e.target.value })}>
                <option value="">Select…</option>
                {cats.map(c => <option key={c.slug} value={c.slug}>{c.name}</option>)}
              </select>
            </label>
            <label>SKU / Style code<input value={f.sku_code} onChange={e => setF({ ...f, sku_code: e.target.value })} placeholder="e.g. OUT-LEH-001" /></label>
          </div>
          <label>Description<textarea rows={3} value={f.description} onChange={e => setF({ ...f, description: e.target.value })} /></label>
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr 1fr', gap: 12 }}>
            <label>Fabric<input value={f.fabric} onChange={e => setF({ ...f, fabric: e.target.value })} placeholder="Silk, Georgette…" /></label>
            <label>Color<input value={f.color_primary} onChange={e => setF({ ...f, color_primary: e.target.value })} placeholder="Red" /></label>
            <label>Gender
              <select value={f.gender} onChange={e => setF({ ...f, gender: e.target.value })}>
                <option>Womens</option><option>Mens</option><option>Unisex</option>
              </select>
            </label>
          </div>
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr 1fr 1fr', gap: 12 }}>
            <label>4-day rent (₹)<input required inputMode="decimal" value={f.rental_4} onChange={e => setF({ ...f, rental_4: e.target.value })} placeholder="4999" /></label>
            <label>8-day rent (₹)<input inputMode="decimal" value={f.rental_8} onChange={e => setF({ ...f, rental_8: e.target.value })} placeholder="7499" /></label>
            <label>Retail/MRP (₹)<input required inputMode="decimal" value={f.retail} onChange={e => setF({ ...f, retail: e.target.value })} placeholder="25000" /></label>
            <label>Deposit (₹)<input required inputMode="decimal" value={f.deposit} onChange={e => setF({ ...f, deposit: e.target.value })} placeholder="5000" /></label>
          </div>
          <label>Sizes (comma separated)<input value={f.sizes} onChange={e => setF({ ...f, sizes: e.target.value })} placeholder="S,M,L,XL or Free Size" /></label>
          <label>Image URLs (one per line — /assets/products/… or full URL)
            <textarea rows={3} value={f.images} onChange={e => setF({ ...f, images: e.target.value })} placeholder={'/assets/products/prod_x_0.jpg\n/assets/products/prod_x_1.jpg'} /></label>
          <label style={{ display: 'flex', gap: 8, alignItems: 'center' }}>
            <input type="checkbox" checked={f.featured} onChange={e => setF({ ...f, featured: e.target.checked })} /> Feature on homepage
          </label>
          <button className="btn" disabled={busy}>{busy ? 'Saving…' : isEdit ? 'Save changes' : 'Create product'}</button>
        </div>
      </form>
    </>
  );
}
