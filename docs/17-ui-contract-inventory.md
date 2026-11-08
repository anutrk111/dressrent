# UI Contract Inventory — Phase 0 (UI/UX Revision 3)

Status: **Gate-0 artifact — documentation only, no code changes.**
Baseline: `origin/main` @ `cfb36ee07d2355c24a597dc62b55ada76203118c` (branch `docs/uiux-phase0-inventory`).
Prepared: 8 November 2026 (IST). Every claim below was generated from the code at this SHA, not from prose docs.

Authority order: `AGENTS.md` → `docs/01` (BR-01..65) → `docs/09` (O-01..13 PROPOSED) → `docs/06` (15 modules + journeys) → code/migrations → `docs/08`, acceptance evidence, tests.

---

## 1. Snapshot

### 1.1 Repository state at review

| Item | Value |
| --- | --- |
| Reviewed SHA | `cfb36ee` (`origin/main`, merge of PR #32) |
| Working branch at review | `feat/dressrent-analytics-foundation` @ `baea578` (PR #34 — adds mobile analytics lib + `docs/17-analytics-architecture.md`; no API/route changes) |
| Open PR #33 | `docs/dressrent-cr2-phase-c` — OPEN, MERGEABLE, CI green. Adds `docs/15-acceptance-evidence.md`, `docs/16-release-gates.md`, `scripts/validate-at-matrix.sh`, `scripts/backup-restore-drill.sh`, AT tests. **Its AT counts (25 PASS/22 GAP/1 BLOCKED) are a PR artifact, not main-branch evidence.** Files do not exist on main. |
| Open PR #34 | `feat/dressrent-analytics-foundation` — OPEN. Typed, privacy-allowlisted analytics foundation (`apps/mobile/lib/analytics/*`). Phase-5 must reuse this taxonomy; do not duplicate or enable third-party telemetry by default. |
| Route count | **62 `/api/v1` route registrations** (64 method endpoints — `/media/{id}/content` carries PUT+GET, `/admin/booking-policy` carries GET+PATCH) + `/healthz` + `/readyz` + dev-only `/__test/echo` (re-counted from `services/dr-api/src/lib.rs` at this SHA) |
| Docs numbering | `docs/17-analytics-architecture.md` exists only on PR #34's branch. This file is `docs/17-ui-contract-inventory.md` on this branch — distinct names, no conflict, but renumber one if both land. |

### 1.2 Components

| Surface | Path | State |
| --- | --- | --- |
| API | `services/dr-api` (axum) + `services/dr-worker` | 62 `/api` registrations (§2); worker consumes `outbox_events` + `scheduled_commands` |
| Crates | `dr-config`, `dr-domain`, `dr-integrations`, `dr-persistence` | Ports/adapters; only `MockProvider` exists; `validate_registry` whitelists `mock`/`disabled` only |
| Web | `apps/web` (Next 16/React 19) | home, `listing/[id]`, `orders/[id]`, `account`, `login` + BFF routes; inline styles |
| Admin | `apps/admin` (Next 16/React 19) | one page, 6 tabs (Operations/Policy/Serviceability/Slots/Finance/Dispatch) + login + BFF; inline styles |
| Mobile | `apps/mobile` (Expo 54/RN 0.81) | tabs: index/owner/boutique/staff; `lib/` session, upload, guards + tests |
| Client | `packages/api-client` | hand-typed fns (`index.ts`, `bff.ts`) + generated `schema.d.ts` |

### 1.3 CI (extend, do not replace)

`cargo fmt/clippy/test`, db-tests, migrate + `check-invariants`, `migration-forward-check.sh`, `at-coverage.py --verify`, pnpm install/lint/typecheck, api-client + mobile tests, `openapi-check.sh`, web+admin builds, Expo export android+ios. Expo export ≠ signed build ≠ device validation.

---

## 2. Route inventory (generated from router + handlers)

Auth column legend — **pub** = no auth; **auth** = `AuthUser`; **scope(X)** = `require_permission(X[,city,boutique])`; **own+scope** = ownership OR scope; **sig** = signed-URL/HMAC capability; **sec** = webhook secret.

| # | Method + Path | Handler | Auth | Idempotency class |
| --- | --- | --- | --- | --- |
| 1 | POST /api/v1/auth/otp/request | auth::otp_request | pub | natural (challenge row/rate limits) |
| 2 | POST /api/v1/auth/otp/verify | auth::otp_verify | pub | natural (single atomic consume) |
| 3 | POST /api/v1/auth/admin-factor | auth::admin_factor | pub | natural |
| 4 | POST /api/v1/auth/refresh | auth::refresh | pub (refresh token) | natural (rotation+family revoke) |
| 5 | POST /api/v1/auth/logout | auth::logout | pub | natural |
| 6 | GET /api/v1/me | auth::me | auth | read |
| 7 | POST /api/v1/media/upload-intents | media::upload_intent | auth | **no-key** (duplicate assets possible; harmless, orphaned) |
| 8 | PUT /api/v1/media/{id}/content | media::upload_content | sig | natural (state transition, signature-bound) |
| 9 | GET /api/v1/media/{id}/content | media::download_content | sig | read; **signature+expiry checked, not viewer scope (see C3)** |
| 10 | POST /api/v1/media/{id}/finalize | media::finalize | auth+owner | natural |
| 11 | POST /api/v1/media/{id}/download-intent | media::download_intent | auth+class-scope | natural; mints 300s signed URL |
| 12 | POST /api/v1/boutiques/{id}/members | boutiques::grant_member | own(boutique owner) OR scope(boutique.members.manage) | natural |
| 13 | POST /api/v1/partner-applications | catalog::create_registration | auth | **no-key** (duplicate applications possible) |
| 14 | POST /api/v1/partner-applications/{id}/decisions | catalog::decide_registration | scope(compliance.review) | natural (state machine) |
| 15 | POST /api/v1/me/identity-submissions | catalog::submit_identity | auth+own(order owner, captured payment) | natural |
| 16 | POST /api/v1/identity-submissions/{id}/decisions | catalog::decide_identity | scope(identity.review) | natural |
| 17 | POST /api/v1/listing-applications | catalog::create_listing_application | auth | **no-key** |
| 18 | POST /api/v1/listing-applications/{id}/evidence-decisions | catalog::decide_evidence | scope(valuation.review) | natural |
| 19 | POST /api/v1/listing-applications/{id}/evidence | catalog::resubmit_evidence | auth+own | natural |
| 20 | POST /api/v1/listing-applications/{id}/valuations | catalog::create_valuation | scope(valuation.review) | natural (revisioned) |
| 21 | POST /api/v1/listing-applications/{id}/offers | catalog::create_offer | scope(pricing.set AND owner_share.set) | natural (revisioned) |
| 22 | POST /api/v1/offers/{id}/acceptances | catalog::accept_offer | auth+own(partner) | natural |
| 23 | POST /api/v1/listing-applications/{id}/publication-decisions | catalog::publication_decision | scope(publication.approve) | natural |
| 24 | POST /api/v1/listings/{id}/renewal-acceptances | catalog::renew_commitment | auth+own | natural |
| 25 | GET /api/v1/catalog | catalog::get_catalog | **pub** | read |
| 26 | GET /api/v1/listings/{id} | catalog::get_listing | auth | read |
| 27 | GET /api/v1/slots | availability::list_slots | auth | read |
| 28 | GET /api/v1/me/orders | checkout::my_orders | auth+own | read |
| 29 | GET /api/v1/me/staff-tasks | ops::my_tasks | auth+own(assigned_to) | read |
| 30 | GET /api/v1/me/partner | checkout::my_partner | auth+own | read (profile, applications, offers, listings, payable totals) |
| 31 | GET /api/v1/agreements/{kind}/current | checkout::current_agreement | auth | read |
| 32 | GET /api/v1/agreements/{id} | catalog::agreement | auth+own OR boutique member | read |
| 33 | POST /api/v1/units/{id}/blocks | availability::create_block | scope(calendar.manage) | **no-key** (duplicate blocks) |
| 34 | GET /api/v1/units/{id}/availability | availability::check_availability | auth | read |
| 35 | POST /api/v1/quotes | checkout::create_quote | auth | **no-key** (duplicate quotes; harmless, short-lived) |
| 36 | POST /api/v1/checkout-sessions | checkout::create_checkout | auth | natural (one session/hold per quote path) |
| 37 | POST /api/v1/checkout-sessions/{id}/payment-orders | checkout::create_payment_order | auth+own | natural (`payments.checkout_session_id` UNIQUE + ON CONFLICT) |
| 38 | POST /api/v1/integrations/payments/webhook | checkout::payment_webhook | sec (HMAC-SHA256 raw body) | natural (`provider_events` (provider,event_id) UNIQUE) |
| 39 | GET /api/v1/orders/{id} | checkout::get_order | own+scope(order.view) | read |
| 40 | POST /api/v1/payments/{id}/refunds | checkout::request_refund | scope(refund.execute) | **client business_ref key** (UNIQUE) |
| 41 | GET /api/v1/finance/reconciliation | checkout::reconciliation | scope(refund.execute) | read |
| 42 | POST /api/v1/refunds/{id}/reconcile | checkout::reconcile_refund | scope(refund.execute) | natural |
| 43 | POST /api/v1/order-items/{id}/reschedule | checkout::reschedule_item | auth+own | natural (state+policy gate) |
| 44 | POST /api/v1/order-items/{id}/cancel | checkout::cancel_item | auth+own | natural (state transition) |
| 45 | POST /api/v1/staff-tasks | ops::assign_task | scope(ops.assign) | **no-key — dup-risk** (double task assignment) |
| 46 | POST /api/v1/staff-tasks/{id}/complete | ops::complete_task | auth+own(assigned_to) | natural (state transition) |
| 47 | POST /api/v1/staff-tasks/{id}/transfer-otp | ops::transfer_otp | auth+own(assigned_to) | natural (new challenge; stale invalid) |
| 48 | POST /api/v1/cleaning-jobs | ops::dispatch_cleaning | scope(ops.assign) | **no-key — dup-risk** |
| 49 | POST /api/v1/cleaning-jobs/{id}/return | ops::return_cleaning | auth+own(assigned) | natural |
| 50 | GET /api/v1/units/{id}/custody | ops::custody_chain | own(partner) OR scope(order.view) | read |
| 51 | POST /api/v1/notifications | notifications::queue_notification | scope(ops.assign) | **no-key — dup-risk** (duplicate sends) |
| 52 | POST /api/v1/tryon | notifications::request_tryon | auth | **no-key — dup-risk** (quota burn on retry) |
| 53 | GET /api/v1/tryon/{id} | notifications::get_tryon | own+scope(order.view) | read |
| 54 | POST /api/v1/order-items/{id}/inspections | settlement::record_inspection | scope(inspection.review) | natural |
| 55 | POST /api/v1/order-items/{id}/settlement | settlement::create_settlement | scope(inspection.review) | natural (one settlement version — AT-47) |
| 56 | POST /api/v1/settlements/{id}/payouts | settlement::reserve_payout | scope(payout.execute) | **client business_ref key** |
| 57 | GET /api/v1/admin/booking-policy | admin::get_booking_policy | scope(policy.manage) | read |
| 58 | PATCH /api/v1/admin/booking-policy | admin::update_booking_policy | scope(policy.manage) | natural (revisioned) |
| 59 | PUT /api/v1/admin/pincodes/{pincode} | admin::set_pincode | scope(calendar.manage) | natural (upsert) |
| 60 | POST /api/v1/admin/slot-templates | admin::create_slot_template | scope(calendar.manage) | **no-key** (duplicate templates) |
| 61 | PUT /api/v1/admin/slot-templates/{id} | admin::update_slot_template | scope(calendar.manage) | natural |
| 62 | PATCH /api/v1/admin/slots/{id} | admin::set_slot_capacity | scope(calendar.manage) | natural |
| 63 | GET /api/v1/admin/ops-reviews | admin::list_ops_reviews | scope(ops.assign) | read |
| 64 | POST /api/v1/admin/ops-reviews/{id}/resolve | admin::resolve_ops_review | scope(ops.assign) | natural |

(Recheck: router registers 62 `/api/v1` `.route()` calls covering 64 method endpoints — `/media/{id}/content` (PUT+GET) and `/admin/booking-policy` (GET+PATCH) are single registrations with two methods; rows 8–9 and 57–58 expand them. Plus `/healthz`, `/readyz`, and dev-only `POST /__test/echo` behind `dev-routes` — 65 `.route()` calls total.)

### 2.1 Verified authorization facts (R3-C03 evidence)

- `has_permission` (`dr-persistence/src/access.rs`): `role_bindings` × `role_permissions`, with `(rb.city_id IS NULL OR =city)` and `(rb.boutique_id IS NULL OR =boutique)` — NULL scope = global grant. **`is_admin` is NOT consulted** — it only gates the admin-factor flow and is a UI signal. There is no built-in super-admin bypass; a Super Admin needs explicit global role_bindings for every permission used. New admin list endpoints must therefore (a) call `require_permission` and (b) scope queries in SQL by the binding's city/boutique — current `require_permission` takes city/boutique params but callers pass None, so city-scoped grants currently behave as global for those permissions. **Marked as conflict C-2 in §9.**
- Ownership patterns: `orders.user_id`, `media_assets.owner`, `partner_profiles.owner_user_id`, `boutique_memberships.scopes` (+`is_boutique_owner`), `staff_tasks.assigned_to`, agreement access via partner/boutique membership SQL.
- Self-service reads (`me/orders`, `me/staff-tasks`, `me/partner`) are already row-scoped in SQL.
- `get_catalog` is **public** (no auth) — verify intended exposure vs `docs/06` before admin reuse.

### 2.2 Idempotency classification summary (R3-C02 evidence)

- **Client business_ref keys (in body)**: `request_refund`, `reserve_payout` — replay-safe, distinct-body conflict → error. Ledger `ledger_transactions.business_ref` UNIQUE.
- **Natural (state machine / unique constraint / upsert)**: the majority — safe to retry.
- **No-key, duplicate-visible (dup-risk)**: `assign_task`, `dispatch_cleaning`, `queue_notification`, `request_tryon` (quota burn), `create_block`, `create_slot_template`, `create_registration`, `create_listing_application`, `upload_intents`, `create_quote` (harmless).
- **`Idempotency-Key` header**: honored ONLY on dev `__test/echo`. BFF (`bff.ts`) does **not** forward it — verified. Contract C4 defines where it is added; it is NOT assumed present.

---

## 3. Module × screen × API matrix

Sensitivity: PII (identity/phone), FIN (money), PRIV (evidence/private media), OPS (operational only).
Endpoint status: `exists` = route at §2; `GAP` = no route; reuse preferred — a new endpoint only for confirmed gaps.

### Module 1 — Operations overview

| Screen | reads | writes | scope | status |
| --- | --- | --- | --- | --- |
| KPI dashboard (open reviews, today deliveries, recon count, pending compliance) | `GAP GET /admin/metrics` | — | ops scope | GAP |
| Ops review queue + resolve | `admin/ops-reviews` | `ops-reviews/{id}/resolve` | ops.assign | exists |

### Module 2 — Partner compliance

| Screen | reads | writes | scope | status |
| --- | --- | --- | --- | --- |
| Applications queue (kind/state/city filter) | `GAP GET /admin/partner-applications` | — | compliance.review | GAP |
| Application detail + decision | `GAP GET /admin/partner-applications/{id}` | `partner-applications/{id}/decisions` | compliance.review | GAP read / exists write |
| Identity review queue + decision (PII viewer C3) | `GAP GET /admin/identity-submissions[/{id}]` | `identity-submissions/{id}/decisions` | identity.review | GAP read / exists write |

### Module 3 — Valuation desk

| Screen | reads | writes | scope | status |
| --- | --- | --- | --- | --- |
| Listing-applications queue | `GAP GET /admin/listing-applications` | — | valuation.review | GAP |
| Evidence gallery + clearer-evidence req | detail as above (PRIV media via C3) | `evidence-decisions` | valuation.review | GAP read / exists write |
| Valuation + offer composer | detail | `valuations`, `offers` | valuation.review; pricing.set+owner_share.set | exists write |

### Module 4 — Catalog & inventory

| Screen | reads | writes | scope | status |
| --- | --- | --- | --- | --- |
| Listings table (all states) | `GAP GET /admin/listings` | `publication-decisions` | publication.approve | GAP read |
| Units/serials table + blocks | `GAP GET /admin/units` | `units/{id}/blocks` | calendar.manage | GAP read / exists write |
| Unit custody timeline | `units/{id}/custody` | — | partner-own OR order.view | exists |

### Module 5 — Calendar

| Screen | reads | writes | scope | status |
| --- | --- | --- | --- | --- |
| Occupancy/blocks calendar | `GAP GET /admin/units` occupancy, `GAP GET /admin/unit-blocks` | `units/{id}/blocks` | calendar.manage | GAP read |
| Booking policy editor | `admin/booking-policy` | `admin/booking-policy` | policy.manage | exists |

### Module 6 — Serviceability & slots

| Screen | reads | writes | scope | status |
| --- | --- | --- | --- | --- |
| Pincode manager | `GAP GET /admin/pincodes`, `GAP GET /admin/cities` | `admin/pincodes/{pincode}` | calendar.manage | GAP read |
| Slot templates + capacity grid | `GAP GET /admin/slot-templates`, `GAP GET /admin/slots` | `slot-templates*`, `slots/{id}` | calendar.manage | GAP read / exists write |

### Module 7 — Dispatch

| Screen | reads | writes | scope | status |
| --- | --- | --- | --- | --- |
| Task board + assign (pickers) | `GAP GET /admin/staff-tasks`, `GAP GET /admin/staff` (directory), `GAP GET /admin/visits`, `GAP GET /admin/cleaning-jobs` | `staff-tasks`, `cleaning-jobs`, `cleaning-jobs/{id}/return` | ops.assign | GAP read / exists write |

### Module 8 — Assessment

| Screen | reads | writes | scope | status |
| --- | --- | --- | --- | --- |
| Inspection queue + before/after compare | `GAP GET /admin/inspections`, `GAP GET /admin/condition-reports` (tables exist) | `order-items/{id}/inspections` | inspection.review | GAP read / exists write |
| Settlement + deduction allocation | `GAP GET /admin/settlements[/{id}]` | `order-items/{id}/settlement` | inspection.review; O-10 allocation dest. PROPOSED | GAP read / exists write |

### Module 9 — Finance

| Screen | reads | writes | scope | status |
| --- | --- | --- | --- | --- |
| Reconciliation queue | `finance/reconciliation` | `refunds/{id}/reconcile` | refund.execute | exists |
| Refund queue | `GAP GET /admin/refunds` | `payments/{id}/refunds` (business_ref) | refund.execute | GAP read / exists write |
| Payout queue | `GAP GET /admin/payouts` | `settlements/{id}/payouts` (business_ref) | payout.execute | GAP read / exists write |
| Orders/ledger view | `GAP GET /admin/orders[/{id}]` (get_order usable per-id w/ order.view) | — | order.view / finance | partial |
| Metrics/reports (docs/06 reports) | `GAP GET /admin/metrics` (shared w/ M1) | — | finance/ops | GAP |

### Module 10 — Agreements & rules

| Screen | reads | writes | scope | status |
| --- | --- | --- | --- | --- |
| Agreement versions + acceptance records | `GAP GET /admin/agreement-versions`, `GAP GET /admin/offer-acceptances` | `GAP POST /admin/agreement-versions` (if versioning done in-app) | policy.manage | GAP |
| Policy revision history | `GAP GET /admin/policy-versions` | `admin/booking-policy` (exists) | policy.manage | GAP read |

### Module 11 — Renewals

| Screen | reads | writes | scope | status |
| --- | --- | --- | --- | --- |
| Commitment/renewal board (expiry, reminders) | `GAP GET /admin/commitments`, `GAP GET /admin/renewal-requests` (table exists) | `listings/{id}/renewal-acceptances` (owner-side exists) | ops/catalog scope | GAP read |

### Module 12 — Try-on

| Screen | reads | writes | scope | status |
| --- | --- | --- | --- | --- |
| Try-on jobs + quota/flag admin | `GAP GET /admin/tryon-sessions`, `GAP /admin/tryon-settings` (tryon_quota + feature_flags tables exist) | — | admin scope | GAP; `FEATURE_TRYON` env + `tryon_sessions` exist |

### Module 13 — Messaging

| Screen | reads | writes | scope | status |
| --- | --- | --- | --- | --- |
| Notification log + failures/retry | `GAP GET /admin/notifications` | `notifications` (exists write, ops.assign) | ops/messaging | GAP read |
| Template management | `GAP GET/PUT /admin/notification-templates` (table exists) | — | messaging scope | GAP |

### Module 14 — Content

| Screen | reads | writes | scope | status |
| --- | --- | --- | --- | --- |
| Category + evidence rules | `GAP GET/PUT /admin/categories`, `GAP /admin/compliance-requirements` (tables exist) | — | content/policy scope | GAP |
| Help/contact/policy copy | `GAP /admin/content-pages` (no table) | — | content scope | GAP — needs table or config file decision (O-register note) |

### Module 15 — Security & audit

| Screen | reads | writes | scope | status |
| --- | --- | --- | --- | --- |
| Users + role grants (scope picker, mandatory reason) | `GAP GET /admin/users`, `GAP GET /admin/role-bindings`, `roles`, `permissions` | `GAP POST/DELETE /admin/role-bindings` (tables exist) | admin role — **design note: Super Admin = explicit global grants, no bypass (§2.1)** | GAP |
| Audit event browser (redacted) | `GAP GET /admin/audit-events` | — | audit scope | GAP |

### 3.1 Customer journeys (web + mobile)

| Journey | reads | writes | status |
| --- | --- | --- | --- |
| Discover | `catalog` (pub), `listings/{id}`, `slots` | — | exists (needs richer listing detail? see C-3) |
| Book | `quotes`, `checkout-sessions`, `payment-orders`, `agreements/{kind}/current` | same | exists; client-key gap on `quotes` minor |
| Pay/track | `orders/{id}`, `me/orders` | — | exists |
| Identity | `me/identity-submissions` (server-gated: owner+captured payment → `PAYMENT_NOT_CAPTURED`) | same | exists |
| Changes | `order-items/{id}/reschedule|cancel` | same | exists |
| In-app inbox (P8 durable inbox) | `GAP GET /me/notifications` | — | GAP |
| Try-on | `tryon/{id}` | `tryon`, media intents | exists write; needs consent/quota error codes verified in handler |
| Deposit/deduction/refund transparency | `orders/{id}` (item states+amounts); `GAP` per-item settlement/deduction view for customer (BR-61: show deduction+reason+refund only — NO dispute submission) | — | partial/GAP |

### 3.2 Mobile roles

| Role | screens | endpoints | status |
| --- | --- | --- | --- |
| Customer | catalog→book→pay→orders→try-on | as §3.1 | exists |
| Owner | application wizard, offers, listings, custody, earnings | `partner-applications`, `listing-applications`, `me/identity-submissions`, `offers/{id}/acceptances`, `listings/{id}/renewal-acceptances`, **`me/partner` (already returns profile+applications+offers+listings+payables)** | exists (verify field completeness in Phase 2) |
| Boutique | same + members | `boutiques/{id}/members` + above | exists |
| Staff | task list→detail/manifest→OTP handover→attempts→photos | `me/staff-tasks`, `staff-tasks/{id}/complete`, `transfer-otp`, upload intents; `GAP` task-detail manifest + visit attempt record (cause/readiness/late per AT-25) | partial — attempt-recording GAP |

---

## 4. Consolidated endpoint gap list (deduped, read-first)

Admin reads (each behind matching scope; keyset pagination; SQL-level tenant filtering):

`GET /admin/metrics`, `/admin/partner-applications[/{id}]`, `/admin/identity-submissions[/{id}]`, `/admin/listing-applications[/{id}]`, `/admin/listings`, `/admin/units[+occupancy]`, `/admin/unit-blocks`, `/admin/pincodes`, `/admin/cities`, `/admin/slot-templates`, `/admin/slots`, `/admin/staff-tasks`, `/admin/staff`, `/admin/visits`, `/admin/cleaning-jobs`, `/admin/inspections`, `/admin/condition-reports`, `/admin/settlements[/{id}]`, `/admin/refunds`, `/admin/payouts`, `/admin/orders[/{id}]`, `/admin/agreement-versions`, `/admin/offer-acceptances`, `/admin/policy-versions`, `/admin/commitments`, `/admin/renewal-requests`, `/admin/tryon-sessions`, `/admin/tryon-settings`, `/admin/notifications`, `/admin/notification-templates`, `/admin/categories`, `/admin/compliance-requirements`, `/admin/content-pages`, `/admin/users`, `/admin/role-bindings` (+roles+permissions), `/admin/audit-events`.

Admin writes beyond existing: `POST/DELETE /admin/role-bindings`, `PUT /admin/categories|compliance-requirements|notification-templates|tryon-settings|content-pages`, `POST /admin/agreement-versions` (optional), staff attempt record `POST /staff-tasks/{id}/attempts` (or visit-level).

Customer: `GET /me/notifications`, customer-visible per-item settlement/deduction view.

**No fabricated actions**: every write above maps to an existing table + documented BR/workflow; BR-61 excludes customer dispute submission entirely.

---

## 5. The five technical contracts

### C1 — Permission contract

- `AuthUser` → `require_permission(user, permission, city, boutique)` → `has_permission` (role_bindings×role_permissions; NULL scope = global).
- `is_admin` = admin-factor gate + UI signal only; **never** treated as authorization. Super Admin = explicit global role_bindings (provisioned, audited); no code bypass — any proposed bypass is a security design change needing approval + tests (R3-C03).
- Every new list endpoint: `require_permission` + SQL-level scope filtering (city/boutique bound to the binding). Ownership (order.user_id, media.owner, partner owner_user_id, boutique membership scopes, task assigned_to) is checked per resource, never inferred.
- Denied semantics: 401 unauthenticated, 403 authenticated-but-denied, 404 for non-existent-or-ownership-hidden resources (existing handlers use 404 for owner-mismatch on media/orders to avoid enumeration — keep consistent).
- Negative tests mandatory per endpoint: no auth, wrong scope, cross-city, cross-boutique, unassigned staff, revoked member (AT-48 pattern).

### C2 — Booking / payment / hold contract

- Lifecycle: `quotes` → `checkout_sessions` (atomic hold: units + both slot capacities + visit refs, `hold_expires_at` returned) → `payments` → signed webhook → `provider_events` durable inbox → worker capture tx → `orders`/`order_items`.
- **Countdown UI**: needs server time. `CheckoutResponse.hold_expires_at` exists; `server_now` is NOT currently returned — gap G-T1: add `server_now` to checkout/order responses (or dedicated `GET /time`), else UI uses server `Date` header for skew correction. No countdown from client clock alone.
- **Payment truth**: UI shows capture only from `orders.state`/`payments.state` — never from gateway callback params. Expired-hold + late capture → BR-28 backend recheck (confirm or full-refund obligation) — UI polls, never decides.
- Re-quote on expiry; UI never reuses a held session. Item unavailability pre-payment → fresh accepted total (BR-30).
- Identity submission only for owning customer after captured payment — backend `submit_customer_identity` returns `PAYMENT_NOT_CAPTURED`/`FORBIDDEN`; UI hides the action otherwise.

### C3 — Private media contract

- Current: `download-intent` authorizes (owner / `identity.review` for IDENTITY / `media.private.read` for EVIDENCE/PRIVATE) → mints 300s signed URL → `GET content` verifies **signature+expiry only**. Signed URL = bearer capability until exp; **page unload revokes nothing**.
- Required design (R3-C01): authenticated binary viewing path — either (a) scoped `GET /api/v1/media/{id}/view` re-checking scope per request and streaming with `Cache-Control: private,no-store` + `Referrer-Policy: no-referrer` + content-type allowlist + audit row, or (b) BFF binary-streaming route (current BFF is `.text()`-only and must NOT be used as-is). Option (a) preferred: keeps authz at the API layer and avoids new BFF surface. Signed URLs remain for uploads/downloads where scope is checked at mint-time.
- Rules: no IDENTITY/PRIVATE thumbnails in lists (viewer-on-demand); no URLs/media in logs, analytics, telemetry, screenshots; no persistent client storage; denied/expired/cross-scope tests required. "No persistent exposure" — an authorized viewer necessarily holds ephemeral pixels; persistent storage/history is what's banned.

### C4 — Idempotency & retry contract

- **Existing natural keys honored**: `business_ref` on refund/payout bodies — UI generates one UUID per user-intent and REUSES it on retry; fresh intent = fresh ref.
- **Dup-risk endpoints** (§2.2): `assign_task`, `dispatch_cleaning`, `queue_notification`, `request_tryon`, `create_block`, `create_slot_template`, `create_registration`, `create_listing_application`, `upload_intents`. Contract: add `Idempotency-Key` support via `idempotency_records` (actor+operation+key+normalized body hash; same-key replay → stored response; different body → `IDEMPOTENCY_KEY_REUSED` 409; transactional reservation). Alternatively accept a domain natural key where cleaner (e.g. notification dedupe key). Decision recorded per endpoint in the slice PR.
- **BFF must forward** `Idempotency-Key` (allowlist) with CSRF unchanged — currently drops it (verified `bff.ts`).
- Client helper `useIdempotentMutation`: one key per intent, dedupe in-flight, disable double-submit; on `natural` endpoints dedupe+disable only. No auto-resend of UNKNOWN provider commands — reconcile only (existing behavior preserved).

### C5 — Money / ledger contract

- Server-driven states only: `pending/reserved/executing/unknown/reconciling/confirmed/failed` rendered literally; **zero optimistic success**.
- Refund ≤ cumulative capture (AT-46 pattern, conditional balance updates); per-item allocations (BR-29); deduction total ≤ item deposit (BR-54); payout via independent provider command w/ business_ref; UNKNOWN → retain reservations + reconcile before any resend (docs/11 register).
- O-07/O-10/O-11 (payout reversal, deduction allocation destination, non-return reallocation) remain PROPOSED — UI shows policy as provisional; no unapproved allocation destination picker defaults.
- All finance screens link to reconciliation view; request_id surfaced on errors for support.

---

## 6. Traceability

### 6.1 Module ↔ BR/AT anchors

| Module | BR anchors | AT anchors |
| --- | --- | --- |
| Ops overview | BR-39..42 | AT-23/24/25 |
| Partner compliance | BR-08/09/10 | AT-01/02/03/48 |
| Valuation | BR-07/11/12/13/14/15 | AT-01/02 |
| Catalog/inventory | BR-16/18/19/20 | AT-04/05/06 |
| Calendar | BR-20/23/24/25/27 | AT-10 |
| Serviceability/slots | BR-31/32 | AT-09/45 |
| Dispatch | BR-39/40/41/42/43/44 | AT-21/22/23/24/25 |
| Assessment | BR-12/52/53/54/60/62 | AT-30/31/33/39/40 |
| Finance | BR-48/50/51/55/56/57/59 | AT-11/12/13/16/17/29/33/35/36/37/38/46/47 |
| Agreements/rules | BR-15/49/63 | AT-34 |
| Renewals | BR-16/17 | AT-05/06 |
| Try-on | BR-64/65 | AT-41/42 |
| Messaging | BR-17 (reminders) | AT-43 |
| Content | BR-09/11 (config) | AT-02 |
| Security/audit | BR-05/08 + permission matrix (docs/06) | AT-03/18/23/48 |
| Customer journeys | BR-06/21/22/26..30/33..38/45..47/61 | AT-08..20/26..31 |

### 6.2 BR-61 exclusion (explicit)

No in-app customer objection/dispute submission — UI shows deduction amount, reason, refund in app/WhatsApp only. Any "dispute button/route/table/API" is prohibited unless a new business decision supersedes. Admin `ops_reviews` is an internal review mechanism, NOT customer dispute intake.

### 6.3 O-01..O-13 ledger

All 13 remain **PROPOSED** (`docs/09`). UI contract: provisional-flagged surfaces must visibly mark values provisional (existing `BookingPolicy.provisional` banner pattern — reuse); no UI may hard-commit an unapproved policy. Blocking pairs recorded in the launch plan (unchanged here).

---

## 7. Existing-frontend rollout map

| Surface | Current | Replacement | Flag/rollback |
| --- | --- | --- | --- |
| admin `page.tsx` 6 tabs | Operations/Policy/Serviceability/Slots/Finance/Dispatch inline | per-slice pages under new shell; tabs remain reachable until slice GA | `feature_flags` table exists but is UNUSED in code — wire it or env flags (decision in Phase 1) |
| admin `login` | functional OTP+PIN | restyle only | none |
| web pages | catalog/listing/orders/account/login | redesigned in place | per-page flag |
| mobile tabs | index/owner/boutique/staff | NativeWind restyle + new screens | per-role flag |
| BFF | session+proxy | unchanged except allowlisted header forwarding (C4) + optional media streaming (C3 decision) | — |

No destructive migration, no role bypass, no provider change, no secrets consumption anywhere in Phases 0–5.

## 8. Coordination notes

- **PR #33**: if it lands first, docs/15-16 + validate-at-matrix + restore drill become main's evidence baseline; this doc's AT anchors re-verified then. If this lands first, #33 rebases cleanly (no file overlap).
- **PR #34**: analytics taxonomy (`apps/mobile/lib/analytics`) reused by Phase-5 instrumentation; PostHog/third-party SDK NOT added until provider+consent decision; telemetry opt-in, disabled by default.
- `docs/17-analytics-architecture.md` (PR #34) vs this file — same docs number, different names; renumber whichever merges second.

## 9. Open conflicts / unknowns (marked, not resolved by this doc)

| ID | Conflict/unknown | Needed |
| --- | --- | --- |
| C-1 | `require_permission` callers pass `None` for city/boutique everywhere → scoped grants act global for those checks. New endpoints must pass scope params; existing semantics need a decision whether to tighten (could break live grants). | eng+security decision |
| C-2 | `get_catalog` is unauthenticated; `listings/{id}`/`slots`/`units/{id}/availability` require auth — confirm intended public surface for guest browsing (docs/06 implies discovery before login?). | product decision |
| C-3 | `server_now` not returned anywhere → countdown skew handling needs the small response addition (C2 G-T1) or Date-header reliance. | eng decision |
| C-4 | `feature_flags` table exists, unused — rollout flags mechanism to pick: table-driven vs env. | eng decision (Phase 1) |
| C-5 | `content_pages` (help/contact/policy copy) has no table — config file vs DB. | product+eng |
| C-6 | Staff attempt-record endpoint missing entirely (AT-25 evidence needs it) — domain-model it in the Dispatch slice. | eng decision |
| C-7 | Customer-visible per-item settlement/deduction read shape — which fields are customer-safe (BR-61: amount+reason+refund; nothing else). | eng+privacy review |
| C-8 | Admin user/role provisioning path: today grants presumably seeded manually — bootstrap flow for first Super Admin needs a documented operator path. | ops decision |

## 10. Gate-0 checklist

- [x] All 62 `/api` route registrations (64 method endpoints) inventoried from live code w/ auth + idempotency class
- [x] 15/15 modules mapped (incl. Assessment + Content) w/ per-screen reads/writes/scope/gap
- [x] 4 mobile roles + customer journeys mapped
- [x] Gap endpoint list deduped against existing routes; reuse-first
- [x] Five contracts defined (C1–C5)
- [x] BR anchors mapped; BR-61 exclusion recorded; O-01..13 PROPOSED ledger intact
- [x] Conflicts/unknowns marked C-1..C-8 — none silently resolved
- [x] Rollout map for every existing page; non-destructive
- [x] PR #33/#34 coordination noted
- [ ] **Engineering review sign-off — pending (gate exit)**
