'use client';
import { downloadIntent, getMe, listLanding, saveLanding, setLandingStatus, uploadMedia } from '@dressrent/api-client';
import { Button, Input } from '@dressrent/ui';
import Link from 'next/link';
import { useCallback, useEffect, useRef, useState } from 'react';
import { BFF } from '../../../../lib/session';

type Slide = {
  imageId: string;
  preview: string;
  alt: string;
  lineA: string;
  lineB: string;
  kicker: string;
  href: string;
  cta: string;
};
type Tile = { imageId: string; preview: string; label: string; href: string };
type Editorial = { imageId: string; preview: string; alt: string };

const HEROES: Slide[] = [
  { imageId: '', preview: '/landing/hero-lehenga.jpg', alt: 'Ivory silk lehenga in a bright studio', lineA: 'The rental', lineB: 'edit', kicker: 'Occasion 2026', href: '/collections/women', cta: 'Enquire now' },
  { imageId: '', preview: '/landing/hero-sherwani.jpg', alt: 'Ivory sherwani in a stone studio', lineA: 'Groom', lineB: 'and guest', kicker: 'Sherwani edit', href: '/collections/men', cta: 'Explore' },
];
const CATEGORIES: Tile[] = [
  { imageId: '', preview: '/landing/cat-lehenga.jpg', label: 'Lehenga', href: '/collections/lehenga' },
  { imageId: '', preview: '/landing/cat-fusion.jpg', label: 'Fusion wear', href: '/collections/fusion' },
  { imageId: '', preview: '/landing/cat-sherwani.jpg', label: 'Sherwanis', href: '/collections/sherwani' },
  { imageId: '', preview: '/landing/cat-saree.jpg', label: 'Sarees', href: '/collections/saree' },
];
const EDITORIAL: Editorial = { imageId: '', preview: '/landing/editorial-silk.jpg', alt: 'Folded ivory silk and a gold-thread dupatta' };

const text = (value: unknown, fallback: string) => (typeof value === 'string' && value.trim() ? value : fallback);

async function livePreview(imageId: string, fallback: string) {
  if (!imageId) return fallback;
  try {
    const intent = await downloadIntent(BFF, '', imageId);
    return `${BFF}${intent.url}`;
  } catch {
    return fallback;
  }
}

