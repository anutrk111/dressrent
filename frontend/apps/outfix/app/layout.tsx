import './globals.css';
import { CartProvider } from '../lib/cart';
import { WishlistProvider } from '../lib/wishlist';
import CartBadge from '../components/cart-badge';
import Link from 'next/link';
import Image from 'next/image';

export const metadata = { title: 'Outfix — Rent the Occasion', description: 'Luxury fashion rental: lehengas, gowns and ethnic wear delivered and returned for you.' };

function Header() {
  return (
    <header className="site-header">
      <div className="wrap header-inner">
        <Link href="/" className="logo"><Image src="/assets/brand/outfix-logo.png" alt="Outfix" width={132} height={58} priority /></Link>
        <nav className="nav">
          <Link href="/catalog">Shop Rentals</Link>
          <Link href="/how-it-works">How it works</Link>
          <Link href="/policies">Rental policy</Link>
          <Link href="/admin" className="nav-admin">Admin</Link>
        </nav>
        <CartBadge />
      </div>
    </header>
  );
}

function Footer() {
  return (
    <footer className="site-footer">
      <div className="wrap">
        <Image src="/assets/brand/outfix-logo.png" alt="Outfix" width={160} height={70} />
        <p>Rent the occasion, not the outfit. Deposit refunded after QC.</p>
        <p className="muted">Demo specimen — payments and OTP are simulated. Not a real store.</p>
      </div>
    </footer>
  );
}

export default function RootLayout({ children }: { children: React.ReactNode }) {
  return (
    <html lang="en">
      <body>
        <CartProvider><WishlistProvider>
          <Header />
          <main className="wrap">{children}</main>
          <Footer />
        </WishlistProvider></CartProvider>
      </body>
    </html>
  );
}
