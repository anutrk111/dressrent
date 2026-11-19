'use client';
import Image from 'next/image';
import Link from 'next/link';
import { usePathname, useRouter } from 'next/navigation';
import { FormEvent, useEffect, useLayoutEffect, useState } from 'react';
import { searchLooks } from '../lib/looks';
import { useShop } from './shop';

const DEPARTMENTS = [
  { href: '/collections/couture', label: 'Couture' },
  { href: '/collections/men', label: 'Menswear' },
  { href: '/collections/occasion', label: 'Occasion' },
];

type MegaKey = 'new' | 'women' | 'men' | 'occasion' | 'orders';

const RAIL: { href: string; label: string; mega?: MegaKey }[] = [
  { href: '/tryon', label: 'Virtual try-on' },
  { href: '/collections/new', label: 'New arrivals', mega: 'new' },
  { href: '/collections/women', label: 'Women', mega: 'women' },
  { href: '/collections/men', label: 'Men', mega: 'men' },
  { href: '/collections/occasion', label: 'Occasion', mega: 'occasion' },
  { href: '/account', label: 'Orders', mega: 'orders' },
];

type MegaLink = { label: string; href: string };
type Mega = {
  columns: { title: string; links: MegaLink[] }[];
  images: { src: string; alt: string; href: string }[];
};

