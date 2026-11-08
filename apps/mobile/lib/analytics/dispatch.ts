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
export function clientAdapter(inner: {
  capture: (e: AnalyticsEvent) => void;
  identify: (id: string) => void;
  reset: () => void;
}) {
  return {
    capture(e: unknown) {
      const ev = dispatchEvent(e);
      if (AUTHORITATIVE_EVENTS.has(ev.name)) throw new Error('authoritative events are backend-only');
      inner.capture(ev);
    },
    identify(id: string) { inner.identify(id); },
    reset() { inner.reset(); },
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
/// identify/reset never throw into business paths; configure(false) and
/// setConsent(false) clear identity + pending events.
export function consentAdapter(inner: { capture: (e: AnalyticsEvent) => void; identify: (id: string) => void; reset: () => void }) {
  let enabled = false;
  let consented = false;
  return {
    setConsent(v: boolean) {
      consented = v;
      if (!v) { try { inner.reset(); } catch { /* safe */ } }
    },
    capture(e: unknown) {
      if (!enabled || !consented) return; // never throws into business paths
      try { inner.capture(dispatchEvent(e)); } catch { /* drop invalid events */ }
    },
    identify(id: string) {
      if (!enabled || !consented || !/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(id)) return;
      try { inner.identify(id); } catch { /* adapter failure must not break workflows */ }
    },
    reset() { try { inner.reset(); } catch { /* safe */ } },
    configure(v: boolean) {
      enabled = v;
      if (!v) { consented = false; try { inner.reset(); } catch { /* safe */ } }
    },
  };
}

/// Factory — the ONLY supported way to compose a client analytics adapter.
/// Order: consent → client-only → validate → allowlist → safe transport.
export function createClientAnalytics(inner: { capture: (e: AnalyticsEvent) => void; identify: (id: string) => void; reset: () => void }) {
  const client = clientAdapter(inner);
  return consentAdapter(client);
}
