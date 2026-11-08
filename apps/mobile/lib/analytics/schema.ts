// Per-event property schemas — stricter than the category allowlist.
// Each event declares exactly its approved keys with type + bounds.
type PropSpec =
  | { kind: 'int'; min: number; max: number }
  | { kind: 'number'; min: number; max: number }
  | { kind: 'string'; maxLen: number }
  | { kind: 'enum'; values: readonly string[] }
  | { kind: 'uuid' }
  | { kind: 'bool' };

const ID = { kind: 'uuid' } as const;
const STR64 = { kind: 'string', maxLen: 64 } as const;
const ENUM_STATE = { kind: 'enum', values: ['PENDING', 'CONFIRMED', 'CANCELLED', 'SETTLED', 'FAILED'] } as const;
const ENUM_REASON = { kind: 'enum', values: ['CAPACITY_EXHAUSTED', 'UNIT_UNAVAILABLE', 'VALIDATION', 'POLICY_REJECTED', 'PROVIDER_FAILED', 'MODERATION'] } as const;

/// Approved properties per event — absent key = event takes no properties.
export const EVENT_SCHEMAS: Record<string, Record<string, PropSpec>> = {
  app_opened: {},
  page_viewed: { route: STR64, source: { kind: 'enum', values: ['direct', 'search', 'deeplink'] } },
  signup_started: {}, signup_completed: {}, login_completed: {},
  search_performed: { query_len: { kind: 'int', min: 0, max: 200 }, result_count: { kind: 'int', min: 0, max: 100000 } },
  filter_applied: { category_id: ID, city_id: ID },
  outfit_viewed: { category_id: ID, city_id: ID },
  wishlist_item_added: {},
  availability_checked: {},
  tryon_started: { session_id: ID }, tryon_completed: { session_id: ID, latency_ms: { kind: 'number', min: 0, max: 300000 } },
  tryon_failed: { session_id: ID, result: ENUM_REASON },
  quote_created: { item_count: { kind: 'int', min: 1, max: 50 }, city_id: ID },
  quote_revised: { item_count: { kind: 'int', min: 1, max: 50 } },
  quote_accepted: { item_count: { kind: 'int', min: 1, max: 50 } },
  checkout_started: { item_count: { kind: 'int', min: 1, max: 50 } },
  checkout_validation_failed: { reason_code: ENUM_REASON },
  payment_initiated: { item_count: { kind: 'int', min: 1, max: 50 } },
  booking_confirmed: { order_id: ID, item_id: ID, state: ENUM_STATE },
  booking_cancelled: { order_id: ID, item_id: ID, reason_code: ENUM_REASON },
  refund_reserved: { order_id: ID, item_id: ID },
  refund_completed: { order_id: ID, item_id: ID, state: ENUM_STATE },
  order_settled: { order_id: ID, item_id: ID, state: ENUM_STATE },
  supplier_application_started: { partner_id: ID },
  supplier_application_submitted: { partner_id: ID, application_id: ID },
  listing_submitted: { partner_id: ID },
  listing_published: { partner_id: ID },
  listing_rejected: { partner_id: ID, reason_code: ENUM_REASON },
};

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;
const SENSITIVE = /(\+91[6-9]\d{9}|@|\b\d{6}\b|https?:\/\/|sig=|token=)/i;

/// Validate + return only schema-approved properties — a new object, no mutation.
export function validateProps(
  name: string,
  props: Record<string, unknown>,
): Record<string, string | number | boolean> {
  const schema = EVENT_SCHEMAS[name];
  if (!schema) return {}; // unknown event → no properties survive
  const out: Record<string, string | number | boolean> = {};
  for (const [k, v] of Object.entries(props)) {
    const spec = schema[k];
    if (!spec) continue; // key not in this event's schema → drop
    if (typeof v === 'object' && v !== null) continue;   // no nesting
    switch (spec.kind) {
      case 'int':
        if (typeof v === 'number' && Number.isInteger(v) && v >= spec.min && v <= spec.max) out[k] = v;
        break;
      case 'number':
        if (typeof v === 'number' && Number.isFinite(v) && v >= spec.min && v <= spec.max) out[k] = v;
        break;
      case 'string':
        if (typeof v === 'string' && v.length <= spec.maxLen && !SENSITIVE.test(v)) out[k] = v;
        break;
      case 'enum':
        if (typeof v === 'string' && (spec.values as readonly string[]).includes(v)) out[k] = v;
        break;
      case 'uuid':
        if (typeof v === 'string' && UUID.test(v)) out[k] = v;
        break;
      case 'bool':
        if (typeof v === 'boolean') out[k] = v;
        break;
    }
  }
  return out;
}