const MEGAS: Record<MegaKey, Mega> = {
  new: {
    columns: [
      { title: 'Just in', links: [
        { label: 'This week', href: '/collections/new' },
        { label: 'Festive 2026', href: '/collections/festive' },
        { label: 'View all', href: '/collections/new' },
      ] },
      { title: 'Women', links: [
        { label: 'Lehenga', href: '/collections/lehenga' },
        { label: 'Saree', href: '/collections/saree' },
        { label: 'Fusion wear', href: '/collections/fusion' },
        { label: 'View all', href: '/collections/women' },
      ] },
      { title: 'Men', links: [
        { label: 'Sherwani', href: '/collections/sherwani' },
        { label: 'Bandhgala', href: '/collections/bandhgala' },
        { label: 'View all', href: '/collections/men' },
      ] },
    ],
    images: [
      { src: '/landing/hero-lehenga.jpg', alt: 'Ivory lehenga', href: '/collections/lehenga' },
      { src: '/landing/cat-fusion.jpg', alt: 'Ivory fusion gown', href: '/collections/fusion' },
      { src: '/landing/hero-sherwani.jpg', alt: 'Ivory sherwani', href: '/collections/sherwani' },
    ],
  },
  women: {
    columns: [
      { title: 'Collections', links: [
        { label: 'The rental edit', href: '/collections/women' },
        { label: 'Festive 2026', href: '/collections/festive' },
        { label: 'Evening', href: '/collections/evening' },
        { label: 'View all', href: '/collections/women' },
      ] },
      { title: 'Occasion', links: [
        { label: 'Bridal', href: '/collections/bridal' },
        { label: 'Reception', href: '/collections/reception' },
        { label: 'Sangeet', href: '/collections/sangeet' },
        { label: 'Cocktail', href: '/collections/cocktail' },
        { label: 'Haldi & mehendi', href: '/collections/haldi' },
        { label: 'View all', href: '/collections/occasion' },
      ] },
      { title: 'Categories', links: [
        { label: 'Lehengas', href: '/collections/lehenga' },
        { label: 'Sarees', href: '/collections/saree' },
        { label: 'Fusion wear', href: '/collections/fusion' },
        { label: 'View all', href: '/collections/women' },
      ] },
    ],
    images: [
      { src: '/landing/cat-lehenga.jpg', alt: 'Maroon lehenga', href: '/collections/lehenga' },
      { src: '/landing/cat-saree.jpg', alt: 'Champagne saree', href: '/collections/saree' },
      { src: '/landing/cat-fusion.jpg', alt: 'Ivory fusion gown', href: '/collections/fusion' },
    ],
  },
  men: {
    columns: [
      { title: 'Collections', links: [
        { label: 'The rental edit', href: '/collections/men' },
        { label: 'Groom and guest', href: '/collections/groom' },
        { label: 'Festive 2026', href: '/collections/festive' },
        { label: 'Evening', href: '/collections/evening' },
        { label: 'View all', href: '/collections/men' },
      ] },
      { title: 'Occasion', links: [
        { label: 'Groom', href: '/collections/groom' },
        { label: 'Reception', href: '/collections/reception' },
        { label: 'Sangeet', href: '/collections/sangeet' },
        { label: 'Cocktail', href: '/collections/cocktail' },
        { label: 'View all', href: '/collections/men' },
      ] },
      { title: 'Categories', links: [
        { label: 'Sherwani sets', href: '/collections/sherwani' },
        { label: 'Bandhgala sets', href: '/collections/bandhgala' },
        { label: 'View all', href: '/collections/men' },
      ] },
    ],
    images: [
      { src: '/landing/cat-sherwani.jpg', alt: 'Black sherwani', href: '/collections/sherwani' },
      { src: '/landing/hero-sherwani.jpg', alt: 'Ivory sherwani', href: '/tryon/sherwani' },
      { src: '/landing/menu-bandhgala.jpg', alt: 'Textured black bandhgala', href: '/collections/bandhgala' },
    ],
  },
  occasion: {
    columns: [
      { title: 'Wedding', links: [
        { label: 'Bridal', href: '/collections/bridal' },
        { label: 'Groom', href: '/collections/groom' },
        { label: 'Reception', href: '/collections/reception' },
        { label: 'View all', href: '/collections/occasion' },
      ] },
      { title: 'Celebrations', links: [
        { label: 'Sangeet', href: '/collections/sangeet' },
        { label: 'Cocktail', href: '/collections/cocktail' },
        { label: 'Haldi & mehendi', href: '/collections/haldi' },
        { label: 'Festive', href: '/collections/festive' },
        { label: 'View all', href: '/collections/occasion' },
      ] },
      { title: 'Categories', links: [
        { label: 'Lehenga', href: '/collections/lehenga' },
        { label: 'Saree', href: '/collections/saree' },
        { label: 'Sherwani', href: '/collections/sherwani' },
        { label: 'Fusion wear', href: '/collections/fusion' },
        { label: 'View all', href: '/collections/couture' },
      ] },
    ],
    images: [
      { src: '/landing/cat-lehenga.jpg', alt: 'Maroon lehenga', href: '/collections/bridal' },
      { src: '/landing/cat-saree.jpg', alt: 'Champagne saree', href: '/collections/saree' },
      { src: '/landing/cat-sherwani.jpg', alt: 'Black sherwani', href: '/collections/sherwani' },
    ],
  },
  orders: {
    columns: [
      { title: 'Your rentals', links: [
        { label: 'Active holds', href: '/account' },
        { label: 'Past rentals', href: '/account' },
        { label: 'Deposits', href: '/account' },
        { label: 'View all', href: '/account' },
      ] },
      { title: 'Help', links: [
        { label: 'Delivery', href: '/account' },
        { label: 'Returns', href: '/account' },
        { label: 'Identity check', href: '/account' },
        { label: 'View all', href: '/account' },
      ] },
      { title: 'Account', links: [
        { label: 'Sign in', href: '/login' },
        { label: 'Orders', href: '/account' },
        { label: 'Saved', href: '/saved' },
        { label: 'View all', href: '/account' },
      ] },
    ],
    images: [
      { src: '/landing/editorial-silk.jpg', alt: 'Ivory silk and a gold-thread dupatta', href: '/account' },
      { src: '/landing/hero-lehenga.jpg', alt: 'Ivory lehenga', href: '/collections/lehenga' },
      { src: '/landing/hero-sherwani.jpg', alt: 'Ivory sherwani', href: '/collections/sherwani' },
    ],
  },
};

