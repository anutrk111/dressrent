import { getPublicLanding } from '@dressrent/api-client';
import { LOOKS, type Look } from './looks';

const API = process.env.API_URL ?? 'http://127.0.0.1:8787';

function absoluteMedia(api: string, url: unknown) {
  if (typeof url !== 'string' || url.length === 0) return undefined;
  if (url.startsWith('https://') || url.startsWith('http://')) return url;
  if (url.startsWith('/')) return `${api.replace(/\/$/, '')}${url}`;
  return undefined;
}

function text(value: unknown) {
  return typeof value === 'string' ? value.trim() : '';
}

export function looksFromLanding(api: string, raw: unknown): Look[] {
  if (!raw || typeof raw !== 'object') return [];
  const items = (raw as { items?: unknown }).items;
  if (!Array.isArray(items)) return [];
  return items.flatMap((item) => {
    if (!item || typeof item !== 'object') return [];
    const row = item as Record<string, unknown>;
    const image = absoluteMedia(api, row.image_url);
    const audience = row.audience === 'men' || row.audience === 'women' ? row.audience : null;
    const rent = typeof row.rent_paise === 'number' ? row.rent_paise : 0;
    const deposit = typeof row.deposit_paise === 'number' ? row.deposit_paise : 0;
    const occasions = Array.isArray(row.occasions) ? row.occasions.filter((value): value is string => typeof value === 'string' && value.trim().length > 0) : [];
    if (!image || !audience || !text(row.id) || !text(row.name) || rent <= 0) return [];
    return [{
      id: text(row.id),
      name: text(row.name),
      category: text(row.category),
      group: text(row.group),
      colour: text(row.colour),
      fabric: text(row.fabric),
      description: text(row.description),
      rentPaise: rent,
      depositPaise: deposit,
      image,
      audience,
      occasions,
      fresh: row.fresh === true,
    }];
  });
}

export async function siteLooks(): Promise<Look[]> {
  try {
    const published = looksFromLanding(API, (await getPublicLanding(API)).sections.dresses);
    return published.length ? published : LOOKS;
  } catch {
    return LOOKS;
  }
}
