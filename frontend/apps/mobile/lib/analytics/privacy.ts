// Privacy allowlist — only explicitly-approved fields and validated values
// reach an analytics payload. Arbitrary keys are rejected, and permitted
// string values are scanned for sensitive patterns.

/// Per-category permitted property keys — anything else is dropped.
const ALLOWED_KEYS: Record<string, Set<string>> = {
  acquisition: new Set(['source', 'route', 'referrer_tag']),
  discovery: new Set(['query_len', 'category_id', 'city_id', 'result_count', 'filters']),
  tryon: new Set(['session_id', 'result', 'latency_ms']),
  checkout: new Set(['item_count', 'slot_id', 'city_id', 'reason_code']),
  authoritative: new Set(['order_id', 'item_id', 'state', 'reason_code']),
  supplier: new Set(['partner_id', 'application_id', 'state']),
};

/// Value-level patterns that mark a string sensitive anywhere.
const SENSITIVE_VALUE =
  /(\+91[6-9]\d{9}|\b\d{10}\b|@|\b\d{6}\b|https?:\/\/|s3:|sig=|token=|Bearer\s)/i;

/// Returns only allowlisted keys for the event's category, with every string
/// value checked for sensitive content. Nested objects are rejected.
export function allowlistProperties(
  category: string,
  props: Record<string, unknown>,
): Record<string, string | number | boolean> {
  const allowed = ALLOWED_KEYS[category] ?? new Set<string>();
  const out: Record<string, string | number | boolean> = {};
  for (const [k, v] of Object.entries(props)) {
    if (!allowed.has(k)) continue;                    // not allowlisted → drop
    if (typeof v === 'string' && SENSITIVE_VALUE.test(v)) continue; // sensitive value
    if (typeof v === 'object' && v !== null) continue;               // no nesting
    if (typeof v === 'string' || typeof v === 'number' || typeof v === 'boolean') {
      out[k] = v;
    }
  }
  return out;
}

/// actor_id must be an internal UUID — never a phone/email/OTP.
export function isAllowedActorId(id: string): boolean {
  return /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(id);
}
