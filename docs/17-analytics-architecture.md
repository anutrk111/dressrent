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

## Domain B dashboards (Phase 1)

Six permission-gated PostgreSQL endpoints serve the admin Analytics section (`/api/v1/admin/analytics/{overview,revenue,bookings,inventory,funnel,partners}`). Query params `from`/`to` are IST dates (inclusive, max 366 days); `city` = UUID | `unassigned` | omitted; `compare=true` returns the immediately preceding equal-length window. Response envelope: `{current, previous, money_visible, window{from,to,bucket}, request_id}` — paise fields serialize `null` when the caller lacks `finance.manage`; `/revenue` additionally requires `finance.manage` outright. Access needs `analytics.view` (ADMIN, FINANCE, OPS_MANAGER; city-scoped bindings must pass `city=`).

Metric definitions (authoritative): bookings/items = orders+order_items by `orders.created_at`; captured = payments state CAPTURED/REFUND_PENDING/REFUNDED, `captured_at` in range, `verified_by` set; rent/deposit = payment_allocations split; refunded = COMPLETED refund_requests by `created_at`; pending refunds = RESERVED/EXECUTING/UNKNOWN point-in-time; net = captured − refunded; company revenue / owner share / payable / deductions = non-VOID settlements by `created_at`; payouts = COMPLETED payouts by `created_at`; AOV = captured ÷ captured payments; cancellations by `created_at` (rate ÷ items booked); lead/rental days from `lower(rental_range)`; utilization = confirmed RESERVATION occupancy ∩ window ÷ non-RETIRED units × window; readiness/custody mix = point-in-time garment_units; slot capacity = confirmed ÷ capacity by kind; top/idle listings; funnel = quotes → holds → payments → captured → orders + hold-expiry rate + try-ons; partners = per-partner listings, items, rent GMV, owner share, payouts, OPEN payable.

City attribution: `order_items.delivery_visit_id → visits.slot_id → slot_instances.city_id`; items without a delivery visit = "Unassigned". Orders/payments/refunds attribute through their items — an order spanning two cities counts in both (sum of cities can exceed "All"; shown in the UI as a caveat). Buckets are window-relative day/week slots zero-filled with `generate_series` in IST.

Demo data: `scripts/seed-analytics-demo.sh` (development only — refuses non-local DBs or prod-looking envs; `--reset` deletes only DEMO-tagged rows).
