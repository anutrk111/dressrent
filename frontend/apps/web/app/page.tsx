import { getCatalog, getPublicLanding } from '@dressrent/api-client';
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
  let sections: Record<string, Record<string, unknown>> = {};
  try {
    sections = (await getPublicLanding(API)).sections;
  } catch {
    sections = {};
  }
  const hero = sections.hero as { heading?: string; subheading?: string; cta_label?: string; cta_href?: string } | undefined;
  const announcement = sections.announcement as { text?: string } | undefined;
  return (
    <>
      <SiteHeader />
      <main>
        {announcement?.text ? (
          <div className="border-b border-border bg-primary/5 px-4 py-2 text-center text-sm">{announcement.text}</div>
        ) : null}
        {hero?.heading ? (
          <section className="border-b border-border px-4 py-10 text-center">
            <h1 className="text-3xl font-semibold">{hero.heading}</h1>
            {hero.subheading ? <p className="mt-2 text-muted-foreground">{hero.subheading}</p> : null}
            {hero.cta_label && hero.cta_href ? (
              <a href={hero.cta_href} className="mt-4 inline-block rounded-md bg-primary px-4 py-2 text-sm font-medium text-primary-foreground">{hero.cta_label}</a>
            ) : null}
          </section>
        ) : null}
        <CatalogBrowser items={items} failed={failed} />
      </main>
    </>
  );
}
