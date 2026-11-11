'use client';
import { useWishlist } from '../lib/wishlist';

export default function WishlistButton({ id, name }: { id: string; name: string }) {
  const { has, toggle } = useWishlist();
  const on = has(id);
  return (
    <button
      className={`btn sm ${on ? '' : 'ghost'}`}
      onClick={() => toggle(id)}
      aria-pressed={on}
      aria-label={on ? `Remove ${name} from wishlist` : `Save ${name} to wishlist`}
    >
      {on ? '♥ Saved' : '♡ Wishlist'}
    </button>
  );
}
