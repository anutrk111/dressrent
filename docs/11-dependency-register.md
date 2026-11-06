# External dependencies

| Dependency | Owner | Status | First validation gate |
| --- | --- | --- | --- |
| OTP/SMS sender and DLT | UNASSIGNED | Credentials and onboarding unverified | P1 |
| Private object storage | UNASSIGNED | Local MinIO configured, real account unverified | P1 |
| Payment gateway | UNASSIGNED | Mock only, test keys needed | P4 |
| UPI payout account | UNASSIGNED | Provider and beneficiary onboarding unverified | P7 |
| WhatsApp sender/templates | UNASSIGNED | Consent/templates/account needed | P8 |
| Virtual try-on | UNASSIGNED | Provider and deletion capability unverified | P8 |
| Apple/Google developer accounts | UNASSIGNED | Signing/submission unverified | P0 onboarding, P10 release |
| Hosting, domain and DNS | UNASSIGNED | Unverified | P10 |
| Brand/store assets | UNASSIGNED | Unverified | P10 |
| Test devices and real inventory | UNASSIGNED | Needed for pilot | P6/P9 |
| Traffic estimate | UNASSIGNED | Not supplied | P9 load sizing |
| Tax and gateway-fee treatment | UNASSIGNED | Not supplied | P4 production capture |

## Provider idempotency capability register

P0's in-memory payment/refund/payout mock supports idempotency with exact operation/key/amount matching and explicit status lookup. Its status can deliberately regress to simulate out-of-order events. The mock's digest signature is a fixture, never a production signature scheme.

Actual payment, refund and payout providers are UNVERIFIED. P4/P7 must document supported idempotency headers, key lifetime, request-body matching, lookup by provider ID/reference, pagination and terminal outcomes from official provider documentation plus sandbox evidence.

A receipt/notes/business reference aids correlation and does not prove deduplication. If no authoritative result is available after timeout/crash, retain UNKNOWN and all money reservations, alert finance and reconcile before any resend. Manual UPI confirmations require a unique network/transaction reference and authorized review.

No onboarding request was submitted and no credentials were created by this P0 change.
