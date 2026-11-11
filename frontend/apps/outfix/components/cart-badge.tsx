'use client';
import Link from 'next/link';
import { useCart } from '../lib/cart';

export default function CartBadge() {
  const { count } = useCart();
  return (
    <Link href="/cart" className="cart-link">
      Bag{count > 0 ? ` (${count})` : ''}
    </Link>
  );
}
