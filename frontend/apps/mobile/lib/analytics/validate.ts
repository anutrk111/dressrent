// Trusted dispatch-boundary validator — every adapter's capture() runs this.
// Incoming values are treated as untrusted regardless of TS types.
import type { AnalyticsEvent, AnalyticsPlatform } from './events.ts';

const PLATFORMS = new Set<AnalyticsPlatform>(['web', 'android', 'ios', 'backend']);
const CATEGORIES = new Set(['acquisition', 'discovery', 'tryon', 'checkout', 'authoritative', 'supplier']);
const SAFE_ID = /^[A-Za-z0-9_:-]{1,128}$/;

/// Runtime validation of a fully-constructed event — a direct capture()
/// cannot bypass sanitization. Returns the event or throws.
export function validateEvent(e: unknown): AnalyticsEvent {
  const ev = e as Record<string, unknown> | null;
  if (!ev || typeof ev !== 'object') throw new Error('invalid event');
  if (typeof ev.name !== 'string' || !ev.name) throw new Error('name required');
  if (typeof ev.category !== 'string' || !CATEGORIES.has(ev.category))
    throw new Error('unknown category');
  if (ev.schema_version !== 1) throw new Error('bad schema_version');
  if (typeof ev.event_id !== 'string' || !SAFE_ID.test(ev.event_id))
    throw new Error('bad event_id');
  if (typeof ev.occurred_at !== 'string' || Number.isNaN(Date.parse(ev.occurred_at)))
    throw new Error('bad occurred_at');
  if (typeof ev.platform !== 'string' || !PLATFORMS.has(ev.platform as AnalyticsPlatform))
    throw new Error('bad platform');
  if (ev.actor_id !== undefined && (typeof ev.actor_id !== 'string' || !/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(ev.actor_id)))
    throw new Error('actor_id must be an internal UUID');
  if (ev.correlation_id !== undefined && (typeof ev.correlation_id !== 'string' || !SAFE_ID.test(ev.correlation_id)))
    throw new Error('bad correlation_id');
  if (ev.properties !== undefined) {
    if (typeof ev.properties !== 'object' || ev.properties === null || Array.isArray(ev.properties))
      throw new Error('bad properties');
    for (const v of Object.values(ev.properties as Record<string, unknown>)) {
      if (typeof v === 'object' && v !== null) throw new Error('nested properties rejected');
      if (typeof v === 'string' && /(\+91[6-9]\d{9}|@|\b\d{6}\b|https?:\/\/|sig=|token=)/i.test(v))
        throw new Error('sensitive property value rejected');
    }
  }
  return ev as unknown as AnalyticsEvent;
}
