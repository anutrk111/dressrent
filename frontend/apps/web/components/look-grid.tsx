'use client';
import Image from 'next/image';
import Link from 'next/link';
import { useMemo, useState } from 'react';
import type { Look } from '../lib/looks';
import { inr } from '../lib/looks';
import { useShop } from './shop';

export function LookGrid({ title, looks, empty = 'No looks in this edit.' }: { title: string; looks: Look[]; empty?: string }) {
  const { saved, toggleSaved } = useShop();
  const [sort, setSort] = useState('featured');
  const [filters, setFilters] = useState(false);
  const [dense, setDense] = useState(true);
  const [group, setGroup] = useState('All');
  const [colour, setColour] = useState('All');

  const groups = useMemo(() => ['All', ...Array.from(new Set(looks.map((look) => look.group)))], [looks]);
  const colours = useMemo(() => ['All', ...Array.from(new Set(looks.map((look) => look.colour)))], [looks]);

  const rows = useMemo(() => {
    const filtered = looks.filter((look) => (group === 'All' || look.group === group) && (colour === 'All' || look.colour === colour));
    if (sort === 'low') return [...filtered].sort((a, b) => a.rentPaise - b.rentPaise);
    if (sort === 'high') return [...filtered].sort((a, b) => b.rentPaise - a.rentPaise);
    if (sort === 'name') return [...filtered].sort((a, b) => a.name.localeCompare(b.name));
    return filtered;
  }, [looks, group, colour, sort]);

  return (
    <div className="bg-white text-[#1a1a1a]">
      <h1 className="px-6 pt-10 text-center font-[family-name:var(--font-display)] text-3xl tracking-[0.28em] uppercase sm:text-4xl">{title}</h1>
      <div className="mx-auto mt-8 flex max-w-[1400px] items-center justify-between gap-4 border-y border-[#e6e6e6] px-4 py-3 text-[12px] tracking-[0.14em] sm:px-6">
        <button type="button" className="inline-flex items-center gap-2 uppercase" aria-expanded={filters} onClick={() => setFilters((open) => !open)}>
          <svg viewBox="0 0 24 24" className="size-4" fill="none" stroke="currentColor" strokeWidth="1.4" aria-hidden>
            <path d="M4 6h16M7 12h10M10 18h4" />
          </svg>
          {filters ? 'Hide filter' : 'Show filter'}
        </button>
        <div className="flex items-center gap-4">
          <span className="text-[#6b6b6b]">{rows.length} LOOKS</span>
          <label className="inline-flex items-center gap-2 uppercase">
            Sort by
            <select aria-label="Sort by" value={sort} onChange={(event) => setSort(event.target.value)} className="bg-transparent text-[12px] tracking-[0.08em] uppercase outline-none">
              <option value="featured">Featured</option>
              <option value="low">Rent, low to high</option>
              <option value="high">Rent, high to low</option>
              <option value="name">Name</option>
            </select>
          </label>
          <button type="button" aria-label={dense ? 'Show fewer columns' : 'Show more columns'} className="hidden p-1 sm:inline" onClick={() => setDense((value) => !value)}>
            <svg viewBox="0 0 24 24" className="size-4" fill="currentColor" aria-hidden>
              {dense ? <path d="M4 4h6v6H4zm10 0h6v6h-6zM4 14h6v6H4zm10 0h6v6h-6z" /> : <path d="M4 4h16v7H4zm0 9h16v7H4z" />}
            </svg>
          </button>
        </div>
      </div>
      {filters ? (
        <div className="mx-auto max-w-[1400px] space-y-3 px-4 py-4 sm:px-6">
          <div className="flex flex-wrap gap-2">
            {groups.map((item) => (
              <button key={item} type="button" className={`border px-3 py-1.5 text-[11px] tracking-[0.16em] uppercase ${group === item ? 'border-[#1a1a1a] bg-[#1a1a1a] text-white' : 'border-[#d8d8d8]'}`} onClick={() => setGroup(item)}>
                {item}
              </button>
            ))}
          </div>
          <div className="flex flex-wrap gap-2">
            {colours.map((item) => (
              <button key={item} type="button" className={`border px-3 py-1.5 text-[11px] tracking-[0.16em] uppercase ${colour === item ? 'border-[#1a1a1a] bg-[#1a1a1a] text-white' : 'border-[#d8d8d8]'}`} onClick={() => setColour(item)}>
                {item}
              </button>
            ))}
          </div>
        </div>
      ) : null}
      {rows.length === 0 ? <p className="px-6 py-16 text-center text-sm text-[#6b6b6b]">{empty}</p> : (
        <ul className={`mx-auto grid max-w-[1400px] gap-x-4 gap-y-10 px-4 py-8 sm:px-6 ${dense ? 'grid-cols-2 lg:grid-cols-4' : 'grid-cols-1 sm:grid-cols-2'}`}>
          {rows.map((look) => (
            <li key={look.id}>
              <article>
                <div className="relative overflow-hidden rounded-2xl bg-[#111]">
                  <Link href={`/tryon/${look.id}`} className="block">
                    <Image src={look.image} alt={look.name} width={640} height={853} unoptimized={look.image.startsWith('http')} className="aspect-[3/4] w-full object-cover" />
                  </Link>
                  <button
                    type="button"
                    aria-pressed={saved.includes(look.id)}
                    aria-label={saved.includes(look.id) ? `Remove ${look.name}` : `Save ${look.name}`}
                    className="absolute top-3 right-3 grid size-8 place-items-center rounded-full bg-white/90"
                    onClick={() => toggleSaved(look.id)}
                  >
                    <svg viewBox="0 0 24 24" className="size-4" fill={saved.includes(look.id) ? 'currentColor' : 'none'} stroke="currentColor" strokeWidth="1.4" aria-hidden>
                      <path d="M12 20s-7-4.4-7-9a4 4 0 0 1 7-2 4 4 0 0 1 7 2c0 4.6-7 9-7 9z" />
                    </svg>
                  </button>
                </div>
                <Link href={`/tryon/${look.id}`} className="mt-3 block">
                  <p className="text-[11px] tracking-[0.22em] text-[#8a8a8a] uppercase">{look.category}</p>
                  <h2 className="mt-1 text-sm">{look.name}</h2>
                  <p className="mt-1 text-sm">{inr(look.rentPaise)} <span className="text-[#8a8a8a]">/ day</span></p>
                </Link>
              </article>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