const POPULAR = [
  { label: 'Lehengas', href: '/collections/lehenga' },
  { label: 'Sarees', href: '/collections/saree' },
  { label: 'Fusion wear', href: '/collections/fusion' },
  { label: 'Sherwani sets', href: '/collections/sherwani' },
];

function IconSearch() {
  return (
    <svg viewBox="0 0 24 24" className="size-[18px]" fill="none" stroke="currentColor" strokeWidth="1.4" aria-hidden>
      <circle cx="11" cy="11" r="6" />
      <path d="M16 16.5 20 20.5" />
    </svg>
  );
}

function IconBag() {
  return (
    <svg viewBox="0 0 24 24" className="size-[18px]" fill="none" stroke="currentColor" strokeWidth="1.4" aria-hidden>
      <path d="M6 8h12l-1 12H7L6 8z" />
      <path d="M9 8V7a3 3 0 0 1 6 0v1" />
    </svg>
  );
}

function IconUser() {
  return (
    <svg viewBox="0 0 24 24" className="size-[18px]" fill="none" stroke="currentColor" strokeWidth="1.4" aria-hidden>
      <circle cx="12" cy="8" r="3" />
      <path d="M5 19c1.4-3 3.8-4.5 7-4.5S17.6 16 19 19" />
    </svg>
  );
}

function IconHeart({ filled = false }: { filled?: boolean }) {
  return (
    <svg viewBox="0 0 24 24" className="size-[18px]" fill={filled ? 'currentColor' : 'none'} stroke="currentColor" strokeWidth="1.4" aria-hidden>
      <path d="M12 20s-7-4.4-7-9a4 4 0 0 1 7-2 4 4 0 0 1 7 2c0 4.6-7 9-7 9z" />
    </svg>
  );
}

