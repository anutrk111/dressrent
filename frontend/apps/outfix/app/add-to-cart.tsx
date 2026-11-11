'use client';
import { useCart } from '../lib/cart';
import type { Product } from '../lib/api';
import { useState } from 'react';

export default function AddToCart({ product, compact }: { product: Product; compact?: boolean }) {
  const { add } = useCart();
  const sizes = product.available_sizes?.length ? product.available_sizes : ['FREE SIZE'];
  const [size, setSize] = useState(sizes[0]);
  const [days, setDays] = useState(4);
  const [added, setAdded] = useState(false);

  if (compact) {
    return (
      <button
        className="btn sm"
        style={{ marginTop: 8 }}
        onClick={e => { e.preventDefault(); add(product, sizes[0], 4); setAdded(true); setTimeout(() => setAdded(false), 1200); }}
      >
        {added ? 'Added ✓' : `Quick add · ${sizes[0]}`}
      </button>
    );
  }

  return (
    <div>
      <div className="sizes">
        {sizes.map(s => (
          <button key={s} className={`size ${size === s ? 'on' : ''}`} onClick={() => setSize(s)}>{s}</button>
        ))}
      </div>
      <div className="days">
        {[4, 8].map(d => (
          <button key={d} className={`chip ${days === d ? 'on' : ''}`} onClick={() => setDays(d)}>
            {d} days
          </button>
        ))}
      </div>
      <button className="btn" onClick={() => { add(product, size, days); setAdded(true); setTimeout(() => setAdded(false), 1500); }}>
        {added ? 'Added to bag ✓' : 'Add to bag'}
      </button>
    </div>
  );
}
