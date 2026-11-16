'use client';
import { useEffect, useState } from 'react';
import { getConsent, setConsent } from '../lib/analytics';

/// Consent banner — shown only while consent is 'unknown'. Accept/Decline
/// persist to localStorage; track() calls are gated on 'granted'.
export function ConsentBanner() {
  const [show, setShow] = useState(false);
  useEffect(() => {
    setShow(getConsent() === 'unknown');
  }, []);
  if (!show) return null;
  const decide = (state: 'granted' | 'denied') => {
    setConsent(state);
    setShow(false);
  };
  return (
    <div
      role="dialog"
      aria-label="Analytics consent"
      className="fixed inset-x-0 bottom-0 z-50 border-t bg-background/95 p-4 backdrop-blur"
    >
      <div className="mx-auto flex max-w-3xl flex-wrap items-center justify-between gap-3 text-sm">
        <p className="text-muted-foreground">
          We use privacy-safe analytics to improve the experience. No personal data is collected.
        </p>
        <div className="flex gap-2">
          <button
            type="button"
            className="rounded-md border px-3 py-1.5 text-sm"
            onClick={() => decide('denied')}
          >
            Decline
          </button>
          <button
            type="button"
            className="rounded-md bg-primary px-3 py-1.5 text-sm text-primary-foreground"
            onClick={() => decide('granted')}
          >
            Accept
          </button>
        </div>
      </div>
    </div>
  );
}
