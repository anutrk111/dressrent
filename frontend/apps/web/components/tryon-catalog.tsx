'use client';
import { LookGrid } from './look-grid';
import { useShop } from './shop';

export function TryonCatalog() {
  const { looks } = useShop();
  return <LookGrid title="Virtual try-on" looks={looks} />;
}
