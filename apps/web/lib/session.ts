'use client';
export const API = process.env.NEXT_PUBLIC_API_URL ?? 'http://127.0.0.1:8787';
const KEY = 'dr_access_token';

export function getToken(): string | null {
  if (typeof window === 'undefined') return null;
  return window.localStorage.getItem(KEY);
}
export function setToken(token: string | null) {
  if (typeof window === 'undefined') return;
  if (token) window.localStorage.setItem(KEY, token);
  else window.localStorage.removeItem(KEY);
}
export function paise(v: number): string {
  return `₹${(v / 100).toLocaleString('en-IN', { maximumFractionDigits: 2 })}`;
}
export function day(iso: string): string {
  return new Date(iso).toLocaleString('en-IN', { dateStyle: 'medium', timeStyle: 'short' });
}
