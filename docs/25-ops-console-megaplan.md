# 25 — Ops Console Completion Megaplan (rev 4)

End-to-end plan to complete the DressRent Ops Console across six modules: navigation/IA, rental bookings, calendar, payments & reports, worker control plane, and landing-page CMS. Verified against source at `main` @ `adfa903` (PR #85 merge). Rev 4 incorporates review corrections: CSV status, RBAC role names, booking-detail PII rules, heartbeat interval, menu deduplication, and migration rollout order.

---

## 1. Executive summary and verified baseline

**Baseline SHA:** `adfa903` (`Merge pull request #85`). Working tree clean at plan time.

**What already exists (verified in source):**

- Admin SPA `frontend/apps/admin` with BFF cookie session (`/api/admin-session`, `/api/admin/[...path]`), CSRF on unsafe methods, permission-aware sidebar (`lib/nav.ts`, six PDF areas after PR #85).
- ~26 admin pages: ops reviews, dispatch (tasks/assign/cleaning/visits/rider board), custody, inspections, compliance, identity reviews, valuation, catalog, calendar (slot capacity), finance (orders/refunds/reconciliation/payouts/settlements), messaging (queue + read-only templates), try-on, content, settings (policy/booking-rules, integrations, users & audit), analytics suite.
- `dr-api` admin surface (`admin.rs` + `admin_ops.rs`): metrics, ops-overview (exact `*_total` counts from PR #85), staff-tasks, visits, cleaning-jobs, orders, refunds, payouts, settlements, booking-policy GET/PATCH, slot-templates, cities, pincodes, categories, listing/identity/partner applications, notification templates/queue, audit events, users.
- `dr-worker` single process: 1s tick → `dispatch_scheduled` + `run_outbox_once`, lease-based claiming.
- 40 migrations, latest `0819_integrations.sql`.
- Customer web `frontend/apps/web`: landing `page.tsx` (code-driven), `listing/`, `checkout/`, `orders/`, `account/`, `login/`.

**Headline gaps:** no admin booking-detail API/UI, no transaction-level payment report (aggregate analytics + client-side CSV already exist), no worker observability/control plane, no landing CMS, no unit-level calendar view (docs/22 verified), secure media viewer only on `/identity`.

---

## 2. Existing-vs-missing capability matrix

| Module | Route(s) | Backend API | State |
|---|---|---|---|
| Overview | `/` | `/admin/metrics`, `/admin/ops-overview`, `/admin/booking-policy` | **Exists** |
| Ops reviews | `/ops/reviews` | ops-reviews list + decisions | Exists |
| Rental bookings list | `/finance/orders` | `GET /admin/orders` — `{id, order_ref, user_id, state, created_at}` only; states CONFIRMED/PARTIALLY_CANCELLED/CANCELLED/COMPLETED | **Partial** — no detail endpoint |
| Booking detail | — | — | **Missing** (new API + UI) |
| Calendar | `/calendar` | slot-templates/instances, pincodes, cities, booking-policy; unit blocks `POST /units/{id}/blocks` | **Partial** — slot capacity only |
| Payment analytics | `/analytics/revenue` | `getAnalyticsRevenue` aggregate **+ client-side CSV export via `FilterBar`/`lib/csv.ts`** | **Exists (aggregate)** |
| Payment report (transaction-level) | — | — | **Missing** — date/state/provider/order filters, masked refs, CSV |
| Reconciliation | `/finance/reconciliation` | recon rows | Exists |
| Refunds/Payouts/Settlements | `/finance/*` | list endpoints | Exists |
| Dispatch | `/ops/dispatch` | staff-tasks, staff, visits, cleaning-jobs, assignTask, rider board | Exists |
| Worker controls | — | outbox/scheduled internals only | **Missing** — no health/pause/retry API or UI |
| Customers & sellers | `/compliance`, `/identity` | partner apps, identity submissions, SecureImage viewer | Exists (PII masked) |
| Listings/valuation | `/catalog`, `/valuation` | listing applications, units, admin listings | Exists |
| Website/CMS | `/content` | content endpoints — **audit bindings first** | **Partial/unknown** |
| Landing page | `web/app/page.tsx` | — | **Hard-coded** |
| Settings | `/settings/policy`, `/messaging`, `/integrations`, `/settings/security` | booking-policy, templates (read-only), integrations, users/audit | Exists |

Legend: **Exists** = functional end-to-end; **Partial** = works but missing requested capability; **Missing** = no route/API.

---

## 3. Navigation map (deduplicated — each page appears once)

**PDF's six top-level areas (consolidated — acceptance requires exactly these six):**

```
Overview            → /  (+ Ops reviews: /ops/reviews)
Bookings            → Rental Bookings: /finance/orders (relabeled)
                      Booking calendar: /calendar
                      Booking analytics: /analytics/bookings
Listings & payouts  → Listings & units: /catalog
                      Valuation desk: /valuation
                      Payouts: /finance/payouts
                      Settlements: /finance/settlements
                      Refunds: /finance/refunds
                      Reconciliation: /finance/reconciliation
Deliveries          → Dispatch: /ops/dispatch
                      Worker controls: /workers (NEW)
                      Inspections: /assessment
                      Custody: /ops/custody
Customers & sellers → Identity reviews: /identity
                      Compliance: /compliance
                      Partner analytics: /analytics/partners
Settings            → Booking rules: /settings/policy
                      Payment report: /finance/payment-report (NEW)
                      Message templates: /messaging
                      Content & landing: /content (extended)
                      Integrations: /integrations
                      Team & audit: /settings/security
```

**Supplementary sections (decision: kept as two additional top-level groups, clearly labeled "Supplementary" in the sidebar — acceptance is six primary PDF areas PLUS these two supplementary groups, not exactly six total):**
```
Analytics (supplementary) → /analytics, /analytics/revenue (aggregate+CSV), /analytics/inventory, /analytics/funnel
Engagement (supplementary) → /tryon
```

Corrections: exactly six PDF areas; Analytics/Engagement labeled supplementary; `/analytics/revenue` once; `/ops/reviews` once under Overview; no `/bookings` alias.

Corrections applied: **no `/bookings` alias** — `/finance/orders` keeps its route and gets the "Rental Bookings" label; **`/analytics/revenue` appears once** (Analytics group) — the Payments & Reports group links the transaction-level `/finance/payment-report` instead; Ops reviews stays under Overview only (remove the duplicate added in PR #85's Bookings group). Every item keeps its permission `scope`; new routes ship only when their API lands.

---

## 4. Module plans

### A. Navigation & IA — relabel + dedupe only

- `frontend/apps/admin/lib/nav.ts`: rename "Orders" → "Rental Bookings" under Bookings; remove `/ops/reviews` duplicate; `/analytics/revenue` lives once under Analytics (supplementary); add `/finance/payment-report` (Settings group) and `/workers` (Deliveries group) when P2/P3 merge; render "Supplementary" label above Analytics/Engagement groups.
- No permission-scope changes.

### B. Rental Bookings — new authorized detail API + UI

**Verified:** `GET /admin/orders` → `{id, order_ref, user_id, state, created_at}`. Order states: CONFIRMED, PARTIALLY_CANCELLED, CANCELLED, COMPLETED. No admin detail endpoint; `getOrder` is the customer route.

**PII rules (corrected):**
- Include masked customer mobile **only if** a verified masked-mobile source and access rule exist in the codebase — verify during implementation (e.g., existing mask helpers in `admin_ops.rs`/`users` queries); if no verified source, omit mobile entirely and show user id only.
- Timeline shows **allowlisted, safe event summaries** (e.g., "order created", "payment captured", "visit completed") derived from typed columns — **never raw `audit_events` payloads**.
- No identity documents, address snapshots, raw object keys, or unmasked PII.

**Plan:**

1. `GET /api/v1/admin/orders/{id}` — `order.view`. Response: order ref/state/created, items[] (unit ref, listing name, rental window, item state), payment summary (amount_paise, state, provider name only), visits[] (kind, slot window, state), masked customer (user id; mobile only per rule above), safe timeline summaries.
2. `admin_ops.rs::admin_order_detail` + `admin.rs` handler + OpenAPI.
3. UI `/finance/orders/[id]` — detail page; orders list cards link here. States: loading, 404, 403, error.
4. **No invented transitions** — cancel/fulfill/reschedule only where a real domain transition + permission exists; otherwise read-only.
5. Tests: db-test detail assembly + masking, authz 403 test.

### C. Calendar — enhance existing

**Verified:** `/calendar` = slot capacity (templates/instances, pincodes, cities, booking-policy). Unit blocks exist (`POST /units/{id}/blocks`). Gap: no unit-level visual calendar (docs/22).

**Permission decision (justified):**
- **Read** unit calendar → `order.view`: the data shown (commitments, holds, blocks, cleaning) is operational order/inventory state already visible to order viewers; inventing a new read key adds no security.
- **Write** (create block) → `calendar.manage`: mutates availability; matches existing calendar write permission.
- If implementation reveals unit calendar exposes supplier-sensitive data beyond order.view scope, escalate to a new `calendar.view` key — decision recorded in PR.

**Plan:** `GET /api/v1/admin/units/{id}/calendar?from&to` (order.view) → commitments/holds/blocks/cleaning per day; UI month grid with unit picker on `/calendar`; block create reuses existing endpoint with reason + confirm; audit verified/added.

### D. Payments & Reports — transaction-level report (aggregate already exists)

**Verified correction:** `/analytics/revenue` already has **client-side CSV export** (`FilterBar exportName="revenue"` + `lib/csv.ts` RFC-4180 + formula-injection guard). The missing capability is **transaction-level** reporting — do not claim CSV is absent; reuse the same client-side CSV pattern for the new report.

**Plan:**

1. `GET /api/v1/admin/payment-report?from&to&state&provider&order` — `finance.manage`. Rows from server-verified payment records only: masked payment ref, order ref, masked user, amount_paise, state, provider name, created/settled timestamps.
2. CSV via **client-side** `lib/csv.ts` export — must export **all filtered rows**, not just the current page: the API must support a `limit`/`cursor` param (or dedicated export query) so the UI can fetch every matching row before generating CSV; never silently truncate. Masked user shown only if the masking source+rule is verified (same rule as booking detail); otherwise omit the user column entirely rather than showing raw IDs — truncate `user_id` to first 8 chars + "…" if an opaque reference is required.
3. UI `/finance/payment-report` — filter bar, DataTable, Export CSV button, loading/empty/error states. **No** retry/refund/payout actions — links to existing finance pages only.
4. Tests: db-test filters + masking; authz test.

### E. Worker control plane — observability + DB-backed pause/resume + DLQ retry

**Verified:** single `dr-worker`; 1s tick → `dispatch_scheduled` + `run_outbox_once`; lease claiming; outbox + scheduled-command persistence. No admin surface. Process start/stop = orchestrator concern (no integration — do not fake).

**Heartbeat (corrected):** configurable interval — worker upserts `worker_heartbeats` every **`WORKER_HEARTBEAT_SECS` (default 20s, range 15–30s)**, not per-second. Heartbeat write is one small upsert per interval per loop kind.

**Pause scopes (defined):**
- `outbox` — worker skips `run_outbox_once` claims; in-flight item finishes.
- `scheduled` — worker skips `dispatch_scheduled`; already-dispatched commands finish.

**Pause/claim coordination (specified):** both pause and claim lock the SAME `worker_controls` row. Pause = `BEGIN; SELECT ... FOR UPDATE` on the scope row → `UPDATE paused=true, reason, actor` → `COMMIT` → only then return success. Claim = inside the claim transaction, `SELECT paused FROM worker_controls WHERE scope=$1 FOR UPDATE` (or `FOR SHARE`) before claiming — a claim that arrives after pause commits sees `paused=true` and skips; a claim holding the lock first finishes normally. Result: after pause returns success, zero new claims for that scope; already-claimed work completes. If a scope cannot share the control row (e.g., external dispatcher), the API MUST document "one final claim may proceed" — never claim stronger guarantees.
- Try-on retention cleanup and other maintenance loops: **not pausable without explicit reason** — if the worker has additional loops, each gets its own scope key; a global pause requires `reason` and is audited. No scope is paused implicitly.

**Plan:**

1. **Migration `0820_worker_control.sql`:** `worker_heartbeats(worker_id, loop_kind, last_tick_at, meta jsonb, PK(worker_id, loop_kind))`; `worker_controls(scope PK, paused, reason, actor, updated_at)`; verify `outbox_events` dead-letter columns exist (add `dead_at`/`last_error` only if missing).
2. **Worker:** heartbeat upsert per interval per loop; pause check before each claim/dispatch; redacted last-error recording; verify current retry/dead-letter policy first.
3. **Admin APIs:**
   - `GET /api/v1/admin/workers/health` — `worker.view`: heartbeats, queue depth (pending/processing/dead), oldest pending age, per-loop last tick.
   - `GET /api/v1/admin/workers/queue` — `worker.view`: paginated rows (kind, state, attempts, age, redacted error; no payloads).
   - `POST /api/v1/admin/workers/pause|resume` — `worker.control`, `{scope, reason}` required, audit `worker.pause`/`worker.resume`, 409 on invalid transition.
   - `POST /api/v1/admin/workers/dead-letters/{id}/retry` — `worker.control`, `{reason}`, audit `worker.dlq_retry`. DB-level guards (not handler-trust): single `UPDATE ... WHERE id=$1 AND state='DEAD' AND lease_until < now() RETURNING` — only verified dead-letter rows retry; stale lease, already-claimed, and concurrent retries all fail the WHERE clause (second concurrent retry affects 0 rows → 409). Client idempotency key prevents duplicate submissions. "Handler idempotent" alone is NOT accepted as safety proof — money/notification kinds still return 409 "manual resolution required" pending per-kind review.
4. **UI `/workers`** — health cards, queue table, Pause/Resume (confirm+reason), per-row Retry (confirm+reason). "No worker detected" honest state when no heartbeat.
5. **Non-goals:** no restart button, no provider-adapter claims, no bulk retry, no payload inspection.
6. **Tests:** db-tests pause gating, DLQ retry idempotency/409, heartbeat upsert; authz tests.

### F. Landing Page CMS — extend `/content`

**Verified:** `web/app/page.tsx` code-driven; `/content` admin page exists (audit bindings first); media upload-intent/finalize flow exists.

**Plan:**

1. Audit `/content` backend bindings; reuse existing where possible.
2. **Migration `0821_landing_content.sql`:** `landing_sections(key PK, payload jsonb, status draft|published|unpublished, version int, updated_by, updated_at)` + `landing_section_versions` history.
3. **Admin APIs** (`content.manage`): `GET/PUT /api/v1/admin/landing`, `POST /{key}/publish|unpublish|rollback`, `GET /{key}/versions` — audited. Payload safety: typed serde schema per section (reject unknown fields/malformed shapes → 422), rendering escapes all text (no arbitrary HTML/JS — markdown/plaintext only), media_id must reference a media row in `finalized` state owned by an authorized uploader (ownership+status check server-side). Stale edits: PUT carries `expected_version`; mismatch → 409.
4. **Public** `GET /api/v1/public/landing` — published sections only.
5. **UI** `/content` "Landing page" tab — section editors, media picker via upload-intent, draft/publish/unpublish (confirm), version history + rollback (confirm+reason). States: empty/draft/published/invalid-media/error.
6. **Web** `page.tsx` — fetch public endpoint, render sections, fall back to current hard-coded content when absent.
7. **Tests:** db-tests publish/version/rollback; authz; public returns published only.

---

## 5. API contract plan

| Method | Route | Permission | Audit | Errors |
|---|---|---|---|---|
| GET | `/api/v1/admin/orders/{id}` | `order.view` | read | 404, 403 |
| GET | `/api/v1/admin/units/{id}/calendar` | `order.view` | read | 404, 403, 422 |
| GET | `/api/v1/admin/payment-report` | `finance.manage` | read | 422 |
| GET | `/api/v1/admin/workers/health` | `worker.view` (proposed) | read | — |
| GET | `/api/v1/admin/workers/queue` | `worker.view` (proposed) | read | 422 |
| POST | `/api/v1/admin/workers/pause` | `worker.control` (proposed) | `worker.pause` | 409, 422 no reason |
| POST | `/api/v1/admin/workers/resume` | `worker.control` (proposed) | `worker.resume` | 409 |
| POST | `/api/v1/admin/workers/dead-letters/{id}/retry` | `worker.control` (proposed) | `worker.dlq_retry` | 404, 409 claimed/non-idempotent |
| GET/PUT | `/api/v1/admin/landing` + actions | `content.manage` (proposed) | `content.*` | 404, 409 stale version, 422 media |
| GET | `/api/v1/public/landing` | public | — | — |

All writes: `require_permission`, reason on destructive, idempotency keys, OpenAPI + `openapi-check.sh` + api-client regen.

---

## 6. Data model & migrations — rollout order

**Deploy order (corrected): additive migrations first → API/worker changes → UI.**

| Step | Contents | Notes |
|---|---|---|
| 1. `0820_worker_control.sql` | `worker_heartbeats`, `worker_controls`; conditional `outbox_events` dead-letter columns | Additive only; deploy before worker/api code that reads them |
| 2. `0821_landing_content.sql` | `landing_sections`, `landing_section_versions` | Additive; public endpoint returns empty → web falls back |
| 3. `0822_permission_grants.sql` | `worker.view`, `worker.control`, `content.manage` permission keys + explicit `(role_key, permission_key)` grants | **Proposed keys, not pre-approved** — grants defined explicitly per role in the migration per docs/23 matrix (ADMIN, OPS_MANAGER, DISPATCHER, FINANCE, CATALOG, IDENTITY_REVIEWER, SUPPORT, FIELD_STAFF); SUPER_ADMIN is the separate Outfix backend's role and does NOT apply here |
| 4. API + worker code | new endpoints, worker heartbeat/pause | Deploy after migrations |
| 5. UI | new pages/nav | Deploy last |

**Rollback:** additive tables may be dropped only if they hold no production data — if deployed long enough to accumulate rows, rollback = leave tables + revert code (feature-flag or route removal), never `DROP` populated tables without a data migration plan. Permission grant rows deleted on rollback.

---

## 7. RBAC plan

**DressRent `dr-api` roles (docs/23 contract):** `ADMIN` (all permissions), `OPS_MANAGER`, `DISPATCHER`, `FINANCE`, `CATALOG`, `IDENTITY_REVIEWER`, `SUPPORT`, `FIELD_STAFF` (no admin.access). `SUPER_ADMIN` belongs to the separate Outfix backend — NOT a dr-api role. No `CONTENT` role exists.

**Reuse existing keys:** `order.view` (booking detail + unit-calendar read), `finance.manage` (payment report), `calendar.manage` (calendar/block writes), `policy.manage`, `ops.assign`.

**Proposed new keys (NOT pre-approved — grants defined explicitly in migration):**

| Key | Proposed grants | Enforcement | Tests |
|---|---|---|---|
| `worker.view` | `ADMIN`, `OPS_MANAGER` (ops oversight); exclude `DISPATCHER`/`SUPPORT`/`FIELD_STAFF` (field roles lack admin.access anyway) | health/queue GETs | 403 without key |
| `worker.control` | `ADMIN` only — pause/retry can stall the whole pipeline; OPS_MANAGER gets view, not control | pause/resume/retry POSTs | 403, reason-required, audit row |
| `content.manage` | `ADMIN`, `CATALOG` (catalog/content owners) | landing PUT/publish/rollback | 403, audit per action |

Migration lists every `(role_key, permission_key)` grant explicitly; if docs/23 defines narrower roles later, grants are adjusted then — do not silently broaden.

---

## 8. UI interaction plan

| Control | Label | API | Gate | Confirm/Reason | States | Status |
|---|---|---|---|---|---|---|
| Booking card click | → detail | GET admin/orders/{id} | order.view | — | loading/404/403/error | New |
| Payment report | filters + Export CSV | GET payment-report + client CSV | finance.manage | — | loading/empty/error | New |
| Worker Pause/Resume | per scope | POST workers/pause\|resume | worker.control | confirm + reason | success/409/error | New |
| DLQ Retry | per row | POST dead-letters/{id}/retry | worker.control | confirm + reason | 409 handled | New |
| Landing editor | Save draft / Publish / Unpublish / Rollback | landing endpoints | content.manage | confirm (+reason for rollback) | draft/published/error | New |
| Unit calendar | picker + month grid | GET units/{id}/calendar | order.view | — | empty range | New |
| Nav labels | "Rental Bookings", dedupe | — | — | — | — | Relabel |

---

## 9. Phased sequence (revised per review)

| Phase | Scope | Depends on | Done when |
|---|---|---|---|
| **P1 — Booking detail** | order-detail API + `/finance/orders/[id]` + list links | — | real data loads; 403/404 states; authz+db tests pass |
| **P2 — Payment report** | transaction report API + `/finance/payment-report` + client CSV | — | filters+export work; masking verified; tests pass |
| **P3 — Worker controls** | 0820 migration → worker heartbeat/pause → admin APIs → `/workers` UI | migrations-first rollout | pause gates claims (db test); retry idempotent/409; health shows real heartbeat |
| **P4 — Landing CMS** | audit /content → 0821 migration → APIs → UI → web render | P3 pattern reuse (parallel-safe) | draft→publish→public render; rollback works; tests pass |
| **P5 — Unit calendar** | unit calendar API + `/calendar` UI | P1 | real commitments/blocks render; authz verified |
| **P6 — Nav cleanup** | final nav.ts dedupe/relabel | P1–P5 routes live | no dead links; each page once; scopes unchanged |

P3 and P4 are coordinated parallel work (separate branches, shared-file integrator per §10). Merge order: P1 → P2 → {P3 ∥ P4} → P5 → P6.

---

## 10. Parallelization

**Parallel-safe:** P2 ∥ P3 ∥ P4 (disjoint modules); P3 ∥ P4 explicitly coordinated.
**Shared files (single integrator):**
- `dr-api/src/admin.rs` route registration — all phases.
- `contracts/openapi.json`, `api-client/schema.d.ts`, `index.ts` — regenerate per phase; final merger regenerates.
- `db/migrations/` — numbers 0820/0821 assigned upfront.
- `lib/nav.ts` — only P6 modifies (avoids conflicts).

**Merge checkpoints:** openapi-check + admin build green on main after each merge.

---

## 11. Verification matrix (planned — not run in this task)

| Check | Command | Phase |
|---|---|---|
| Rust db/unit | `cargo test -p dr-persistence --features db-tests <filter>` | backend phases |
| API authz | `cargo test -p dr-api --features db-tests <filter>` | all |
| OpenAPI | `bash scripts/openapi-check.sh` + api-client generate | all |
| Frontend | `pnpm --filter @dressrent/admin typecheck/lint/build` | UI phases |
| Worker pause | db-test: paused → no claims; resumed → claims resume | P3 |
| DLQ retry | db-test: retry once; claimed → 409; non-idempotent kind → 409 | P3 |
| Landing | db-test publish/version/rollback; public = published only | P4 |
| Payment report | db-test filters + masked fields | P2 |
| Manual smoke | dev stack login → each new page real data | each |

---

## 12. Risks, dependencies, blockers

- **DLQ retry safety:** per-kind idempotency review required; money/notification kinds get 409 until verified — no blind retry.
- **Scheduled commands:** reschedule/cancel needs domain decision — read-only list first.
- **Heartbeat load:** 20s default interval keeps write load negligible; configurable via env.
- **PII:** masked mobile only with verified source+rule; timeline = allowlisted summaries; no raw audit payloads anywhere.
- **Provider reality:** payment report = internal records only (Razorpay probe-only per docs/11); worker controls create no provider adapters.
- **O-01–O-13** remain PROPOSED — CMS must not encode unconfirmed business rules.
- **Content page audit** may reveal existing endpoints altering F scope.
- **Migration-first rollout** is mandatory — API/worker code must not query tables before migrations deploy.

---

## 13. Acceptance criteria & out-of-scope

**Accept when:** all phases merged, tests green, nav = six primary PDF areas + two labeled supplementary groups with no dead links or duplicate routes, every write server-authorized + audited, booking-detail and unit-calendar APIs enforce city/boutique scope where the domain requires it (verified per endpoint, not assumed), no fake success states; provider mock/unconfigured state clearly shown, docs updated.

**Out of scope:** process start/stop/restart, provider adapters, order-recovery OTP, customer-facing changes beyond landing render, bulk ops, O-xx decisions, dropping populated tables.
