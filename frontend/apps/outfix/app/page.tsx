import { api, imgUrl } from '../lib/api';
import { inr } from '../lib/format';
import Link from 'next/link';
import Image from 'next/image';
import AddToCart from './add-to-cart';
import type { Product } from '../lib/api';

export const dynamic = 'force-dynamic';

function ProductCard({ p }: { p: Product }) {
  return (
    <Link href={`/product/${p.slug}`} className="card">
      <Image src={imgUrl(p.thumbnail)} alt={p.name} width={400} height={533} unoptimized />
      <div className="body">
        <span className="cat">{p.category_name ?? 'Ethnic'}</span>
        <h3>{p.name}</h3>
        <div className="price">
          {inr(p.rental_price_4day_paise)}
          <span className="mrp">{inr(p.retail_price_paise)}</span>
          <span className="muted"> /4 days</span>
        </div>
        <span className="deposit">+ {inr(p.security_deposit_paise)} refundable deposit</span>
        <AddToCart product={p} compact />
      </div>
    </Link>
  );
}

export default async function Home() {
  const [{ products }, { categories }] = await Promise.all([api.catalog(), api.categories()]);
  const featured = products.filter(p => p.is_featured).slice(0, 8);
  const rest = products.filter(p => !p.is_featured);
  return (
    <>
      <section className="hero hero-banner">
        <div className="hero-bg" style={{ backgroundImage: "url(/assets/banners/hero-0.png)" }} />
        <div className="hero-inner">
        <h1>Rent the occasion, not the outfit.</h1>
        <p>Designer lehengas, gowns and ethnic wear — delivered to your door, worn for your event, collected and refreshed. Your deposit comes straight back.</p>
        <Link href="/catalog" className="btn">Explore rentals</Link>
        </div>
      </section>
      <section className="section">
        <h2>Shop by occasion</h2>
        <p className="sub">Every piece is dry-cleaned, altered and quality-checked between rentals.</p>
        <div className="cat-grid">
          {categories.map((c: { id: string; name: string; slug: string }) => (
            <Link key={c.id} href={`/catalog?category=${c.slug}`} className="cat-card">
              <Image src={`/assets/banners/cat-${c.slug}.jpg`} alt={c.name} width={400} height={300} unoptimized />
              <span>{c.name}</span>
            </Link>
          ))}
        </div>
      </section>
      <section className="section">
        <h2>Trending this season</h2>
        <p className="sub">{products.length} styles available for rent</p>
        <div className="grid">{featured.map(p => <ProductCard key={p.id} p={p} />)}</div>
      </section>
      {rest.length > 0 && (
        <section className="section">
          <h2>More styles</h2>
          <div className="grid">{rest.slice(0, 8).map(p => <ProductCard key={p.id} p={p} />)}</div>
        </section>
      )}
      <section className="section banner-strip">
        {[['mb-ethnic.jpg','Ethnic'],['mb-western.jpg','Western'],['mb-premium.jpg','Premium'],['mb-offer.jpg','Offers']].map(([f,t]) => (
          <div key={f} className="banner-item">
            <Image src={`/assets/banners/${f}`} alt={t} width={600} height={240} unoptimized />
            <span>{t}</span>
          </div>
        ))}
      </section>
      <section className="section">
        <h2>How renting works</h2>
        <div className="steps">
          <div className="step"><h3>1 · Pick your dates</h3><p>Choose a 4 or 8 day rental window around your event. We handle delivery 1–2 days before.</p></div>
          <div className="step"><h3>2 · We deliver & alter</h3><p>A tailor adjusts the fit before dispatch. Track every step from booking to return.</p></div>
          <div className="step"><h3>3 · Wear & enjoy</h3><p>Rent from a fraction of retail. Your refundable security deposit is held, not spent.</p></div>
          <div className="step"><h3>4 · We collect & refund</h3><p>Reverse pickup, QC inspection, then your deposit is refunded minus any documented damage.</p></div>
        </div>
      </section>
    </>
  );
}
