'use client';
import Image from 'next/image';
import Link from 'next/link';
import { useEffect, useState, type FormEvent } from 'react';

const SLIDES = [
  {
    src: '/landing/hero-lehenga.jpg',
    alt: 'Ivory silk lehenga in a bright studio',
    lines: ['The rental', 'edit'],
    line: 'Occasion 2026',
    href: '/collections/women',
    cta: 'Enquire now',
  },
  {
    src: '/landing/hero-sherwani.jpg',
    alt: 'Ivory sherwani in a stone studio',
    lines: ['Groom', 'and guest'],
    line: 'Sherwani edit',
    href: '/collections/men',
    cta: 'Explore',
  },
];

const TILES = [
  { id: 'women', href: '/collections/lehenga', src: '/landing/cat-lehenga.jpg', label: 'Lehenga' },
  { id: 'fusion', href: '/collections/fusion', src: '/landing/cat-fusion.jpg', label: 'Fusion wear' },
  { id: 'men', href: '/collections/sherwani', src: '/landing/cat-sherwani.jpg', label: 'Sherwanis' },
  { id: 'occasion', href: '/collections/saree', src: '/landing/cat-saree.jpg', label: 'Sarees' },
];

export type PublishedShowcase = {
  slides?: Array<{ image_url?: string; alt?: string; line_a?: string; line_b?: string; kicker?: string; href?: string; cta?: string }>;
  tiles?: Array<{ image_url?: string; label?: string; href?: string }>;
  editorial?: { image_url?: string; alt?: string };
};

const STEPS = [
  { title: 'Choose the night', body: 'Piece, city and dates. The hold follows the server clock.' },
  { title: 'Reserve', body: 'A refundable deposit holds the unit until capture is confirmed.' },
  { title: 'Wear', body: 'Identity is checked after payment, before the outfit leaves.' },
  { title: 'Return', body: 'Bring it back in the booked window. The deposit settles then.' },
];

function siteLink(value: string | undefined, fallback: string) {
  if (!value) return fallback;
  if (value.startsWith('/') && !value.startsWith('//') && !value.includes('\\')) return value;
  if (value.startsWith('https://')) return value;
  return fallback;
}

function Cover({ src, alt, className, priority, sizes }: { src: string; alt: string; className: string; priority?: boolean; sizes: string }) {
  if (src.startsWith('http://') || src.startsWith('https://')) {
    return <img src={src} alt={alt} className={`absolute inset-0 size-full ${className}`} />;
  }
  return <Image src={src} alt={alt} fill priority={priority} sizes={sizes} className={className} />;
}

