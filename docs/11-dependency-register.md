# External dependencies

| Dependency | Owner | Status | First validation gate |
| --- | --- | --- | --- |
| OTP/SMS sender and DLT | UNASSIGNED | Credentials and onboarding unverified | P1 |
| Private object storage | UNASSIGNED | Local MinIO dev only; SigV4 is probe helper, no verified prod adapter | P1 |
| Payment gateway | UNASSIGNED | Mock only, test keys needed | P4 |
| UPI payout account | UNASSIGNED | Probe support only; no verified provider credentials/onboarding | P7 |
| WhatsApp sender/templates | UNASSIGNED | Consent/templates/account needed | P8 |
| Virtual try-on | UNASSIGNED | Provider and deletion capability unverified | P8 |
| Apple/Google developer accounts | UNASSIGNED | Signing/submission unverified | P0 onboarding, P10 release |
| Hosting, domain and DNS | UNASSIGNED | Unverified | P10 |
| Brand/store assets | UNASSIGNED | Unverified | P10 |
| Test devices and real inventory | UNASSIGNED | Needed for pilot | P6/P9 |
| Traffic estimate | UNASSIGNED | Not supplied | P9 load sizing |
| Tax and gateway-fee treatment | UNASSIGNED | Not supplied | P4 production capture |

## P1 implementation notes

- OTP rate limiting is database-authoritative (challenge count per mobile per window); Redis is not required for correctness.
- OTP codes are never logged or returned; OTP_FIXED_CODE is development-only and rejected by startup guard G2.
- Admin/staff login is login ID + password only (single factor — recorded decision; do not describe as multi-factor).
- Mock ObjectStore supports put/get/delete in memory only; real S3 adapter and presigned PUT remain BLOCKED pending sandbox credentials. Upload/download URLs are HMAC-signed API paths in mock mode.
- Image validation is magic-byte sniffing; full re-encode is deferred to the real storage adapter work.
- Refresh sessions rotate with family revocation on reuse; OTP consumption is a single atomic conditional update.
- identity_submissions/verification_decisions/customer_verification tables exist; no customer-purpose submission endpoint exists until P5.

## Provider idempotency capability register

P0's in-memory payment/refund/payout mock supports idempotency with exact operation/key/amount matching and explicit status lookup. Its status can deliberately regress to simulate out-of-order events. The mock's digest signature is a fixture, never a production signature scheme.

Actual payment, refund and payout providers are UNVERIFIED. P4/P7 must document supported idempotency headers, key lifetime, request-body matching, lookup by provider ID/reference, pagination and terminal outcomes from official provider documentation plus sandbox evidence.

A receipt/notes/business reference aids correlation and does not prove deduplication. If no authoritative result is available after timeout/crash, retain UNKNOWN and all money reservations, alert finance and reconcile before any resend. Manual UPI confirmations require a unique network/transaction reference and authorized review.

No onboarding request was submitted and no credentials were created by this P0 change.

## CR-P0-03 payment webhook ingestion (internal contract)

- Baseline scheme: HMAC-SHA256 hex of the RAW request body keyed by `GATEWAY_WEBHOOK_SECRET`, compared in constant time, header `x-provider-signature`, 64 KiB body cap. Missing secret fails closed (503). The earlier unkeyed SHA-256 fixture was removed; production config already rejects a missing or development-shaped secret.
- Receipt: inbox row (`provider_events`) and outbox work item commit in one transaction; a 2xx is sent only after both are durable. Same event id with different bytes quarantines the stored event and is audited.
- Processing: the worker (`payment.event` outbox kind) runs the single capture transaction. Permanent faults (amount/currency/reference mismatch, malformed) are `QUARANTINED`; transient faults are `RETRYABLE` with outbox backoff; five failed attempts become `DEAD`. `QUARANTINED`/`DEAD`/stale `PROCESSING` events are the reconciliation queue.
- BLOCKED (external): the payment provider is not yet named. The provider's actual header name, signature algorithm, replay window, lookup API and idempotency guarantees must be recorded here with sandbox evidence before real capture is enabled. Razorpay is a candidate only; no provider behaviour is assumed by this code.

## Adapter verification (main @ 0447a24, code review)

| Provider | Status | Evidence |
|---|---|---|
| Razorpay payments | PROBE SUPPORT ONLY — credentials NOT configured/verified | `dr-integrations/probe.rs` HttpTransport can reach `api.razorpay.com/v1/orders?count=1` for connectivity checks (status-only). This is probe support, NOT a configured provider credential or onboarding. No order create/capture adapter; a generic internal HMAC webhook contract exists but is NOT Razorpay-specific signature verification and has not been verified against Razorpay. |
| RazorpayX payouts | PROBE SUPPORT ONLY — credentials NOT configured/verified | Same connectivity probe path (`/v1/contacts`). No payout/refund execution adapter; no verified onboarding. |
| OTP/SMS | BLOCKED | `notifications.rs` persists queue rows; no SMS/WhatsApp provider delivery adapter found. |
| WhatsApp | BLOCKED | Same as OTP — queue-only. |
| S3/storage | PARTIAL — dev MinIO only; SigV4 code is probe/signing helper | `sigv4_authorization` in probe.rs exists for connectivity probes, NOT a production object-storage adapter; no verified upload/download flow against real storage. |
| Try-on | BLOCKED | `tryon_sessions` DB-tracked + admin list; no provider adapter — sessions cannot actually run. |

**Release verdict: NO-GO** — no sandbox credentials available in env; all provider integrations are config-store + connectivity probe at best. No payment/OTP/media/try-on flow is sandbox-verified.
