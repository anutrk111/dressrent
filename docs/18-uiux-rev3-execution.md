# UI/UX Rev-3 Execution Board

Living tracker for the Revision-3 implementation. One row per deliverable; status values: `TODO`, `IN-PROGRESS`, `REVIEW`, `DONE`, `BLOCKED (reason)`. Baseline: `origin/main @ cfb36ee`. Update on every slice PR.

## Gates

| Gate | Criterion | Status |
| --- | --- | --- |
| Gate 0 | `docs/17` inventory complete; five contracts reviewed; conflicts marked | REVIEW (artifact written; eng sign-off pending) |
| Gate 1 | Tokens/themes render all 3 apps; component-contract doc; a11y lint; shell proof slice; no legacy regression | TODO |
| Gate 2 | 15/15 admin modules audited vs docs/06 + BR + scopes; flagged rollout; zero regression | TODO |
| Gate 3 | Customer journeys e2e (paid/unpaid, expiry race, partial cancel, identity paths, refund states, try-on states) | TODO |
| Gate 4 | Expo exports + physical-device checklist (device gap stays BLOCKED until hardware) | TODO |
| Gate 5 | Visual regression, negative authz, concurrency/fault injection, observability, flags+rollback, release-gate evidence | TODO |

## Phase 0 — Contract freeze

| Item | Status |
| --- | --- |
| docs/17-ui-contract-inventory.md | REVIEW |
| C-1..C-8 conflict decisions | TODO (needs eng/security/product owners) |

## Phase 1 — Foundation

| Item | Status |
| --- | --- |
| packages/design-tokens (+tokens.css) | DONE |
| packages/ui (Tailwind v4 @theme + 26 components) | DONE |
| NativeWind theme adapter + gen script | DONE |
| docs/design-tokens.md / ui-component-contract.md / ui-style-guide.md | DONE |
| Admin shell + login + Overview + Ops-reviews proof slices | DONE |
| jsx-a11y in eslint | DONE |

## Phase 2 — Admin slices (one PR each, order fixed)

| Slice | Backend gap | Status |
| --- | --- | --- |
| 1 Ops overview + reviews | `GET /admin/metrics` | TODO |
| 2 Dispatch + tasks + custody | `GET /admin/staff-tasks|staff|visits|cleaning-jobs` (+attempt endpoint decision C-6) | TODO |
| 3 Finance (recon/refunds/payouts/settlements) | `GET /admin/refunds|payouts|settlements|orders` | TODO |
| 4 Compliance + identity review | `GET /admin/partner-applications|identity-submissions` + C3 viewer | TODO |
| 5 Valuation desk | `GET /admin/listing-applications` | TODO |
| 6 Catalog/inventory | `GET /admin/listings|units|unit-blocks` | TODO |
| 7 Planning (calendar/serviceability/slots/policy) | `GET /admin/pincodes|cities|slot-templates|slots|policy-versions` | TODO |
| 8 Assessment | `GET /admin/inspections|condition-reports` | TODO |
| 9 Agreements/rules + Renewals | `GET /admin/agreement-versions|offer-acceptances|commitments|renewal-requests` | TODO |
| 10 Try-on + Messaging | `GET/PUT /admin/tryon-settings|tryon-sessions|notifications|notification-templates` | TODO |
| 11 Content | `GET/PUT /admin/categories|compliance-requirements|content-pages` (C-5 decision) | TODO |
| 12 Security/audit | `GET/POST/DELETE /admin/users|role-bindings|audit-events` (C-8 bootstrap) | TODO |
| BFF header forwarding + media viewing path (C3/C4) | bff.ts allowlist + media view route | TODO |

## Phase 3 — Customer web

| Journey | Status |
| --- | --- |
| Discover / Listing | TODO |
| Booking + hold countdown (C2 G-T1 `server_now`) | TODO |
| Orders / identity / changes | TODO |
| Deposit/deduction/refund transparency (BR-61 compliant) | TODO |
| Try-on journey (consent/quota/flag/delete) | TODO |
| Login/account | TODO |

## Phase 4 — Mobile roles

| Role | Status |
| --- | --- |
| Customer | TODO |
| Owner | TODO |
| Boutique | TODO |
| Staff (server-confirmed OTP/custody; offline=drafts only, C-4 contract) | TODO |
| Physical device checklist | BLOCKED (no device) |

## Phase 5 — Hardening

