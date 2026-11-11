'use client';
import { Suspense, useEffect, useState } from 'react';
import { useSearchParams } from 'next/navigation';
import { api, imgUrl, type Product, type Category } from '../../lib/api';
import { inr } from '../../lib/format';
import Link from 'next/link';
import Image from 'next/image';
import AddToCart from '../add-to-cart';
import WishlistButton from '../../components/wishlist-button';
import { CardSkeleton } from '../../components/skeleton';

export const dynamic = 'force-dynamic';

function CatalogInner() {
  const params = useSearchParams();
  const [sort, setSort] = useState(params.get('sort') ?? '');
  const [products, setProducts] = useState<Product[]>([]);
  const [categories, setCategories] = useState<Category[]>([]);
  const [q, setQ] = useState('');
  const [category, setCategory] = useState(params.get('category') ?? '');
  const [size, setSize] = useState('');
  const [color, setColor] = useState('');
  const [loading, setLoading] = useState(true);
  const [err, setErr] = useState('');

  const sizes = ['XXS','XS','S','M','L','XL','XXL','3XL','4XL','FREE SIZE'];

  useEffect(() => {
    api.categories().then(r => setCategories(r.categories)).catch(() => {});
  }, []);

  useEffect(() => {
    setLoading(true); setErr('');
    const p: Record<string, string> = {};
    if (category) p.category = category;
    if (size) p.size = size;
    if (color) p.color = color;
    if (q) p.q = q;
    api.catalog(p)
      .then(r => setProducts(r.products))
      .catch(e => setErr(e.message))
      .finally(() => setLoading(false));
  }, [category, size, color, q, sort]);

  return (
    <section className="section">
      <h1>Rentals</h1>
      <p className="sub">Designer pieces for every occasion — filter by category, size and colour.</p>
      <div className="filters">
        <input type="text" placeholder="Search lehengas, gowns…" value={q} onChange={e => setQ(e.target.value)} />
        <select value={category} onChange={e => setCategory(e.target.value)}>
          <option value="">All categories</option>
          {categories.map(c => <option key={c.id} value={c.slug}>{c.name}</option>)}
        </select>
        <select value={size} onChange={e => setSize(e.target.value)}>
          <option value="">Any size</option>
          {sizes.map(s => <option key={s} value={s}>{s}</option>)}
        </select>
        <select value={color} onChange={e => setColor(e.target.value)}>
          <option value="">Any colour</option>
          {['Red','Pink','Blue','Green','Black','White','Gold','Maroon','Orange','Purple','Yellow','Peach','Teal','Magenta','Silver','Brown','Grey','Navy','Rose','Coral','Wine','Ivory','Beige','Turquoise','Multicolor'].map(c => <option key={c}>{c}</option>)}
        </select>
        <select value={sort} onChange={e => setSort(e.target.value)} aria-label="Sort by">
          <option value="">Featured first</option>
          <option value="price_asc">Price: low → high</option>
          <option value="price_desc">Price: high → low</option>
          <option value="name">Name A–Z</option>
        </select>
        {(category || size || color || q) && (
          <button className="chip" onClick={() => { setCategory(''); setSize(''); setColor(''); setQ(''); }}>Clear</button>
        )}
      </div>
      {err && <p className="error">{err} — is the backend running on :8788?</p>}
      {loading ? <div className="grid">{Array.from({ length: 8 }).map((_, i) => <CardSkeleton key={i} />)}</div> : products.length === 0 ? (
        <p className="muted">No rentals match those filters.</p>
      ) : (
        <div className="grid">
          {products.map(p => (
            <Link key={p.id} href={`/product/${p.slug}`} className="card">
              <Image src={imgUrl(p.thumbnail)} alt={p.name} width={400} height={533} unoptimized />
              <div className="body">
                <span className="cat">{p.category_name}</span>
                <h3>{p.name}</h3>
                <div className="price">{inr(p.rental_price_4day_paise)}<span className="mrp">{inr(p.retail_price_paise)}</span><span className="muted"> /4d</span></div>
                <span className="deposit">+ {inr(p.security_deposit_paise)} deposit</span>
                <span style={{ display: 'flex', gap: 8 }}><AddToCart product={p} compact /><WishlistButton id={p.id} name={p.name} /></span>
              </div>
            </Link>
          ))}
        </div>
      )}
    </section>
  );
}

export default function CatalogPage() {
  return <Suspense fallback={<section className="section"><p className="muted">Loading…</p></section>}><CatalogInner /></Suspense>;
}