export function SiteHeader({ overlay = false }: { overlay?: boolean }) {
  const [open, setOpen] = useState(false);
  const [logoOn, setLogoOn] = useState(!overlay);
  useLayoutEffect(() => {
    if (!overlay) return;
    const show = () => setLogoOn(true);
    if (document.documentElement.dataset.intro === 'done') show();
    window.addEventListener('outfix-intro-done', show);
    return () => window.removeEventListener('outfix-intro-done', show);
  }, [overlay]);
  const [searching, setSearching] = useState(false);
  const [query, setQuery] = useState('');
  const [mega, setMega] = useState<MegaKey | null>(null);
  const panel = mega ? MEGAS[mega] : null;
  const path = usePathname();
  const router = useRouter();
  const { bag, setBagOpen, saved, looks } = useShop();
  const [lifted, setLifted] = useState(false);
  useEffect(() => {
    if (!overlay) return;
    const onScroll = () => setLifted(window.scrollY > window.innerHeight * 0.82);
    onScroll();
    window.addEventListener('scroll', onScroll, { passive: true });
    return () => window.removeEventListener('scroll', onScroll);
  }, [overlay]);
  const onImage = overlay && !open && !searching && !lifted;
  const matches = query.trim() ? searchLooks(query, looks).slice(0, 4) : [];

  function onSearch(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const q = String(new FormData(event.currentTarget).get('q') ?? '').trim();
    setSearching(false);
    setQuery(q);
    setMega(null);
    router.push(q ? `/search?q=${encodeURIComponent(q)}` : '/search');
  }

  return (
    <header
      className={`${overlay ? 'fixed inset-x-0 top-0' : 'sticky top-0'} z-40 ${onImage ? 'text-white' : 'border-b border-[#ececec] bg-white text-[#1a1a1a]'}`}
      onMouseLeave={() => setMega(null)}
    >
      {mega ? <div className="fixed inset-0 -z-10 bg-black/45" aria-hidden /> : null}
      <div className="mx-auto flex max-w-[1440px] items-start justify-between gap-4 px-4 pt-3 sm:px-6">
        <div className="flex min-w-0 flex-1 items-center">
          <button
            type="button"
            className="p-2 md:hidden"
            aria-expanded={open}
            aria-label={open ? 'Close menu' : 'Menu'}
            onClick={() => { setOpen((value) => !value); setSearching(false); }}
          >
            <span className="block h-px w-5 bg-current" />
            <span className="mt-1.5 block h-px w-5 bg-current" />
            <span className="mt-1.5 block h-px w-5 bg-current" />
          </button>
          <nav className="hidden items-center gap-5 pt-2 text-[11px] tracking-[0.22em] uppercase md:flex" aria-label="Departments">
            {DEPARTMENTS.map((item, index) => (
              <Link
                key={item.label}
                href={item.href}
                className={index === 0 && onImage ? 'bg-[#f3f3f3] px-3 py-2 text-[#1a1a1a]' : 'py-2'}
                onMouseEnter={() => setMega(null)}
              >
                {item.label}
              </Link>
            ))}
          </nav>
        </div>
        <Link href="/" aria-label="Outfix home" className="shrink-0 px-2">
          <Image
            src={onImage ? '/brand/outfix-logo-white.png' : '/brand/outfix-logo-black.png'}
            alt="Outfix"
            width={1054}
            height={241}
            priority
            data-brand-logo
            className={`h-8 w-auto sm:h-10 ${overlay && !logoOn ? 'opacity-0' : ''}`}
          />
        </Link>
        <div className="flex min-w-0 flex-1 items-center justify-end gap-1 pt-1 sm:gap-2">
          <button type="button" className="p-1.5" aria-label="Search" aria-expanded={searching} onClick={() => { setSearching((value) => !value); setOpen(false); setMega(null); }}>
            <IconSearch />
          </button>
          <Link href="/saved" aria-label={saved.length ? `Saved, ${saved.length}` : 'Saved'} className="relative p-1.5">
            <IconHeart filled={saved.length > 0} />
            {saved.length > 0 ? <span className="absolute -top-0.5 -right-0.5 grid size-4 place-items-center rounded-full bg-[#1a1a1a] text-[9px] text-white">{saved.length}</span> : null}
          </Link>
          <button type="button" className="relative p-1.5" aria-label={bag.length ? `Bag, ${bag.length}` : 'Bag'} onClick={() => { setBagOpen(true); setMega(null); setSearching(false); }}>
            <IconBag />
            {bag.length > 0 ? <span className="absolute -top-0.5 -right-0.5 grid size-4 place-items-center rounded-full bg-[#1a1a1a] text-[9px] text-white">{bag.length}</span> : null}
          </button>
          <Link href="/login" aria-label="Sign in" className="p-1.5"><IconUser /></Link>
        </div>
      </div>
      <nav className={`mx-auto mt-3 hidden max-w-[1100px] justify-center gap-7 px-4 pb-2 text-[11px] tracking-[0.2em] uppercase md:flex ${onImage ? 'text-white' : 'text-[#1a1a1a]'}`} aria-label="Explore">
        {RAIL.map((item) => (
          <Link
            key={item.label}
            href={item.href}
            className={`relative whitespace-nowrap py-1 hover:opacity-70 ${item.href === '/tryon' && path.startsWith('/tryon') ? 'text-[#b8956a]' : ''}`}
            aria-expanded={item.mega ? mega === item.mega : undefined}
            aria-controls={item.mega ? `mega-${item.mega}` : undefined}
            onMouseEnter={() => setMega(item.mega ?? null)}
            onFocus={() => setMega(item.mega ?? null)}
          >
            {item.href === '/tryon' ? (
              <span className="absolute -top-3 left-0 text-[8px] tracking-[0.16em] text-[#b8956a]">New</span>
            ) : null}
            {item.label}
          </Link>
        ))}
        <Link
          href="/list-your-clothes"
          className="relative isolate whitespace-nowrap rounded-full bg-[#111] px-4 py-1.5 text-[10px] tracking-[0.18em] text-white"
        >
          <span className="absolute inset-0 -z-10 animate-pulse rounded-full bg-[#b8956a]/80 blur-[6px]" aria-hidden />
          List your clothes
        </Link>
      </nav>
      {panel && mega ? (
        <div id={`mega-${mega}`} className="absolute inset-x-0 top-full bg-white text-[#1a1a1a]" onMouseEnter={() => setMega(mega)}>
          <div className="mx-auto grid max-w-[1200px] grid-cols-[0.8fr_0.7fr_0.8fr_1.7fr] gap-8 px-8 py-8">
            {panel.columns.map((column) => (
              <div key={column.title}>
                <p className="text-[12px] font-semibold tracking-[0.14em] uppercase">{column.title}</p>
                <ul className="mt-4 space-y-2.5 text-[12px] tracking-[0.08em] text-[#3a3a3a] uppercase">
                  {column.links.map((link) => (
                    <li key={column.title + link.label}>
                      <Link href={link.href} className="hover:text-black" onClick={() => setMega(null)}>{link.label}</Link>
                    </li>
                  ))}
                </ul>
              </div>
            ))}
            <div className="grid grid-cols-3 gap-3">
              {panel.images.map((image) => (
                <Link key={image.src + image.href} href={image.href} className="relative block aspect-[3/4] overflow-hidden bg-[#eee]" onClick={() => setMega(null)}>
                  <Image src={image.src} alt={image.alt} fill sizes="160px" className="object-cover" />
                </Link>
              ))}
            </div>
          </div>
        </div>
      ) : null}
      {searching ? (
        <form onSubmit={onSearch} className="bg-white px-6 py-5 text-[#1a1a1a]">
          <label className="mx-auto flex max-w-xl items-center gap-3 border-b border-[#1a1a1a]">
            <IconSearch />
            <input
              name="q"
              value={query}
              autoFocus
              placeholder="Search"
              aria-label="Search"
              className="w-full bg-transparent py-2 text-sm tracking-wide outline-none"
              onChange={(event) => setQuery(event.target.value)}
            />
          </label>
          <div className="mx-auto mt-5 max-w-xl">
            {matches.length > 0 ? (
              <ul className="space-y-2 text-sm">
                {matches.map((look) => (
                  <li key={look.id}>
                    <Link href={`/tryon/${look.id}`} className="flex items-center justify-between gap-4 py-1 hover:opacity-70" onClick={() => setSearching(false)}>
                      <span>{look.name}</span>
                      <span className="text-xs tracking-[0.14em] text-[#8a8a8a] uppercase">{look.group}</span>
                    </Link>
                  </li>
                ))}
              </ul>
            ) : (
              <div>
                <p className="text-[11px] tracking-[0.18em] text-[#8a8a8a] uppercase">Popular</p>
                <ul className="mt-3 flex flex-wrap gap-x-5 gap-y-2 text-[12px] tracking-[0.12em] uppercase">
                  {POPULAR.map((item) => (
                    <li key={item.href}><Link href={item.href} onClick={() => setSearching(false)}>{item.label}</Link></li>
                  ))}
                </ul>
              </div>
            )}
          </div>
        </form>
      ) : null}
      {open ? (
        <div className="bg-white px-6 py-8 text-[#1a1a1a]">
          <ul className="mx-auto flex max-w-md flex-col gap-5 text-sm tracking-[0.22em] uppercase">
            {DEPARTMENTS.concat(RAIL).map((item) => (
              <li key={item.label + item.href}>
                <Link href={item.href} onClick={() => setOpen(false)}>{item.label}</Link>
              </li>
            ))}
            <li><Link href="/list-your-clothes" onClick={() => setOpen(false)}>List your clothes</Link></li>
            <li><Link href="/saved" onClick={() => setOpen(false)}>Saved</Link></li>
            <li><Link href="/login" onClick={() => setOpen(false)}>Sign in</Link></li>
          </ul>
        </div>
      ) : null}
    </header>
  );
}
