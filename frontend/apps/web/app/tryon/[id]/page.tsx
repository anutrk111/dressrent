import { notFound } from 'next/navigation';
import { SiteHeader } from '../../../components/site-header';
import { LookDetail } from '../../../components/look-detail';
import { getLook } from '../../../lib/looks';
import { siteLooks } from '../../../lib/published-looks';

export default async function LookPage({ params }: { params: Promise<{ id: string }> }) {
  const { id } = await params;
  const look = getLook(id, await siteLooks());
  if (!look) notFound();
  return (
    <>
      <SiteHeader />
      <main>
        <LookDetail look={look} />
      </main>
    </>
  );
}
