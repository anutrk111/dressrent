import { notFound } from 'next/navigation';
import { SiteFooter } from '../../../components/home-landing';
import { LookGrid } from '../../../components/look-grid';
import { SiteHeader } from '../../../components/site-header';
import { getCollection, looksIn } from '../../../lib/looks';
import { siteLooks } from '../../../lib/published-looks';

export default async function CollectionPage({ params }: { params: Promise<{ slug: string }> }) {
  const { slug } = await params;
  const collection = getCollection(slug);
  if (!collection) notFound();
  const looks = looksIn(slug, await siteLooks());
  return (
    <>
      <SiteHeader />
      <main>
        <LookGrid title={collection.title} looks={looks} />
      </main>
      <SiteFooter />
    </>
  );
}
