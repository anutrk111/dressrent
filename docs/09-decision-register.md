# Decision register

## Confirmed business decisions

All BR requirements in the business baseline reflect explicit conversation decisions or recommendations subsequently accepted by the user.

The software's public name is intentionally omitted from these documents. Helios Micro Systems is the author. The requested private repository identifier is dressrent.

## Engineering proposals adopted for this blueprint

| ID | Proposal | Reason |
| --- | --- | --- |
| ADR-01 | Modular Rust/Axum API with one transactional PostgreSQL database and separate worker | Keeps stock, slots, booking and money updates consistent |
| ADR-02 | Next.js website/admin and React Native/Expo Android/iPhone app | Shared TypeScript client knowledge, with native staff/customer use |
| ADR-03 | PostgreSQL as allocation authority, Redis for acceleration and scheduling assistance | Database constraints protect against overlapping reservations |
| ADR-04 | Designs, variants and physical units as separate entities | Same-size pieces have independent occupancy and condition |
| ADR-05 | Separate listing commitment, custody, readiness and reservation states | Owner-held inventory can be committed without being physically company-held |
| ADR-06 | Payment allocations and ledger by order item | Enables one captured payment with independent returns and refunds |
| ADR-07 | Durable outbox, idempotency and reconciliation | Safe external calls despite retries, duplicates and unknown outcomes |
| ADR-08 | Immutable booking and agreement versions | Preserves accepted prices/policies after Admin edits |
| ADR-09 | One role-aware mobile application with scoped Staff Mode | Supports the agreed app operations and shared identities |
| ADR-10 | Original checkout confirmation is atomic for all requested allocations | A late capture has a deterministic full-confirm or full-refund outcome |
| ADR-11 | Financial work queued on assessment day with completion tracked independently | Distinguishes company processing from provider/bank finality |
| ADR-12 | Candidate gateway adapter, independently validated UPI payout adapter | Gateway collection and owner disbursement have different capabilities |

These are proposed technical decisions, not software already implemented.

## Open business interpretations

| ID | Issue | Proposed treatment | Impact |
| --- | --- | --- | --- |
| O-01 | “Collect before booking” versus paid future bookings while owner holds piece | Allow paid future booking of approved committed stock with collection/cleaning lead time, require READY for immediate dispatch | Needs one final policy choice before booking implementation |
| O-02 | One-month commitment start and meaning | Start on first publication and use one calendar month in Asia/Kolkata, retain accepted start/end instants | Exact dates affect renewal and booking horizon |
| O-03 | Booking past commitment expiry | Require full rental interval within approved term and obtain renewal before opening later dates | Prevents accepting stock without supplier commitment |
| O-04 | Capacity measured as orders, pieces or physical visits | Use physical visits, group same-address/same-slot items | Determines slot counters and dispatch effort |
| O-05 | ID deadline on multi-item orders with different dates | Cancel only due undelivered item and refund it, allow later items to remain pending until own deadline | Avoids unintended whole-order cancellation |
| O-06 | Listing terms change after owner acceptance | Obtain new supplier acceptance for changed earnings, deposit/valuation commitments or term length | Preserves supplier agreement consistency |
| O-07 | Owner payout created before a later rent refund or correction | Reverse unpaid payable, use approved company adjustment/recovery workflow if paid, never silently debit supplier | Needed for financial reversals |
| O-08 | Customer deposit returned for accurate-measurement fit issue but new damage exists | Apply the approved damage workflow before final refund, show accepted policy | Resolves overlapping fit/damage requirements |
| O-09 | Failed customer delivery and rental start | Team records reason and proposes new instants/quote before customer acceptance | Stops accidental billing from an unfulfilled delivery |
| O-10 | Late fee proceeds and damage deduction allocation | Admin approval explicitly selects ledger destination under configured rules | Customer late-fee cap alone does not define ownership |
| O-11 | Non-return after partial deposit spending | Reverse/reallocate prior late-fee entries where required, full deposit allocated once to owner | Keeps agreed full-deposit compensation consistent |
| O-12 | Calendar new blocks conflict with confirmed orders | Keep accepted booking and open operational exception, replacements/refund require approved workflow | Prevents silent inventory loss |
| O-13 | Rescheduling used to avoid cancellation bands | Define reference delivery time and policy for accepted reschedules | Needed before cancellation calculation is final |

These are implementation-sensitive questions, not reasons to repeat settled requirements. Resolve them together during the relevant phase and record the final decision.

## Configuration values still to populate

Admin must populate per-listing rent, deposit, owner percentage, late fee, grace and penalty rounding. Also required are category photo/document rules, cancellation bands, fitting-refund policy, buffers, lead time, enabled pincodes, exact slots/capacity, reminder schedules and non-return threshold.

Tax/invoice rules, gateway charges, staff/account security settings, accounting review and provider settlement behavior need concrete integration inputs. No tax or legal conclusion is asserted by this design.

## Delivery dependencies

- Existing production implementation and test results have not been provided.
- Actual expected traffic and media sizes have not been supplied, so hardware sizing and load guarantees are open.
- Production gateway onboarding, payout availability, WhatsApp sender/templates and try-on provider are unverified.
- Android/iPhone signing, developer accounts and review approvals are unverified.
- Same-day refund means a same-day initiation/process target. Actual bank-credit time must be communicated from provider results.
- Business target remains 10 November 2026. A deployable release depends on build/test evidence and store review.

## Official technical references used

- [PostgreSQL range types and exclusion constraints](https://www.postgresql.org/docs/15/rangetypes.html)
- [Razorpay captured payment webhook events](https://github.com/razorpay/markdown-docs/blob/master/webhooks/payments.md)
- [Razorpay refund webhook events](https://github.com/razorpay/markdown-docs/blob/master/webhooks/refunds.md)
- [Expo app-store submission](https://docs.expo.dev/deploy/submit-to-app-stores/)
- [Apple app review submission](https://developer.apple.com/help/app-store-connect/manage-submissions-to-app-review/submit-an-app)

Official references ground integration mechanics. Business rules come from the conversation decisions.
