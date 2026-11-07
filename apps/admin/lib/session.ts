'use client';
// BFF session: the access token lives in an httpOnly cookie set by
// /api/session — client JS never sees or stores it. API calls go through
// the same-origin BFF proxy (base '/api/bff'), which injects the Bearer
// header and enforces the x-csrf marker on mutations.
export const API = process.env.NEXT_PUBLIC_API_URL ?? 'http://127.0.0.1:8787';
export const BFF = '/api/bff';

export async function signIn(accessToken: string): Promise<boolean> {
  const r = await fetch('/api/session', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ access_token: accessToken }),
  });
  return r.ok;
}
export async function signOut(): Promise<void> {
  await fetch('/api/session', { method: 'DELETE' }).catch(() => {});
}
export function paise(v: number | null): string {
  return v == null ? '—' : `₹${(v / 100).toLocaleString('en-IN', { maximumFractionDigits: 2 })}`;
}
export function day(iso: string): string {
  return new Date(iso).toLocaleString('en-IN', { dateStyle: 'medium', timeStyle: 'short' });
}
