import { api } from '../../../lib/api';
import { inr } from '../../../lib/format';
import AddToCart from '../../add-to-cart';
import Gallery from '../../../components/gallery';
import WishlistButton from '../../../components/wishlist-button';
import ReviewsSection from '../../../components/reviews-section';
import { notFound } from 'next/navigation';
import type { Metadata } from 'next';

export const dynamic = 'force-dynamic';

export async function generateMetadata({ params }: { params: Promise<{ slug: string }> }): Promise<Metadata> {
  const { slug } = await params;
  try { const p = await api.product(slug); return { title: `${p.name} — Outfix` }; } catch { return { title: 'Outfix' }; }
}

export default async function ProductPage({ params }: { params: Promise<{ slug: string }> }) {
  const { slug } = await params;
  let p;
  try { p = await api.product(slug); } catch { notFound(); }
  const images = p.images?.length ? p.images.map(i => i.image_url) : [p.thumbnail ?? ''];
  return (
    <div className="product-layout">
      <Gallery images={images} name={p.name} />
      <div className="buy-box">
        <span className="cat" style={{ fontSize: 11, letterSpacing: 1.5, textTransform: 'uppercase', color: 'var(--gold)' }}>{p.category_name}</span>
        <h1>{p.name}</h1>
        <div className="meta">{p.color_primary ?? ''}{p.fabric ? ` · ${p.fabric}` : ''}{p.gender ? ` · ${p.gender}` : ''}</div>
        <div className="price" style={{ fontSize: 22 }}>
          {inr(p.rental_price_4day_paise)} <span className="muted" style={{ fontSize: 14 }}>/ 4 days</span>
          <span className="mrp" style={{ fontSize: 15 }}>{inr(p.retail_price_paise)} retail</span>
        </div>
        <div className="price" style={{ fontSize: 15 }}>
          {inr(p.rental_price_8day_paise)} <span className="muted" style={{ fontSize: 13 }}>/ 8 days</span>
        </div>
        <div className="note">
          <strong>Refundable security deposit: {inr(p.security_deposit_paise)}</strong><br />
          Held at booking, returned in full after QC — minus only documented damage or late fees per our rental policy.
        </div>
        {p.description && <p className="muted" style={{ lineHeight: 1.7 }}>{p.description}</p>}
        <div style={{ display: 'flex', gap: 10, alignItems: 'center', flexWrap: 'wrap' }}>
          <AddToCart product={p as never} />
          <WishlistButton id={p.id} name={p.name} />
        </div>
        <p className="muted" style={{ marginTop: 18 }}>Sizes in stock: {p.available_sizes?.join(', ') || '—'}</p>
        <details style={{ marginTop: 14 }}>
          <summary style={{ cursor: 'pointer', fontSize: 14 }}>Size guide</summary>
          <table className="data" style={{ marginTop: 10, fontSize: 13 }}>
            <thead><tr><th>Size</th><th>Bust</th><th>Waist</th><th>Hip</th></tr></thead>
            <tbody>
              <tr><td>S</td><td>32–34"</td><td>26–28"</td><td>36–38"</td></tr>
              <tr><td>M</td><td>34–36"</td><td>28–30"</td><td>38–40"</td></tr>
              <tr><td>L</td><td>36–38"</td><td>30–32"</td><td>40–42"</td></tr>
              <tr><td>XL</td><td>38–40"</td><td>32–34"</td><td>42–44"</td></tr>
              <tr><td>XXL</td><td>40–42"</td><td>34–36"</td><td>44–46"</td></tr>
            </tbody>
          </table>
          <p className="muted" style={{ fontSize: 12 }}>Between sizes? Pick the larger — every piece is QC-checked on return.</p>
        </details>
      </div>
      <ReviewsSection slug={slug} />
    </div>
  );
}
