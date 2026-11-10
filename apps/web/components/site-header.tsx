import Image from 'next/image';
import Link from 'next/link';
import { ThemeToggle } from '@dressrent/ui';

export function SiteHeader() {
  return (
    <header className="sticky top-0 z-40 border-b border-border bg-card/80 backdrop-blur">
      <div className="mx-auto flex h-14 max-w-6xl items-center justify-between px-4">
        <Link href="/" aria-label="Outfix home" className="flex items-center">
          <Image src="/brand/outfix-logo.png" alt="Outfix — Dress · Rent · Repeat" width={104} height={46} priority />
        </Link>
        <nav className="flex items-center gap-4 text-sm">
          <Link href="/" className="text-muted-foreground hover:text-foreground">Catalog</Link>
          <Link href="/account" className="text-muted-foreground hover:text-foreground">Orders</Link>
          <Link href="/login" className="rounded-md bg-primary px-3 py-1.5 text-primary-foreground hover:bg-primary/90">Sign in</Link>
          <ThemeToggle />
        </nav>
      </div>
    </header>
  );
}
