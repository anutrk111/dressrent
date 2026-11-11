'use client';
import { createContext, useContext, useEffect, useState, ReactNode } from 'react';
import type { Product } from './api';

export interface CartItem { product: Product; size: string; days: number }

interface CartCtx {
  items: CartItem[];
  orderDays: number;
  setOrderDays: (d: number) => void;
  add: (p: Product, size: string, days?: number) => void;
  remove: (idx: number) => void;
  clear: () => void;
  count: number;
}

const Ctx = createContext<CartCtx>({
  items: [], orderDays: 4, setOrderDays: () => {}, add: () => {}, remove: () => {}, clear: () => {}, count: 0,
});
export const useCart = () => useContext(Ctx);

export function CartProvider({ children }: { children: ReactNode }) {
  const [items, setItems] = useState<CartItem[]>([]);
  const [orderDays, setOrderDaysState] = useState(4);
  useEffect(() => {
    try {
      setItems(JSON.parse(localStorage.getItem('outfix_cart') ?? '[]'));
      const d = Number(localStorage.getItem('outfix_order_days'));
      if (d === 4 || d === 8) setOrderDaysState(d);
    } catch { /* ignore */ }
  }, []);
  useEffect(() => { localStorage.setItem('outfix_cart', JSON.stringify(items)); }, [items]);
  useEffect(() => { localStorage.setItem('outfix_order_days', String(orderDays)); }, [orderDays]);
  const setOrderDays = (d: number) => setOrderDaysState(d === 8 ? 8 : 4);
  const add = (p: Product, size: string, days = 4) =>
    setItems(prev => {
      const i = prev.findIndex(x => x.product.id === p.id && x.size === size);
      if (i >= 0) { const n = [...prev]; n[i] = { ...n[i], days }; return n; }
      return [...prev, { product: p, size, days }];
    });
  const remove = (idx: number) => setItems(prev => prev.filter((_, i) => i !== idx));
  const clear = () => setItems([]);
  return (
    <Ctx.Provider value={{ items, orderDays, setOrderDays, add, remove, clear, count: items.length }}>
      {children}
    </Ctx.Provider>
  );
}
