'use client';
import { useSearchParams } from 'next/navigation';
import { Suspense } from 'react';
import { SiteFooter } from '../../components/home-landing';
import { LookGrid } from '../../components/look-grid';
import { SiteHeader } from '../../components/site-header';
import { searchLooks } from '../../lib/looks';
import { useShop } from '../../components/shop';

function Results() {
  const query = useSearchParams().get('q') ?? '';
  const { looks } = useShop();
  return <LookGrid title={query ? `“${query}”` : 'Search'} looks={searchLooks(query, looks)} empty="No looks match that search." />;
}

export default function SearchPage() {
  return (
    <>
      <SiteHeader />
      <main>
        <Suspense>
          <Results />
        </Suspense>
      </main>
      <SiteFooter />
    </>
  );
}
