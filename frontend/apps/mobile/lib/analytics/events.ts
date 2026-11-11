// Analytics event taxonomy — versioned, typed, privacy-allowlisted.
// Domain A (behavioral): PostHog events describing user interactions.
// Domain B (authoritative): PostgreSQL is the financial truth — these events
// are NEVER used to compute revenue, booking counts or payment reconciliation.
export type AnalyticsPlatform = 'web' | 'android' | 'ios' | 'backend';
export type EventCategory = 'acquisition' | 'discovery' | 'tryon' | 'checkout' | 'authoritative' | 'supplier';

export interface AnalyticsEvent {
  name: string;
  category: EventCategory;
  schema_version: 1;
  event_id: string;
  occurred_at: string; // ISO-8601
  actor_id?: string;   // internal user id only — NEVER phone/email/OTP
  platform: AnalyticsPlatform;
  properties?: Record<string, string | number | boolean>;
  correlation_id?: string;
}

/// Behavioral (PostHog) event names — allowlisted.
export const EVENTS = {
  app_opened: { category: 'acquisition' },
  page_viewed: { category: 'acquisition' },
  signup_started: { category: 'acquisition' },
  signup_completed: { category: 'acquisition' },
  login_completed: { category: 'acquisition' },
  search_performed: { category: 'discovery' },
  filter_applied: { category: 'discovery' },
  outfit_viewed: { category: 'discovery' },
  wishlist_item_added: { category: 'discovery' },
  tryon_started: { category: 'tryon' },
  tryon_completed: { category: 'tryon' },
  tryon_failed: { category: 'tryon' },
  quote_created: { category: 'checkout' },
  quote_revised: { category: 'checkout' },
  quote_accepted: { category: 'checkout' },
  checkout_started: { category: 'checkout' },
  checkout_validation_failed: { category: 'checkout' },
  payment_initiated: { category: 'checkout' },
  booking_confirmed: { category: 'authoritative' },
  booking_cancelled: { category: 'authoritative' },
  refund_reserved: { category: 'authoritative' },
  refund_completed: { category: 'authoritative' },
  order_settled: { category: 'authoritative' },
  supplier_application_started: { category: 'supplier' },
  supplier_application_submitted: { category: 'supplier' },
  listing_submitted: { category: 'supplier' },
  listing_published: { category: 'supplier' },
  listing_rejected: { category: 'supplier' },
} as const;

/// Authoritative events — emitted ONLY by verified backend state
/// transitions / the outbox consumer. Clients must not emit these.
export const AUTHORITATIVE_EVENTS = new Set<string>([
  'booking_confirmed', 'booking_cancelled', 'refund_reserved',
  'refund_completed', 'order_settled',
]);

export type ClientEventName = Exclude<EventName, keyof Pick<typeof EVENTS, 'booking_confirmed' | 'booking_cancelled' | 'refund_reserved' | 'refund_completed' | 'order_settled'>>;
export type EventName = keyof typeof EVENTS;
