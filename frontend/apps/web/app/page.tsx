import { getPublicLanding } from '@dressrent/api-client';
import { HomeLanding, SiteFooter, type PublishedShowcase } from '../components/home-landing';
import { BrandIntro } from '../components/brand-intro';
import { SiteHeader } from '../components/site-header';

export const dynamic = 'force-dynamic';
const API = process.env.API_URL ?? 'http://127.0.0.1:8787';

function absoluteMedia(api: string, url: unknown) {
  if (typeof url !== 'string' || url.length === 0) return undefined;
  if (url.startsWith('https://') || url.startsWith('http://')) return url;
  if (url.startsWith('/')) return `${api.replace(/\/$/, '')}${url}`;
  return undefined;
}

function textField(value: unknown) {
  return typeof value === 'string' && value.trim() ? value : undefined;
}

function publishedShowcase(api: string, raw: unknown): PublishedShowcase | null {
  if (!raw || typeof raw !== 'object') return null;
  const section = raw as Record<string, unknown>;
  const slides = Array.isArray(section.slides)
    ? section.slides.flatMap((item) => {
      if (!item || typeof item !== 'object') return [];
      const slide = item as Record<string, unknown>;
      return [{ image_url: absoluteMedia(api, slide.image_url), alt: textField(slide.alt), line_a: textField(slide.line_a), line_b: textField(slide.line_b), kicker: textField(slide.kicker), href: textField(slide.href), cta: textField(slide.cta) }];
    })
    : undefined;
  const tiles = Array.isArray(section.tiles)
    ? section.tiles.flatMap((item) => {
      if (!item || typeof item !== 'object') return [];
      const tile = item as Record<string, unknown>;
      return [{ image_url: absoluteMedia(api, tile.image_url), label: textField(tile.label), href: textField(tile.href) }];
    })
    : undefined;
  const editorialRaw = section.editorial && typeof section.editorial === 'object' ? section.editorial as Record<string, unknown> : null;
  return {
    slides,
    tiles,
    editorial: editorialRaw ? { image_url: absoluteMedia(api, editorialRaw.image_url), alt: textField(editorialRaw.alt) } : undefined,
  };
}

export default async function Home() {
  let showcase: PublishedShowcase | null = null;
  try {
    showcase = publishedShowcase(API, (await getPublicLanding(API)).sections.showcase);
  } catch {
    showcase = null;
  }
  return (
    <div className="relative bg-white text-[#1c1c1c]">
      <SiteHeader />
      <BrandIntro />
      <main>
        <HomeLanding showcase={showcase} />
      </main>
      <SiteFooter />
    </div>
  );
}
