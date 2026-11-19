'use client';
import { getMe } from '@dressrent/api-client';
import { Cormorant_Garamond, Jost } from 'next/font/google';
import Image from 'next/image';
import Link from 'next/link';
import { useRouter } from 'next/navigation';
import { useEffect, useState } from 'react';
import { BFF, signOut } from '../../lib/session';

const display = Cormorant_Garamond({ subsets: ['latin'], weight: ['500', '600'] });
const sans = Jost({ subsets: ['latin'], weight: ['400', '500'] });

const BOOKS = [
  { title: 'Overview', href: '/', tone: '#6e2433' },
  { title: 'Products', href: '/products', tone: '#6e2433' },
  { title: 'Bookings', href: '/bookings', tone: '#1a1a1a' },
  { title: 'Listings & payouts', href: '/listings', tone: '#8a6a32' },
  { title: 'Deliveries', href: '/deliveries', tone: '#3a2a22' },
  { title: 'Customers & sellers', href: '/customers', tone: '#6e2433' },
  { title: 'Settings', href: '/settings', tone: '#1a1a1a' },
];

export default function Welcome() {
  const router = useRouter();
  const [ready, setReady] = useState(false);

  useEffect(() => {
    void getMe(BFF, '')
      .then((me) => {
        if (me.is_admin || me.permissions.length > 0) setReady(true);
        else router.replace('/login');
      })
      .catch(() => router.replace('/login'));
  }, [router]);

  return (
    <main className={`${sans.className} min-h-dvh bg-[#f4efe6] px-6 py-10 text-[#1a1a1a]`}>
      <div className="mx-auto flex max-w-5xl flex-col items-center">
        <Image src="/brand/outfix-logo-black.png" alt="Outfix" width={1054} height={241} priority className="h-9 w-auto" />
        <div className="mt-4 flex items-center gap-2.5 text-[#b08948]" aria-hidden>
          <span className="h-px w-10 bg-[#c6a15b]" />
          <span className="text-[8px] leading-none">◆</span>
          <span className="h-px w-10 bg-[#c6a15b]" />
        </div>
        <p className="mt-3 text-[10px] tracking-[0.32em] text-[#8a7349] uppercase">Operations</p>
        <h1 className={`${display.className} mt-4 text-center text-4xl leading-tight font-medium sm:text-5xl`}>
          Welcome to the Outfix Operation
        </h1>
        <p className="mt-3 text-center text-sm text-[#6d6256]">Choose a book to open that desk.</p>
        {ready ? (
          <ul className="mt-16 flex flex-wrap items-end justify-center gap-x-10 gap-y-14 px-6 [perspective:1600px]">
            {BOOKS.map((book) => (
              <li key={book.href}>
                <Link
                  href={book.href}
                  className="relative block h-[228px] w-[150px] [transform-style:preserve-3d] [transform:rotateX(14deg)_rotateY(42deg)] transition-transform duration-300 hover:[transform:rotateX(8deg)_rotateY(24deg)_translateY(-16px)]"
                >
                  <span
                    aria-hidden
                    className="absolute inset-0 bg-[#2a211c] [transform:translateZ(-18px)_rotateY(180deg)]"
                  />
                  <span
                    aria-hidden
                    className="absolute inset-y-1 right-0 w-9 [transform-origin:right_center] [transform:rotateY(90deg)]"
                    style={{ background: 'repeating-linear-gradient(#fffdf8 0 1px, #d9c7a6 1px 2px)' }}
                  />
                  <span
                    aria-hidden
                    className="absolute inset-y-0 left-0 flex w-9 items-center justify-center [transform-origin:left_center] [transform:rotateY(-90deg)]"
                    style={{ background: `linear-gradient(90deg, #00000066, ${book.tone} 28%, ${book.tone} 70%, #00000033)` }}
                  >
                    <span className="h-16 w-px bg-[#e7d3a1]/80" />
                  </span>
                  <span
                    aria-hidden
                    className="absolute top-0 left-0 h-9 w-full [transform-origin:top_center] [transform:rotateX(90deg)]"
                    style={{ background: 'linear-gradient(#fffdf8, #e4d3b4)' }}
                  />
                  <span className="absolute inset-0 flex flex-col justify-between border border-[#e7d3a1] bg-[#fbf7f0] px-4 py-5 [transform:translateZ(36px)]">
                    <span className="h-px w-8 bg-[#c6a15b]" aria-hidden />
                    <span className={`${display.className} text-[1.45rem] leading-tight`}>{book.title}</span>
                    <span className="text-[10px] tracking-[0.22em] text-[#8a7349] uppercase">Open</span>
                  </span>
                </Link>
                <span aria-hidden className="mx-auto mt-7 block h-2.5 w-28 rounded-full bg-[#b89b6a]/50 blur-[2px]" />
              </li>
            ))}
          </ul>
        ) : (
          <p className="mt-16 text-sm text-[#8a7349]">Opening the desk…</p>
        )}
        <button
          type="button"
          className="mt-10 text-[12px] tracking-[0.18em] text-[#8a6a32] uppercase underline-offset-2 hover:underline"
          onClick={() => void signOut().then(() => router.replace('/login'))}
        >
          Sign out
        </button>
      </div>
    </main>
  );
}
