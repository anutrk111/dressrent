import { getCatalog } from '@dressrent/api-client';
import { CatalogBrowser } from '../components/catalog-browser';
import { SiteHeader } from '../components/site-header';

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
    <>
      <SiteHeader />
      <main>
        <CatalogBrowser items={items} failed={failed} />
      </main>
    </>
  );
}
