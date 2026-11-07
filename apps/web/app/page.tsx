import Link from 'next/link';
import { getCatalog } from '@dressrent/api-client';
import { paise } from '../lib/session';

export const dynamic = 'force-dynamic';
const API = process.env.API_URL ?? 'http://127.0.0.1:8787';

export default async function Home() {
  let items: Awaited<ReturnType<typeof getCatalog>>['items'] = [];
  let failed = false;
  try {
    items = (await getCatalog(API)).items;
  } catch {
    failed = true;
  }
  return (
    <main style={{ padding: 24, maxWidth: 720, margin: '0 auto' }}>
      <h1>DressRent</h1>
      <nav style={{ display: 'flex', gap: 16, marginBottom: 24 }}>
        <Link href="/login">Sign in</Link>
        <Link href="/account">My orders</Link>
      </nav>
      {failed ? <p role="alert">Catalog temporarily unavailable.</p> : null}
      {!failed && items.length === 0 ? <p>No listings available yet.</p> : null}
      <ul style={{ display: 'grid', gap: 16, padding: 0, listStyle: 'none' }}>
        {items.map((l) => (
          <li key={l.listing_id} style={{ border: '1px solid #ccc', padding: 16 }}>
            <h2>{l.category}</h2>
            <p>
              Rent {paise(l.rent_paise)} · Deposit {paise(l.deposit_paise)}
            </p>
            <Link href={`/listing/${l.listing_id}`}>View and book</Link>
          </li>
        ))}
      </ul>
    </main>
  );
}