export default function LandingPhotos() {
  const [slides, setSlides] = useState(HEROES);
  const [tiles, setTiles] = useState(CATEGORIES);
  const [editorial, setEditorial] = useState(EDITORIAL);
  const [version, setVersion] = useState(0);
  const [live, setLive] = useState(false);
  const [allowed, setAllowed] = useState(true);
  const [ready, setReady] = useState(false);
  const [busy, setBusy] = useState('');
  const [notice, setNotice] = useState('');
  const [error, setError] = useState('');
  const [focusHero, setFocusHero] = useState<number | null>(null);
  const heroRefs = useRef<Array<HTMLElement | null>>([]);

  useEffect(() => {
    if (focusHero === null) return;
    const card = heroRefs.current[focusHero];
    card?.scrollIntoView({ behavior: 'smooth', block: 'start' });
    const field = card?.querySelector<HTMLInputElement>('input:not([type="file"])');
    field?.focus();
    setFocusHero(null);
  }, [focusHero, slides.length]);

  const load = useCallback(async () => {
    setError('');
    const [me, landing] = await Promise.all([getMe(BFF, ''), listLanding(BFF, '')]);
    setAllowed(me.is_admin || me.permissions.includes('content.manage'));
    const section = landing.sections.find((item) => item.key === 'showcase');
    const payload = section?.payload ?? {};
    const rawSlides = Array.isArray(payload.slides) ? payload.slides : [];
    const rawTiles = Array.isArray(payload.tiles) ? payload.tiles : [];
    const rawEditorial = payload.editorial && typeof payload.editorial === 'object' ? payload.editorial as Record<string, unknown> : {};
    const slideCount = rawSlides.length > 0 ? Math.min(rawSlides.length, 10) : HEROES.length;
    const nextSlides = await Promise.all(Array.from({ length: slideCount }, async (_, index) => {
      const slot = HEROES[index % HEROES.length]!;
      const raw = rawSlides[index] && typeof rawSlides[index] === 'object' ? rawSlides[index] as Record<string, unknown> : {};
      const imageId = typeof raw.image_id === 'string' ? raw.image_id : '';
      return {
        imageId,
        preview: await livePreview(imageId, slot.preview),
        alt: text(raw.alt, slot.alt),
        lineA: text(raw.line_a, slot.lineA),
        lineB: text(raw.line_b, slot.lineB),
        kicker: text(raw.kicker, slot.kicker),
        href: text(raw.href, slot.href),
        cta: text(raw.cta, slot.cta),
      };
    }));
    const nextTiles = await Promise.all(CATEGORIES.map(async (slot, index) => {
      const raw = rawTiles[index] && typeof rawTiles[index] === 'object' ? rawTiles[index] as Record<string, unknown> : {};
      const imageId = typeof raw.image_id === 'string' ? raw.image_id : '';
      return {
        imageId,
        preview: await livePreview(imageId, slot.preview),
        label: text(raw.label, slot.label),
        href: text(raw.href, slot.href),
      };
    }));
    const editorialId = typeof rawEditorial.image_id === 'string' ? rawEditorial.image_id : '';
    setSlides(nextSlides);
    setTiles(nextTiles);
    setEditorial({ imageId: editorialId, preview: await livePreview(editorialId, EDITORIAL.preview), alt: text(rawEditorial.alt, EDITORIAL.alt) });
    setVersion(section?.version ?? 0);
    setLive(section?.status === 'published');
    setReady(true);
  }, []);

  useEffect(() => {
    void load().catch((reason: unknown) => {
      setError(reason instanceof Error ? reason.message : 'The homepage editor could not be opened.');
      setReady(true);
    });
  }, [load]);

  const upload = async (file: File | undefined, apply: (imageId: string, preview: string) => void) => {
    if (!file) return;
    if (!['image/jpeg', 'image/png', 'image/webp'].includes(file.type) || file.size > 10 * 1024 * 1024) {
      setError('Choose a JPEG, PNG, or WebP up to 10 MB.');
      return;
    }
    setBusy('upload');
    setError('');
    setNotice('');
    try {
      const bytes = new Uint8Array(await file.arrayBuffer());
      const imageId = await uploadMedia(BFF, '', 'CATALOG_PUBLIC', bytes, file.type);
      apply(imageId, URL.createObjectURL(file));
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : 'The photo could not be uploaded.');
    } finally {
      setBusy('');
    }
  };

  const publish = async () => {
    const slots = [
      ...slides.map((slide, index) => ({ name: `Hero ${index + 1}`, href: slide.href, texts: [slide.alt, slide.lineA, slide.lineB, slide.kicker, slide.cta] })),
      ...tiles.map((tile) => ({ name: tile.label, href: tile.href, texts: [tile.label] })),
      { name: 'Editorial', href: '/ok', texts: [editorial.alt] },
    ];
    const invalid = slots.find((slot) => slot.texts.some((value) => value.trim().length === 0) || !/^\/(?!\/)\S+$/.test(slot.href.trim()) && !slot.href.trim().startsWith('https://'));
    if (invalid && invalid.name !== 'Editorial') {
      setError(`${invalid.name} needs its text and a link that starts with / or https://.`);
      return;
    }
    if (!editorial.alt.trim()) {
      setError('The editorial photo needs a short description.');
      return;
    }
    setBusy('save');
    setError('');
    setNotice('');
    const payload = {
      slides: slides.map((slide) => ({
        ...(slide.imageId ? { image_id: slide.imageId } : {}),
        alt: slide.alt.trim(),
        line_a: slide.lineA.trim(),
        line_b: slide.lineB.trim(),
        kicker: slide.kicker.trim(),
        href: slide.href.trim(),
        cta: slide.cta.trim(),
      })),
      tiles: tiles.map((tile) => ({
        ...(tile.imageId ? { image_id: tile.imageId } : {}),
        label: tile.label.trim(),
        href: tile.href.trim(),
      })),
      editorial: {
        ...(editorial.imageId ? { image_id: editorial.imageId } : {}),
        alt: editorial.alt.trim(),
      },
    };
    const site = window.location.hostname === 'localhost' || window.location.hostname === '127.0.0.1'
      ? 'http://127.0.0.1:3100'
      : 'https://outfixx.com';
    const page = window.open(site, '_blank');
    try {
      await saveLanding(BFF, '', 'showcase', payload, version);
      await setLandingStatus(BFF, '', 'showcase', 'published');
      await load();
      try { page?.location.replace(`${site}/?shown=${Date.now()}`); } catch { /* the landing page is already open */ }
      setNotice('The customer homepage is showing these photos.');
    } catch (reason) {
      const code = reason instanceof Error ? reason.message : 'FAILED';
      setError(code === 'FORBIDDEN' ? 'You need permission to change the homepage.' : code === 'VERSION_CONFLICT_OR_INVALID' ? 'Those details could not be published. Check the text and links, then try again.' : 'The homepage could not be published.');
    } finally {
      setBusy('');
    }
  };

  return (
    <div className="mx-auto grid max-w-5xl gap-8">
      <header className="flex flex-wrap items-end justify-between gap-4">
        <div>
          <p className="text-xs tracking-[0.18em] text-muted-foreground uppercase">Landing & showcase</p>
          <h1 className="mt-1 text-2xl font-semibold">Homepage photos</h1>
          <p className="mt-2 max-w-xl text-sm text-muted-foreground">
            Each picture below is the one on the site now. Choose a JPEG, PNG, or WebP up to 10 MB. The current photo stays until you show it on the site.
          </p>
        </div>
        <Button disabled={!ready || !allowed || busy !== ''} onClick={() => void publish()}>
          {busy === 'save' ? 'Opening…' : 'Show on the site'}
        </Button>
      </header>
      {error ? <p role="alert" className="text-sm text-destructive">{error}</p> : null}
      {notice ? <p role="status" className="text-sm">{notice}</p> : null}
      {!allowed ? <p className="text-sm text-destructive">You need permission to change the homepage.</p> : null}
      <p className="text-sm text-muted-foreground">{ready ? (live ? 'These photos are live on the customer site.' : 'Nothing has been published from this editor yet. The site is still using its original photos.') : 'Opening the photos…'}</p>

      <section className="grid gap-4" aria-label="Hero photos">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <h2 className="text-lg font-medium">Hero</h2>
          <Button
            variant="outline"
            size="sm"
            disabled={!allowed || busy !== '' || slides.length >= 10}
            onClick={() => {
              if (slides.length >= 10) return;
              setFocusHero(slides.length);
              setSlides((current) => current.length >= 10 ? current : [...current, { ...(current[0] ?? HEROES[0]!), imageId: '', preview: HEROES[0]!.preview }]);
            }}
          >
            Add hero photo
          </Button>
        </div>
        <div className="grid gap-4 lg:grid-cols-2">
          {slides.map((slide, index) => (
            <article
              key={index}
              ref={(node) => { heroRefs.current[index] = node; }}
              className="grid min-w-0 scroll-mt-6 gap-3 rounded-md border border-border bg-card p-4"
            >
              <img src={slide.preview} alt="" className="aspect-[16/10] w-full rounded-md object-cover" />
              <label className="min-w-0 text-sm">
                <span className="sr-only">Hero {index + 1} photo</span>
                <input
                  className="block w-full max-w-full"
                  type="file"
                  accept="image/jpeg,image/png,image/webp"
                  disabled={!allowed || busy !== ''}
                  onChange={(event) => {
                    const file = event.target.files?.[0];
                    event.target.value = '';
                    void upload(file, (imageId, preview) => setSlides((current) => current.map((item, itemIndex) => itemIndex === index ? { ...item, imageId, preview } : item)));
                  }}
                />
              </label>
              <label className="grid min-w-0 gap-1 text-xs text-muted-foreground">First line<Input className="min-w-0" maxLength={40} value={slide.lineA} onChange={(event) => setSlides((current) => current.map((item, itemIndex) => itemIndex === index ? { ...item, lineA: event.target.value } : item))} /></label>
              <label className="grid min-w-0 gap-1 text-xs text-muted-foreground">Second line<Input className="min-w-0" maxLength={40} value={slide.lineB} onChange={(event) => setSlides((current) => current.map((item, itemIndex) => itemIndex === index ? { ...item, lineB: event.target.value } : item))} /></label>
              <label className="grid min-w-0 gap-1 text-xs text-muted-foreground">Small line<Input className="min-w-0" maxLength={48} value={slide.kicker} onChange={(event) => setSlides((current) => current.map((item, itemIndex) => itemIndex === index ? { ...item, kicker: event.target.value } : item))} /></label>
              <label className="grid min-w-0 gap-1 text-xs text-muted-foreground">Button<Input className="min-w-0" maxLength={32} value={slide.cta} onChange={(event) => setSlides((current) => current.map((item, itemIndex) => itemIndex === index ? { ...item, cta: event.target.value } : item))} /></label>
              <label className="grid min-w-0 gap-1 text-xs text-muted-foreground">Link<Input className="min-w-0" maxLength={200} value={slide.href} onChange={(event) => setSlides((current) => current.map((item, itemIndex) => itemIndex === index ? { ...item, href: event.target.value } : item))} /></label>
              <label className="grid min-w-0 gap-1 text-xs text-muted-foreground">Photo description<Input className="min-w-0" maxLength={160} value={slide.alt} onChange={(event) => setSlides((current) => current.map((item, itemIndex) => itemIndex === index ? { ...item, alt: event.target.value } : item))} /></label>
              {slide.imageId ? <button type="button" className="justify-self-start text-xs underline" onClick={() => setSlides((current) => current.map((item, itemIndex) => itemIndex === index ? { ...item, imageId: '', preview: HEROES[index % HEROES.length]!.preview } : item))}>Use the original photo</button> : null}
              {slides.length > 1 ? <button type="button" className="justify-self-start text-xs underline" onClick={() => setSlides((current) => current.filter((_, itemIndex) => itemIndex !== index))}>Remove</button> : null}
            </article>
          ))}
        </div>
      </section>

      <section className="grid gap-4" aria-label="Category photos">
        <h2 className="text-lg font-medium">Categories</h2>
        <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
          {tiles.map((tile, index) => (
            <article key={CATEGORIES[index]!.preview} className="grid min-w-0 gap-3 overflow-hidden rounded-md border border-border bg-card p-4">
              <img src={tile.preview} alt="" className="aspect-[3/4] w-full rounded-md object-cover" />
              <label className="min-w-0 text-sm">
                <span className="sr-only">{tile.label} photo</span>
                <input
                  className="block w-full max-w-full"
                  type="file"
                  accept="image/jpeg,image/png,image/webp"
                  disabled={!allowed || busy !== ''}
                  onChange={(event) => {
                    const file = event.target.files?.[0];
                    event.target.value = '';
                    void upload(file, (imageId, preview) => setTiles((current) => current.map((item, itemIndex) => itemIndex === index ? { ...item, imageId, preview } : item)));
                  }}
                />
              </label>
              <label className="grid min-w-0 gap-1 text-xs text-muted-foreground">Label<Input className="min-w-0" maxLength={32} value={tile.label} onChange={(event) => setTiles((current) => current.map((item, itemIndex) => itemIndex === index ? { ...item, label: event.target.value } : item))} /></label>
              <label className="grid min-w-0 gap-1 text-xs text-muted-foreground">Link<Input className="min-w-0" maxLength={200} value={tile.href} onChange={(event) => setTiles((current) => current.map((item, itemIndex) => itemIndex === index ? { ...item, href: event.target.value } : item))} /></label>
              {tile.imageId ? <button type="button" className="justify-self-start text-xs underline" onClick={() => setTiles((current) => current.map((item, itemIndex) => itemIndex === index ? { ...item, imageId: '', preview: CATEGORIES[index]!.preview } : item))}>Use the original photo</button> : null}
            </article>
          ))}
        </div>
      </section>

      <section className="grid min-w-0 max-w-xl gap-3" aria-label="Editorial photo">
        <h2 className="text-lg font-medium">Editorial</h2>
        <img src={editorial.preview} alt="" className="aspect-[16/9] w-full rounded-md object-cover" />
        <label className="min-w-0 text-sm">
          <span className="sr-only">Editorial photo</span>
          <input
            className="block w-full max-w-full"
            type="file"
            accept="image/jpeg,image/png,image/webp"
            disabled={!allowed || busy !== ''}
            onChange={(event) => {
              const file = event.target.files?.[0];
              event.target.value = '';
              void upload(file, (imageId, preview) => setEditorial((current) => ({ ...current, imageId, preview })));
            }}
          />
        </label>
        <label className="grid min-w-0 gap-1 text-xs text-muted-foreground">Photo description<Input className="min-w-0" maxLength={160} value={editorial.alt} onChange={(event) => setEditorial((current) => ({ ...current, alt: event.target.value }))} /></label>
        {editorial.imageId ? <button type="button" className="justify-self-start text-xs underline" onClick={() => setEditorial((current) => ({ ...current, imageId: '', preview: EDITORIAL.preview }))}>Use the original photo</button> : null}
      </section>
      <p className="text-sm text-muted-foreground">The JSON desk is still available under <Link href="/content" className="underline">Content</Link>.</p>
    </div>
  );
}
