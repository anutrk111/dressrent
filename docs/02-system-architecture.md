# System architecture

Prepared by Helios Micro Systems.

## Application surfaces

| Surface | Proposed implementation | Responsibilities |
| --- | --- | --- |
| Customer mobile website | Next.js, TypeScript | Browse, try-on, checkout, documents, orders, changes and refunds |
| Shared Android/iOS app | React Native and Expo | Customer, Individual Owner, Boutique and Staff Mode with server-side role checks |
| Admin web portal | Next.js, TypeScript | Valuation, compliance, catalog, calendars, tasks, finance and policy configuration |
| API | Rust with Axum | Authorization and transactional domain operations |
| Worker process | Rust, same workspace | Holds, deadlines, notifications, refunds, payout reconciliation and cleanup |
| Try-on adapter | Provider adapter, optional separate Python worker | Async rendering, quota, deletion and failure isolation |

These are engineering proposals based on the discussed stack. Pin supported versions, SDK compatibility and licenses at implementation start.

## Deployment topology

```mermaid
flowchart TD
  Web["Customer website and Admin portal"] --> Edge["TLS ingress"]
  App["Android and iPhone app"] --> Edge
  Edge --> API["Rust modular API"]
  API --> DB["PostgreSQL"]
  API --> Cache["Redis"]
  API --> Media["Private and public object storage"]
  DB --> Jobs["Worker and reconciliation"]
  Jobs --> Providers["Payment, payout, messaging and try-on"]
  Providers --> API
```

Start with a modular monolith and separately runnable worker. Keep business transactions in one PostgreSQL database. Extract services only after observed scaling or isolation needs justify the boundary.

## Domain modules and ownership

| Module | Owns |
| --- | --- |
| Identity and access | Users, OTP sessions, roles, scopes, boutique membership |
| Partner compliance | Individual/boutique applications, verification and required documents |
| Valuation and listing | Measurement evidence, assessments, offers, consent and publication |
| Catalog and inventory | Designs, variants, physical units, listing terms and media |
| Availability | Range reservations, blocks, buffers, serviceability and capacity |
| Booking | Orders/items, accepted quotes, changes, extensions and replacements |
| Fulfilment | Task assignments, custody transfers, OTP handovers and readiness |
| Inspection | Return evidence, damage/late calculations and approval |
| Finance | Ledger, payment allocation, refunds, owner payables and UPI payouts |
| Engagement | App inbox, WhatsApp delivery, reminders and template versions |
| Try-on | Consent, jobs, quotas, generated media and deletion |
| Administration | Policy versions, staff permissions, audit and reports |

An entity belongs to one module. Other modules call its commands or consume durable events rather than editing its tables directly.

## Transaction boundaries

- A checkout transaction allocates physical units, all relevant date ranges, delivery capacity and pickup capacity together.
- Confirmation converts an active hold or obtains a fresh reservation atomically after late payment.
- Changes/extensions acquire new ranges and capacity before releasing old allocations.
- Settlement approval posts balanced ledger entries and queues refund/payout commands in the same transaction.
- External network calls happen outside database transactions through durable commands and idempotent workers.
- An outbox stores domain events with the initiating transaction. Consumers deduplicate event identifiers.
- Database constraints are authoritative. Redis assists caching, rate limits and wakeups. Expiring a Redis key alone cannot release committed inventory.

## Availability mathematics

Store UTC instants and display Asia/Kolkata. Use half-open intervals [start, end). Rental charge duration is computed from the agreed delivery and return instants in 24-hour units using the accepted rounding policy.

A reservation occupies preparation start through expected return plus cleaning/maintenance buffers. These occupancy intervals differ from billable duration. Delivery/pickup slots have capacity reservations as well.

Physical ready state controls dispatch. Future expected ready dates permit advance bookings. If an actual delay threatens a confirmed booking, create a readiness exception for replacement/refund handling.

Use PostgreSQL range exclusion on active reservations for each unit. Expired holds must be marked inactive inside a transaction before reusing their ranges. A constraint predicate must use stored status, never a moving clock such as now().

Reference — [PostgreSQL range constraints](https://www.postgresql.org/docs/15/rangetypes.html).

## Providers

Use a gateway adapter for payment orders, signed checkout callbacks, captured-payment verification, refunds and reconciliation. Razorpay is the current candidate, pending business onboarding and supported SDK validation.

UPI disbursement is a separate payout adapter. Before enabling automatic payouts, validate beneficiary onboarding, bank/payout account access and provider support. An authorized manual UPI payout can be recorded with its transaction reference and later reconciled. A payment-gateway account alone does not establish payout capability.

WhatsApp requires a connected business sender, accepted templates and delivery receipts. Store consent and delivery failures. An in-app inbox remains available.

Try-on uses a replaceable provider interface. A server-side flag, quotas and spend ceiling gate job creation. Personal photos go through private expiring URLs. Provider retention/deletion support is an integration acceptance criterion.

References — [Gateway payment events](https://github.com/razorpay/markdown-docs/blob/master/webhooks/payments.md), [refund events](https://github.com/razorpay/markdown-docs/blob/master/webhooks/refunds.md).

## Security and operations

- Server-enforced role, city, boutique and assignment scopes on every command and media download.
- Short-lived access sessions, rotated refresh sessions, OTP attempt limits and stronger Admin login protection.
- Private identity documents and assessments, public sanitized approved catalog assets.
- Random storage keys, signed uploads, MIME/size verification, image re-encoding, malware quarantine where appropriate.
- Secrets stay in deployment secret stores. Client apps receive only public configuration.
- Structured request IDs, booking/item IDs and provider event IDs in logs. Redact identity data, OTPs and payment secrets.
- Append-only audit events record approvals, old/new values, reasons and policy versions.
- Separate development, staging and production databases and provider credentials.
- Deploy containers with health/readiness checks, migration locking, backup verification and roll-forward recovery.
- Initial proposed operational targets are 99.5% monthly availability, RPO 15 minutes and RTO 4 hours, subject to hosting and cost validation. These are proposals, not measured guarantees.
- Measure checkout error rate, oversell attempts, slot saturation, ID deadline risk, cleaning exceptions, refund/payout age, queue lag and deletion failures.

## Proposed repository layout

```text
apps/web/
apps/admin/
apps/mobile/
services/api/
services/worker/
crates/domain/
crates/persistence/
crates/integrations/
packages/api-client/
contracts/openapi.yaml
db/migrations/
deploy/
docs/
```

The layout is a future implementation target. Generate client types from the API contract. Keep the same mobile app role-aware while making each role's navigation distinct.
