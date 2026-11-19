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
      className="fixed inset-x-0 bottom-0 z-50 border-t border-[#e6e6e6] bg-white px-6 py-4 text-[#1a1a1a]"
    >
      <div className="mx-auto flex max-w-4xl flex-wrap items-center justify-between gap-3 text-sm">
        <p className="text-[#6b6b6b]">
          We use privacy-safe analytics to improve the experience. No personal data is collected.
        </p>
        <div className="flex gap-2">
          <button
            type="button"
            className="border border-[#1a1a1a] px-4 py-2 text-[11px] tracking-[0.16em] uppercase"
            onClick={() => decide('denied')}
          >
            Decline
          </button>
          <button
            type="button"
            className="bg-[#1a1a1a] px-4 py-2 text-[11px] tracking-[0.16em] text-white uppercase"
            onClick={() => decide('granted')}
          >
            Accept
          </button>
        </div>
      </div>
    </div>
  );
}
