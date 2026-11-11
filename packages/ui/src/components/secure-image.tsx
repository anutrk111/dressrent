'use client';
import { useCallback, useEffect, useRef, useState } from 'react';
import { cn } from '../lib/cn';

export interface SecureImageProps {
  mediaId: string;
  /** Fetches a short-lived signed URL — the URL is a bearer capability and
   * is never logged or persisted; callers pass their BFF intent call. */
  intentFor: (mediaId: string) => Promise<{ url: string; expires_at: string }>;
  alt: string;
  className?: string;
  /** Prepended to the relative signed URL (e.g. BFF base) — the bare
   * signed path hits the app origin and 404s. */
  urlBase?: string;
}

export function SecureImage({ mediaId, intentFor, alt, className, urlBase = '' }: SecureImageProps) {
  const [src, setSrc] = useState<string | null>(null);
  const genRef = useRef(0);
  const [exp, setExp] = useState(0);
  const [failed, setFailed] = useState(false);
  const load = useCallback(() => {
    const gen = ++genRef.current;
    setFailed(false);
    setSrc(null);
    setExp(0);
    void intentFor(mediaId)
      .then((r) => {
        if (gen !== genRef.current) return; // stale response — viewer moved on
        setSrc(`${urlBase}${r.url}`);
        setExp(new Date(r.expires_at).getTime());
      })
      .catch(() => { if (gen === genRef.current) setFailed(true); });
  }, [mediaId, intentFor, urlBase]);
  useEffect(() => {
    load();
    return () => { genRef.current += 1; }; // invalidate pending capability fetches on close
  }, [load]);
  // Refresh slightly before the 300s URL expiry instead of a broken image.
  useEffect(() => {
    if (!exp) return;
    const t = setTimeout(load, Math.max(0, exp - Date.now() - 30_000));
    return () => clearTimeout(t);
  }, [exp, load]);
  if (failed) {
    return <div className={cn('flex items-center justify-center rounded-md bg-muted text-xs text-muted-foreground', className)}>Preview unavailable</div>;
  }
  if (!src) {
    return <div className={cn('animate-pulse rounded-md bg-muted', className)} aria-label="Loading document" />;
  }
  return <img src={src} alt={alt} onError={() => setFailed(true)} className={cn('rounded-md object-contain', className)} />;
}
