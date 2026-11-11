'use client';
import { useEffect, useState, createContext, useContext, ReactNode } from 'react';

const KEY = 'outfix_wishlist';
const Ctx = createContext<{ ids: string[]; toggle: (id: string) => void; has: (id: string) => boolean }>({
  ids: [], toggle: () => {}, has: () => false,
});
export const useWishlist = () => useContext(Ctx);

export function WishlistProvider({ children }: { children: ReactNode }) {
  const [ids, setIds] = useState<string[]>([]);
  useEffect(() => { try { setIds(JSON.parse(localStorage.getItem(KEY) ?? '[]')); } catch { /* ignore */ } }, []);
  useEffect(() => { localStorage.setItem(KEY, JSON.stringify(ids)); }, [ids]);
  const toggle = (id: string) => setIds(p => p.includes(id) ? p.filter(x => x !== id) : [...p, id]);
  const has = (id: string) => ids.includes(id);
  return <Ctx.Provider value={{ ids, toggle, has }}>{children}</Ctx.Provider>;
}
