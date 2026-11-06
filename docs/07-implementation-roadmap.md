# Implementation roadmap

Business launch target is 10 November 2026. Planning baseline is 6 November 2026 in Asia/Kolkata. The repository inspected at planning time contained only an initial README.

Phases below are dependency gates, not a promise that the complete platform can be built, validated and accepted by mobile stores in the remaining time. All three channels and all three supplier types remain the requested launch scope. Public release requires evidence for each gate.

## Delivery ownership

| Workstream | Responsibility |
| --- | --- |
| Product/business | Resolve the small open-item register and approve policies/agreements |
| Backend | Domain invariants, API, migrations, provider commands and finance |
| Web/admin | Customer website and scoped operational dashboards |
| Mobile | Customer, owner, boutique and Staff Mode on Android and iPhone |
| Operations | Photos, category measurements, real garment data, pincodes and slots |
| Finance/integrations | Gateway, UPI payouts, refunds, templates and reconciliation |
| QA/release | Acceptance evidence, load checks, security, restore and store release |

These are work roles for implementation planning. No agents or staff have been assigned automatically.

## P0 — Baseline and release prerequisites

Create the monorepo layout, pinned toolchains, format/build checks, environments, secret handling and API-contract process. Confirm brand assets, accepted business copy, category evidence requirements, custody eligibility and minimum commitment definition.

Prepare Apple/Google developer accounts, signing ownership, app identifiers, domain/DNS, production gateway onboarding, WhatsApp sender/templates, payout method and try-on account. Track each provider credential and approval as a release dependency.

Exit gate — reproducible foundation builds on each platform and named owners for every external dependency.

Executable phase commands and transaction refinements are in [the implementation plan](10-implementation-plan.md).

## P1 — Identity, roles and media

Create minimum partner/boutique identity tables before role bindings and memberships. Implement OTP sessions, shared customer/supplier identity, boutique memberships, role scopes, private uploads, document correction and reviewer decisions. Mobile role selection is based on server capabilities.

Exit gate — a boutique staff member cannot access another boutique, and field staff cannot read customer identity documents.

## P2 — Applications, valuation and listing terms

Implement Individual, Boutique and company inventory submissions, category photo requirements, measurement records, assessments, commercial offers, checkbox consent, compliance gates, listing publication and renewal.

Exit gate — all three supplier types can produce an approved listing with immutable term and evidence versions. Expired/unaccepted offers cannot publish.

## P3 — Units, calendars and slot capacity

Implement multi-size/multi-piece designs, unit serials, occupancy ranges, buffers, maintenance blocks, pincodes, lead time, booking horizon, maximum duration and shared city slot capacity.

Exit gate — simultaneous operations cannot reserve the same unit or exceed slot capacity. Delisting stops new commitments without deleting existing booking history.

## P4 — Customer checkout and payment

Start balanced capture ledger entries and refund obligations here. Validate real gateway capture, refund and reconciliation in this phase.

Implement discovery/detail pages, measurements, per-item date/slot selection, multi-supplier cart, 24-hour pricing, accepted quotes, 10-minute holds, one gateway payment, captured-event verification, late-payment recheck and per-item payment allocations.

Exit gate — duplicate callbacks, browser closure and an expired hold produce one correct paid booking or one correct full-refund obligation.

## P5 — Paid customer verification and booking changes

Implement post-payment ID submission/reuse, deadline cancellation, date/slot changes, extensions, individual-item cancellations and replacement offers. Show preserved terms and new quotes explicitly.

Exit gate — no unverified customer delivery and no unpaid extension. Accepted resources cannot be lost when a proposed change fails.

## P6 — Staff operations and custody

Implement task assignment, owner collection, cleaning jobs, readiness, customer delivery/pickup, grouped OTP manifests, attempt evidence, late cause classification and owner handback.

Exit gate — customer and owner transfers work from the mobile app, exact item manifests reconcile, and company delays never create customer late charges.

## P7 — Return assessment and finance

Implement comparison evidence, authorized deductions, deposit cap, grace/day policies, same-day refund queue, UPI payout queue, cancellation-share settlement, repair allocation, non-return approval and company-custody compensation.

Exit gate — item-level ledger balances, refund and payout limits survive retries, and every financial command reconciles to provider/manual references.

## P8 — Messaging and virtual try-on

Implement durable app inbox, WhatsApp templates, Admin reminders, renewal consent, quota-limited try-on, customer download/deletion and automatic/provider cleanup.

Exit gate — failures are visible/retryable, deleting an in-flight try-on prevents later results from becoming visible, and jobs stop when disabled or quota is exhausted.

## P9 — Full system validation

Run the acceptance plan, concurrency tests, authorization checks, a representative Raipur pilot, payment/refund/payout reconciliation and backup restore. Load targets follow expected launch traffic, which has not yet been supplied.

Exit gate — real end-to-end booking for all supplier categories and all channels, plus tested cancellation, replacement, lost/damaged clothing and item-level refund.

## P10 — Store submission and production release

Configure and verify production providers already exercised in P1 (OTP/storage), P4 (gateway/refunds), P7 (UPI payout) and P8 (messaging/try-on).

Build signed Android/iOS releases, complete store listings/privacy declarations, submit for review, and record actual approval/release status. Release the web/admin applications through staged deployment with rollback instructions.

Store upload is a distinct step from public review approval. App availability on 10 November cannot be inferred from a successful build or upload.

References — [Expo store submission](https://docs.expo.dev/deploy/submit-to-app-stores/), [Apple review submission](https://developer.apple.com/help/app-store-connect/manage-submissions-to-app-review/submit-an-app).

Exit gate — live approved Android and iPhone listings, live mobile website, working production integrations, monitoring, backup and named operational support.

## Start order

Backend schema/API foundation precedes clients' data integration. P2 and P3 establish eligibility before checkout. Payment allocations precede settlement. Field evidence precedes financial approvals. Payouts/refunds and mobile store status precede a production-ready claim.

During implementation, convert each phase into small repository tasks with owner, dependency, acceptance evidence and status. Avoid assigning completion dates until the current build state and available team capacity are known.
