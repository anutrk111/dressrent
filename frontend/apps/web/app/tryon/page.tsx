'use client';
import { SiteHeader } from '../../components/site-header';
import { TryonCatalog } from '../../components/tryon-catalog';

export default function TryonPage() {
  return (
    <>
      <SiteHeader />
      <main>
        <TryonCatalog />
      </main>
    </>
  );
}