export function HomeLanding({ showcase }: { showcase?: PublishedShowcase | null }) {
  const [index, setIndex] = useState(0);
  const slides = showcase?.slides?.length
    ? showcase.slides.map((published, position) => {
      const slot = SLIDES[position % SLIDES.length]!;
      return {
        src: published.image_url || slot.src,
        alt: published.alt || slot.alt,
        lines: [published.line_a || slot.lines[0], published.line_b || slot.lines[1]] as [string, string],
        line: published.kicker || slot.line,
        href: siteLink(published.href, slot.href),
        cta: published.cta || slot.cta,
      };
    })
    : SLIDES;
  const tiles = TILES.map((slot, position) => {
    const published = showcase?.tiles?.[position];
    if (!published) return slot;
    return { ...slot, src: published.image_url || slot.src, label: published.label || slot.label, href: siteLink(published.href, slot.href) };
  });
  const editorial = {
    src: showcase?.editorial?.image_url || '/landing/editorial-silk.jpg',
    alt: showcase?.editorial?.alt || 'Folded ivory silk and a gold-thread dupatta',
  };

  useEffect(() => {
    const timer = setInterval(() => setIndex((i) => (i + 1) % slides.length), 7000);
    return () => clearInterval(timer);
  }, [slides.length]);

  const active = index % slides.length;
  const slide = slides[active]!;

  return (
    <>
      <section className="relative z-10 min-h-[calc(100svh-6.25rem)] bg-[#1a1a1a] text-white" aria-roledescription="carousel" aria-label="Season highlights">
        {slides.map((s, i) => (
          <Cover
            key={`${i}-${s.src}`}
            src={s.src}
            alt={s.alt}
            priority={i === 0}
            sizes="100vw"
            className={`object-cover object-[center_20%] transition-opacity duration-700 ${i === active ? 'opacity-100' : 'opacity-0'}`}
          />
        ))}
        <div className="pointer-events-none absolute inset-0 bg-gradient-to-b from-black/55 via-black/10 to-black/35" />
        <button
          type="button"
          aria-label="Previous slide"
          className="absolute top-1/2 left-3 z-10 -translate-y-1/2 p-2 text-2xl text-white/90"
          onClick={() => setIndex((i) => (i - 1 + slides.length) % slides.length)}
        >
          ‹
        </button>
        <button
          type="button"
          aria-label="Next slide"
          className="absolute top-1/2 right-3 z-10 -translate-y-1/2 p-2 text-2xl text-white/90"
          onClick={() => setIndex((i) => (i + 1) % slides.length)}
        >
          ›
        </button>
        <div className="absolute bottom-[14%] left-8 z-10 sm:left-16">
          <h1 className="text-4xl leading-[0.95] font-light tracking-[0.12em] uppercase sm:text-6xl">
            {slide.lines.map((line) => (
              <span key={line} className="block">{line}</span>
            ))}
            <span className="mt-4 block text-[0.42em] tracking-[0.22em]">{slide.line}</span>
          </h1>
          <Link href={slide.href} className="mt-8 inline-block bg-white px-7 py-3.5 text-[11px] tracking-[0.22em] text-[#1a1a1a] uppercase">
            {slide.cta}
          </Link>
        </div>
        <div className="absolute right-8 bottom-6 z-10 flex gap-2">
          {slides.map((s, i) => (
            <button
              key={`${i}-${s.src}`}
              type="button"
              aria-label={`Go to slide ${i + 1}`}
              aria-current={i === active ? 'true' : undefined}
              className={`size-2 rounded-full border border-white ${i === active ? 'bg-white' : 'bg-transparent'}`}
              onClick={() => setIndex(i)}
            />
          ))}
        </div>
      </section>

      <div>
        <section className="sticky top-0 z-0 bg-white px-6 pt-28 pb-16 text-center text-[#2a2a2a]">
          <h2 className="font-[family-name:var(--font-display)] text-[2rem] font-medium tracking-[0.22em] sm:text-4xl">CURATED THIS SEASON</h2>
          <p className="mx-auto mt-4 max-w-md text-sm leading-6 text-[#8a8a8a]">
            Classic silhouettes from the Raipur atelier, reserved by the night and returned in the same condition.
          </p>
        </section>

        <section id="the-edit" className="relative z-10 grid grid-cols-2 md:grid-cols-4" aria-label="Categories">
          {tiles.map((tile) => (
            <Link key={tile.id} id={tile.id} href={tile.href} className="group relative block aspect-[3/4] overflow-hidden bg-[#111]">
              <Cover src={tile.src} alt="" sizes="(min-width: 768px) 25vw, 50vw" className="object-cover transition-transform duration-700 group-hover:scale-[1.03]" />
              <span className="absolute inset-x-0 bottom-[16%] text-center text-[12px] tracking-[0.28em] text-white uppercase">{tile.label}</span>
            </Link>
          ))}
        </section>
      </div>

      <div>
        <section className="sticky top-0 z-0 flex min-h-[70vh] flex-col items-center justify-center bg-white px-6 py-24 text-center" aria-label="Atelier">
          <p className="mx-auto max-w-2xl font-[family-name:var(--font-display)] text-2xl leading-snug text-[#1a1a1a] sm:text-3xl">
            “Each piece is held for one night — worn, returned, and ready for the next occasion.”
          </p>
          <p className="mt-8 text-[11px] tracking-[0.42em] text-[#1a1a1a]">OUTFIX</p>
        </section>

        <section className="relative z-10" aria-label="Silk">
        <div className="relative h-[52vw] max-h-[560px] min-h-[280px]">
          <Cover src={editorial.src} alt={editorial.alt} sizes="100vw" className="object-cover" />
          <div className="absolute inset-0 bg-black/25" />
          <div className="absolute inset-0 flex flex-col items-start justify-end p-8 text-white sm:p-16">
            <p className="text-[11px] tracking-[0.32em] uppercase">Raipur</p>
            <h2 className="mt-3 text-4xl font-light tracking-[0.12em] uppercase sm:text-5xl">Dress. Rent. Repeat.</h2>
            <Link href="/login" className="mt-6 inline-block bg-white px-7 py-3.5 text-[11px] tracking-[0.22em] text-[#1a1a1a] uppercase">
              Book a hold
            </Link>
          </div>
        </div>
        </section>
      </div>

      <section className="relative z-10 bg-white px-6 py-20" aria-label="How a rental works">
        <h2 className="text-center font-[family-name:var(--font-display)] text-3xl tracking-[0.18em]">THE RENTAL</h2>
        <ol className="mx-auto mt-14 grid max-w-5xl gap-10 sm:grid-cols-2 lg:grid-cols-4">
          {STEPS.map((step, i) => (
            <li key={step.title} className="text-center">
              <p className="text-[11px] tracking-[0.28em] text-[#9a9a9a]">0{i + 1}</p>
              <h3 className="mt-3 font-[family-name:var(--font-display)] text-2xl">{step.title}</h3>
              <p className="mt-3 text-sm leading-6 text-[#6b6b6b]">{step.body}</p>
            </li>
          ))}
        </ol>
      </section>
    </>
  );
}

