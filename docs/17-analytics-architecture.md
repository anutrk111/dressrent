# Analytics Architecture — Foundation

## Two data domains (must stay separate)

- **Domain A — Behavioral (PostHog):** how users navigate, search, browse,
  wishlist, try-on and move through the checkout funnel. Best-effort,
  non-blocking, never authoritative.
- **Domain B — Authoritative (PostgreSQL):** amounts, booking states,
  settlements, ledgers, refunds, payouts. Financial truth lives only here.

Client-side PostHog events are **never** used to compute revenue, confirmed
bookings or payment reconciliation.

## Non-blocking guarantee

Analytics capture is fire-and-forget. If PostHog/Sentry/their network is
down, browsing, booking, payment, refund and inventory operations are
unaffected. Checkout transactions never wait on telemetry delivery.

## Components

- `apps/mobile/lib/analytics/events.ts` — versioned event taxonomy
  (acquisition / discovery / tryon / checkout / authoritative / supplier).
- `apps/mobile/lib/analytics/privacy.ts` — allowlist scrub: phone, email,
  OTP, tokens, signed URLs, identity documents, photos, bank details,
  free-text payloads are stripped or rejected before dispatch.
  `actor_id` must be an internal UUID — never phone/email/OTP.
- `apps/mobile/lib/analytics/index.ts` — `AnalyticsAdapter` interface,
  `disabledAnalytics` (default no-op), `fakeCollector` (tests), `buildEvent`
  (validates + scrubs).

## Identity lifecycle

Anonymous id → `identify(internal_uuid)` on login → `reset()` on logout or
account switch. Shared-device sessions must not leak identities.

## Authoritative events

`booking_confirmed`, `refund_completed`, `order_settled`, etc. are emitted
from verified backend state transitions (outbox consumer), never from
optimistic client UI updates.

## Deployment posture

- Analytics **disabled by default** (`*_ANALYTICS_ENABLED` flag).
- Self-hosted PostHog: optional isolated compose profile; its datastore and
  credentials are separate from the transactional DB. Not yet deployed.
- Sentry: evaluated separately; disabled-by-default adapter planned.
- No external telemetry until environment + privacy review approves it.

## Outbox forwarding (designed, not yet wired)

A dedicated consumer reads committed `outbox_events` through an allowlist +
schema version and forwards to PostHog with idempotency keys and durable
retries. PostHog failure must never roll back a business transaction.
