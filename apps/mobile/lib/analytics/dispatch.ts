// Centralized trusted dispatch pipeline — every transport adapter uses this.
import { AUTHORITATIVE_EVENTS, EVENTS } from './events.ts';
import type { AnalyticsEvent, AnalyticsPlatform } from './events.ts';
import { allowlistProperties } from './privacy.ts';
import { validateEvent } from './validate.ts';

const CLIENT_PLATFORMS = new Set<AnalyticsPlatform>(['web', 'android', 'ios']);

/// Trusted pipeline: validate → taxonomy category → allowlist → client/backend
/// isolation. Returns a sanitized event or throws.
export function dispatchEvent(raw: unknown): AnalyticsEvent {
  const e = validateEvent(raw);
  const spec = EVENTS[e.name as keyof typeof EVENTS];
  if (!spec) throw new Error(`unknown event name: ${e.name}`);
  if (e.category !== spec.category) throw new Error('category mismatch');
  // Re-allowlist against the real taxonomy — constructed events can't smuggle keys.
  e.properties = e.properties ? allowlistProperties(spec.category, e.properties) : undefined;
  return e;
}

/// Client adapter: never emits authoritative events, even if platform says backend.
export function clientAdapter(inner: { capture: (e: AnalyticsEvent) => void }) {
  return {
    capture(e: unknown) {
      const ev = dispatchEvent(e);
      if (AUTHORITATIVE_EVENTS.has(ev.name)) throw new Error('authoritative events are backend-only');
      inner.capture(ev);
    },
    identify() {},
    reset() {},
  };
}

/// Backend adapter: may emit authoritative events but only via trusted dispatch.
export function backendAdapter(inner: { capture: (e: AnalyticsEvent) => void }) {
  return {
    capture(e: unknown) {
      const ev = dispatchEvent(e);
      if (!CLIENT_PLATFORMS.has(ev.platform) && ev.platform !== 'backend')
        throw new Error('bad backend platform');
      inner.capture(ev);
    },
    identify() {},
    reset() {},
  };
}

/// Consent-aware wrapper: disabled by default, explicit consent required.
export function consentAdapter(inner: { capture: (e: AnalyticsEvent) => void; identify: (id: string) => void; reset: () => void }) {
  let enabled = false;
  let consented = false;
  return {
    configure(v: boolean) { enabled = v; },
    setConsent(v: boolean) { consented = v; if (!v) inner.reset(); },
    capture(e: unknown) {
      if (!enabled || !consented) return; // never throws into business paths
      try { inner.capture(dispatchEvent(e)); } catch { /* drop invalid events */ }
    },
    identify(id: string) { if (enabled && consented) inner.identify(id); },
    reset() { inner.reset(); },
  };
}