| Item | Status |
| --- | --- |
| Visual regression baselines | TODO |
| Negative-authz e2e suite | TODO |
| Concurrency/fault-injection checks | TODO |
| Privacy-safe analytics (reuse PR #34 taxonomy; opt-in, off by default) | TODO (coordinate #34 merge) |
| Observability/alerts | TODO |
| Feature-flag + rollback proof | TODO |
| Release gate | NO-GO (all ATs evidenced, providers sandbox-verified, O-decisions resolved, devices validated) |

## PR log

| PR | Slice | Baseline | Result |
| --- | --- | --- | --- |
| #35 | Phase 0 docs (docs/17 + docs/18) | cfb36ee | OPEN — awaiting eng sign-off (Gate 0) |

## Phase 2 status — 15-module audit (Gate 2)

| Module (docs/06) | Route(s) | Endpoints | Status |
| --- | --- | --- | --- |
| Operations overview | `/`, `/ops/reviews` | metrics, ops-reviews | DONE |
| Partner compliance | `/compliance` | partner-applications + decisions | DONE |
| Valuation desk | `/valuation` | listing-applications, offers, evidence-decisions | DONE |
| Catalog & inventory | `/catalog` | listings, units, publication-decisions | DONE |
| Calendar | `/calendar` | slot-instances, templates, capacity | DONE |
| Serviceability & slots | `/calendar` tabs | cities, pincodes, templates | DONE |
| Dispatch | `/ops/dispatch`, `/ops/custody` | staff-tasks, staff, cleaning-jobs, visits, assign-task | DONE |
| Assessment | `/assessment` | inspections + record | DONE |
| Finance | `/finance/*` (5) | reconciliation, refunds, payouts, settlements, orders | DONE |
| Agreements & rules | `/settings/policy` | agreements, policy-versions | DONE |
| Renewals | `/settings/policy` | renewals | DONE |
| Try-on | `/tryon` | tryon-sessions | DONE |
| Messaging | `/messaging` | notifications, templates | DONE |
| Content | `/content` | categories, designs, variants | DONE |
| Security & audit | `/settings/security` | users, role-bindings, roles, audit-events | DONE |

Phase-2 PRs: #37 metrics · #38 dispatch · #39 finance · #40 compliance · #41 valuation · #42 catalog · #43 planning · #44 assessment · #45 agreements · #46 engagement · #47 content · #48 security. Gate 2: all 15 modules have scoped reads + screens; remaining per-module detail/actions evolve in Phase 3/4.
## Phase 3 status — customer web slices

- #49 discovery: SiteHeader + CatalogBrowser (search/category chips/cards) + listing detail
- #50 booking: /checkout quote→agreement→hold→payment; CheckoutResponse.server_now added (C-3 closed — countdown is server-skew-corrected)
- #51 orders: /account list + /orders/[id] detail (cancel w/ server refund copy, identity upload)
- #52 try-on: consent-gated upload + QUEUED→RENDERED polling; quota/feature states mapped

Gate 3 pending items: e2e for paid/unpaid/expiry race, partial-item cancel, identity resubmit — flagged for Phase 5 hardening PRs.

## Phase 4 status — mobile role slices

- #53 customer: OTP sign-in (race-safe session), catalog, orders — NativeWind
- #54 staff: task cards + pull-refresh; OTP custody flow preserved
- #55 owner+boutique: token-styled workspaces; guards/uploads intact

Gate 4 pending: Expo Android/iOS exports + physical-device validation (BLOCKED — no devices).

## Phase 5 status — hardening

- #56 negative-authz matrix: 33 Phase-2 admin GETs → 401 unauthenticated / 403 ungranted (db-tests; CI)
- jsx-a11y enforced in eslint since Phase 1; keyboard flows verified in shell components (⌘K, dialogs, selects)

### Gate evidence remaining (honest)
- axe/Playwright visual regression: NOT STARTED — needs e2e harness
- Concurrency/fault for new reads: covered by existing CR-P0 suite pattern; extend per-write-endpoint later
- Analytics wiring: reuse PR #34 taxonomy — not merged into this stack yet
- Physical device, provider sandbox, restore drills, store accounts: BLOCKED (external)
- Release gate: NO-GO until evidence exists

## C-2 progress — idempotency (PR #57)

- BFF: allowlisted `Idempotency-Key` forwarded on mutations (CSRF unchanged)
- dr-persistence::idempotency: reserve (PENDING) → run → complete (receipt) / release (failure → reusable); reuse→409 REUSED, in-flight→409 IN_PROGRESS
- dr-api::idem::wrap on: assign_task, queue_notification, request_tryon, create_registration, submit_identity, decide_registration, decide_identity, decide_evidence, create_valuation, create_offer, accept_offer, cancel_item
- Resource-scoped ops fold path ids into operation string
- Honest boundary: reservation and effect are separate txs — crash between effect and complete() replays as 409 IN_PROGRESS (full single-tx needs &mut Tx refactor of each effect fn)
- C-1 stays OPEN: require_permission callers pass None scope — tighten vs document needs business sign-off

## Phase 5 additions

- #58 payment status: owner-scoped GET /checkout-sessions/{id} (state+order_id+payment_state+server_now); /checkout 2.5s polling — no optimistic success
- #59 C-3 secure media viewer: SecureImage (300s URL refresh/drop) + /identity View dialog; identity.review enforced server-side
- #60 analytics: PR #34 module cherry-picked; track()/identify() over disabled adapter — PostHog swap is one line; authoritative events backend-only

### Closed contracts
C-2 idempotency (BFF + 12 mutations) · C-3 private media viewer · C-5 money. C-1 scope-tightening stays OPEN (business sign-off).