const FOOTER_COLUMNS = [
  {
    title: 'The edit',
    links: [
      ['Women', '/collections/women'],
      ['Men', '/collections/men'],
      ['Lehengas', '/collections/lehenga'],
      ['Sarees', '/collections/saree'],
      ['Sherwanis', '/collections/sherwani'],
      ['Fusion wear', '/collections/fusion'],
    ],
  },
  {
    title: 'The house',
    links: [
      ['Couture', '/collections/couture'],
      ['New arrivals', '/collections/new'],
      ['Occasion', '/collections/occasion'],
      ['Bridal', '/collections/bridal'],
      ['Festive', '/collections/festive'],
      ['Virtual try-on', '/tryon'],
    ],
  },
  {
    title: 'Visit',
    links: [
      ['Orders', '/account'],
      ['Saved', '/saved'],
      ['Search', '/search'],
      ['List your clothes', '/list-your-clothes'],
      ['Sign in', '/login'],
    ],
  },
] as const;

export function SiteFooter() {
  const [email, setEmail] = useState('');
  const [agreed, setAgreed] = useState(false);
  const [joined, setJoined] = useState(false);

  function join(event: FormEvent) {
    event.preventDefault();
    if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email) || !agreed) return;
    setJoined(true);
  }

  return (
    <footer className="bg-[#f6f3ee] px-6 pt-16 text-[#1a1a1a]">
      <div className="mx-auto grid max-w-6xl gap-14 lg:grid-cols-[minmax(0,18rem)_1fr] lg:gap-20">
        <div>
          <p className="max-w-xs text-sm leading-6">
            Sign up for the next Raipur edit. New pieces, fitting days, and holds.
          </p>
          {joined ? (
            <p className="mt-8 text-sm">Thank you. You are noted for the next Raipur edit.</p>
          ) : (
            <form onSubmit={join} className="mt-8">
              <div className="flex items-end gap-4 border-b border-[#cfc8be] pb-2">
                <label className="sr-only" htmlFor="footer-email">Your email</label>
                <input
                  id="footer-email"
                  type="email"
                  required
                  value={email}
                  onChange={(event) => setEmail(event.target.value)}
                  placeholder="Your email"
                  className="min-w-0 flex-1 bg-transparent text-sm outline-none placeholder:text-[#9a938a]"
                />
                <button type="submit" className="shrink-0 text-sm text-[#6d675f]">
                  Sign up —
                </button>
              </div>
              <label className="mt-4 flex items-start gap-2 text-sm">
                <input
                  type="checkbox"
                  checked={agreed}
                  onChange={(event) => setAgreed(event.target.checked)}
                  required
                  className="mt-1"
                />
                <span>I agree to hear about new edits.</span>
              </label>
            </form>
          )}
          <p className="mt-10 text-sm">Raipur atelier</p>
          <Link href="/login" className="mt-1 inline-block text-sm underline underline-offset-4">
            Book a hold
          </Link>
        </div>
        <div className="grid gap-10 sm:grid-cols-3">
          {FOOTER_COLUMNS.map((column) => (
            <nav key={column.title} aria-label={column.title}>
              <h2 className="text-[12px] font-medium tracking-[0.18em] uppercase">{column.title}</h2>
              <ul className="mt-5 space-y-3 text-sm text-[#3c3c3c]">
                {column.links.map(([label, href]) => (
                  <li key={href}>
                    <Link href={href} className="hover:underline">{label}</Link>
                  </li>
                ))}
              </ul>
            </nav>
          ))}
        </div>
      </div>
      <div className="mx-auto mt-16 flex max-w-6xl flex-col gap-3 border-t border-[#e3ddd4] py-5 text-xs text-[#6d675f] sm:flex-row sm:items-center sm:justify-between">
        <p>© {new Date().getFullYear()} Outfix</p>
        <p>Occasion wear, on rent. Raipur.</p>
      </div>
      <Image src="/brand/outfix-logo-black.png" alt="" width={1054} height={241} className="mx-auto h-16 w-auto py-8 opacity-80 sm:h-20" />
    </footer>
  );
}
