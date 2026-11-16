// Consent-aware web analytics — mirrors the mobile contract (privacy
// allowlist + typed events). Dispatches to GA4 gtag ONLY when consent is
// granted; denied/unknown consent suppresses all client-side sends.
// Server-side GA4 delivery (Measurement Protocol) is separate and lives
// in dr-api/dr-worker — this module never sends PII.

export type ConsentState = 'granted' | 'denied' | 'unknown';

const CONSENT_KEY = 'dr_analytics_consent';

export function getConsent(): ConsentState {
  if (typeof window === 'undefined') return 'unknown';
  const v = window.localStorage.getItem(CONSENT_KEY);
  return v === 'granted' || v === 'denied' ? v : 'unknown';
}

export function setConsent(state: ConsentState) {
  if (typeof window === 'undefined') return;
  window.localStorage.setItem(CONSENT_KEY, state);
}

/// Per-category permitted property keys — anything else is dropped.
const ALLOWED_KEYS: Record<string, Set<string>> = {
  acquisition: new Set(['source', 'route', 'referrer_tag']),
  discovery: new Set(['query_len', 'category_id', 'city_id', 'result_count', 'filters']),
  tryon: new Set(['session_id', 'result', 'latency_ms']),
  checkout: new Set(['item_count', 'slot_id', 'city_id', 'reason_code']),
};

/// Value-level patterns that mark a string sensitive anywhere.
const SENSITIVE_VALUE =
  /(\+91[6-9]\d{9}|\b\d{10}\b|@|\b\d{6}\b|https?:\/\/|s3:|sig=|token=|Bearer\s)/i;

export function allowlistProperties(
  category: string,
  props: Record<string, unknown>,
): Record<string, string | number | boolean> {
  const allowed = ALLOWED_KEYS[category] ?? new Set<string>();
  const out: Record<string, string | number | boolean> = {};
  for (const [k, v] of Object.entries(props)) {
    if (!allowed.has(k)) continue;
    if (typeof v === 'string' && SENSITIVE_VALUE.test(v)) continue;
    if (typeof v === 'object' && v !== null) continue;
    if (typeof v === 'string' || typeof v === 'number' || typeof v === 'boolean') {
      out[k] = v;
    }
  }
  return out;
}

export interface WebAnalyticsEvent {
  name: string;
  category: string;
  event_id: string;
  occurred_at: string;
  properties?: Record<string, string | number | boolean>;
}

/// Track a client-side event. No-op unless consent === 'granted'.
/// gtag is optional — absent script means silent no-op, never an error.
export function track(
  name: string,
  category: string,
  properties?: Record<string, unknown>,
) {
  if (getConsent() !== 'granted') return;
  const gtag = (window as unknown as { gtag?: (...args: unknown[]) => void }).gtag;
  if (typeof gtag !== 'function') return;
  const event: WebAnalyticsEvent = {
    name,
    category,
    event_id: crypto.randomUUID(),
    occurred_at: new Date().toISOString(),
    properties: properties ? allowlistProperties(category, properties) : undefined,
  };
  gtag('event', event.name, { ...event.properties, event_id: event.event_id });
}
