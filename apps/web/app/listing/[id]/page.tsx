import { getListing } from '@dressrent/api-client';
import { SiteHeader } from '../../../components/site-header';
import { ListingDetailClient } from '../../../components/listing-detail';

export const dynamic = 'force-dynamic';
const API = process.env.API_URL ?? 'http://127.0.0.1:8787';

export default async function ListingPage({ params }: { params: Promise<{ id: string }> }) {
  const { id } = await params;
  let detail = null;
  let failed = false;
  try {
    detail = (await getListing(API, id)).detail;
  } catch {
    failed = true;
  }
  return (
    <>
      <SiteHeader />
      <main className="mx-auto max-w-4xl px-4 py-8">
        <ListingDetailClient detail={detail} failed={failed} listingId={id} />
      </main>
    </>
  );
}
