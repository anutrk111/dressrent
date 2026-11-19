import type { Metadata } from 'next';
import type { ReactNode } from 'react';
import { Cormorant_Garamond, Jost } from 'next/font/google';
import './globals.css';
import { Providers } from '../components/providers';
import { siteLooks } from '../lib/published-looks';

const display = Cormorant_Garamond({
  subsets: ['latin'],
  weight: ['500', '600'],
  variable: '--font-display',
});

const sans = Jost({
  subsets: ['latin'],
  weight: ['400', '500'],
  variable: '--font-sans',
});

const site = 'https://outfixx.com';

export const metadata: Metadata = {
  metadataBase: new URL(site),
  title: 'Outfix — Dress · Rent · Repeat',
  description: 'Occasion wear, on rent. Raipur.',
  openGraph: {
    title: 'Outfix — Dress · Rent · Repeat',
    description: 'Occasion wear, on rent. Raipur.',
    url: site,
    siteName: 'Outfix',
    type: 'website',
    locale: 'en_IN',
    images: [
      { url: '/og.jpg?v=2', width: 1200, height: 630, alt: 'Ivory lehenga from the Outfix rental edit', type: 'image/jpeg' },
      { url: '/share-square.jpg?v=2', width: 600, height: 600, alt: 'Ivory lehenga from the Outfix rental edit', type: 'image/jpeg' },
    ],
  },
  twitter: {
    card: 'summary_large_image',
    title: 'Outfix — Dress · Rent · Repeat',
    description: 'Occasion wear, on rent. Raipur.',
    images: ['/og.jpg?v=2', '/share-square.jpg?v=2'],
  },
};

export default async function Layout({ children }: { children: ReactNode }) {
  const looks = await siteLooks();
  return (
    <html lang="en" className={`${display.variable} ${sans.variable}`} suppressHydrationWarning>
      <body className="bg-white font-[family-name:var(--font-sans)] text-[#1c1c1c]">
        <div aria-hidden className="pointer-events-none fixed inset-0 -z-10 bg-white" />
        <Providers looks={looks}>{children}</Providers>
      </body>
    </html>
  );
}
