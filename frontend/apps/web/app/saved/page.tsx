'use client';
import { SiteFooter } from '../../components/home-landing';
import { LookGrid } from '../../components/look-grid';
import { SiteHeader } from '../../components/site-header';
import { useShop } from '../../components/shop';
export default function SavedPage() {
  const { ready, saved, looks: catalog } = useShop();
  const looks = catalog.filter((look) => saved.includes(look.id));
  return (
    <>
      <SiteHeader />
      <main>
        {ready ? <LookGrid title="Saved" looks={looks} empty="You have not saved a look yet." /> : <div className="min-h-[40vh]" />}
      </main>
      <SiteFooter />
    </>
  );
}
