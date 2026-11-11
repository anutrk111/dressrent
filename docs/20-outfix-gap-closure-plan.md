# Outfix — Frontend/Backend Gap-Closure Megaplan

Goal: har visible button/link/form real authorized API se juda ho; jo cheezein
abhi missing ya dead hain unhe end-to-end banayein. Koi inert control, koi
fake-success, koi hidden gap nahi.

Current state: storefront + ops-console admin live on specimen backend
(`backend/outfix-backend`, port 8788) + `outfix` Postgres DB. Gap analysis
completed — yeh plan usko executable phases mein todta hai.

Legend: ✅ done · 🔧 needs work · ➕ missing entirely

---

## Phase 0 — Cart/Checkout correctness ✅ DONE

- [x] Single rental window per order (cart selector + checkout default + persist)
- [x] Live cart badge count in header
- [x] Quick-add shows which size is added
- [x] Consistent totals cart↔checkout↔order payload

## Phase 1 — Storefront completion (frontend-only mostly)

| # | Item | Files | Backend need |
|---|------|-------|--------------|
| 1.1 | PDP image gallery — thumbnails + main viewer + lightbox | `frontend/apps/outfix/app/product/[slug]/page.tsx` | none (images already in payload) |
| 1.2 | Size guide — bust/waist/hip measurements from `sizes` JSON | same PDP + `lib/format.ts` helper | none |
| 1.3 | Order lookup by phone + order_number (guest recovery) | new `app/orders/lookup/page.tsx` + link from confirmation | ➕ `GET /api/v1/orders/lookup?phone=&number=` (rate-limited) |
| 1.4 | Wishlist (heart toggle, persisted) | `lib/wishlist.tsx`, PDP + catalog cards | optional `POST /api/v1/wishlist` later; local-first OK for specimen |
| 1.5 | Catalog sort (price↑/↓, newest) + brand filter | `app/catalog/page.tsx` | extend `GET /catalog` with `sort`, `brand` params |
| 1.6 | Skeleton loaders + proper empty states (catalog, cart, orders) | shared `components/` | none |
| 1.7 | Custom 404 + error boundaries | `app/not-found.tsx`, `error.tsx` | none |
| 1.8 | Checkout: per-item size edit before submit, remove item | `app/checkout/page.tsx` | none (cart ctx) |
| 1.9 | Order tracking polish — booking window dates (dispatch/deliver/pickup/QC) visible | `app/orders/[id]/page.tsx` | expose `bookings` dates in order payload (already returned? verify) |
| 1.10 | Policies/how-it-works content audit vs `rental_agreement_policy.md` | `app/policies/page.tsx` | none |

## Phase 2 — Admin console completion

| # | Item | Files | Backend need |
|---|------|-------|--------------|
| 2.1 | Product create/edit form (name, brand, SKU, category, prices, deposit, sizes, images) | new `app/admin/catalog/new/page.tsx` + edit drawer | `POST/PUT /admin/products` exist ✅ — verify image URL fields round-trip |
| 2.2 | Inventory screen — units per product/size, lifecycle status, retire/restore | new `app/admin/inventory/page.tsx` | ➕ `GET /admin/inventory`, `POST /admin/inventory/{id}/transition` |
| 2.3 | Order detail drawer — items, address, booking windows, payment info | `app/admin/orders/page.tsx` expand | `GET /admin/orders/{id}` detail endpoint |
| 2.4 | Order cancel + refund-status action in kanban | orders page | ➕ `POST /admin/orders/{id}/cancel` (restock unit, reverse payment_status) |
| 2.5 | Admin audit log page — who changed what, when | new `app/admin/audit/page.tsx` | ➕ `admin_audit_log` table + writes in every mutation + `GET /admin/audit` |
| 2.6 | Dashboard: today's pickups/dispatches list (ops queue) | dashboard page | extend `/admin/dashboard` payload |
| 2.7 | Deposit settle: partial-damage line items (multiple deductions) | deposits page | extend settle payload to `deductions[]` |
| 2.8 | Login: show logged-in admin + last-login, change-password | login/layout | ➕ `POST /admin/change-password` (env-based → needs users table or keep env+rotation doc) |

## Phase 3 — Backend hardening (real gaps, not UI)

| # | Item | Notes |
|---|------|-------|
| 3.1 | Rate limiting — order create (per IP/phone), admin login (lockout after N fails) | in-memory or Redis; spec: 5 fails → 15min lock like dr-api |
| 3.2 | Pagination — `cursor`/`page` on catalog, orders, deposits, inventory | `LIMIT/OFFSET` + `total` count |
| 3.3 | Order cancellation by customer (before DISPATCHED) + admin | state machine + restock + deposit auto-refund queue |
| 3.4 | Audit log table + middleware writes for all admin mutations | `admin_audit_log(id, actor, action, entity, diff, at)` |
| 3.5 | Booking overlap already enforced via exclusion constraint ✅ — verify multi-unit same-size orders can't double-book | add test |
| 3.6 | Input validation hardening — phone format, pincode, date bounds (event_date ≥ today, ≤ +180d) | already partial; tighten |
| 3.7 | CORS lock — `OUTFIX_ALLOWED_ORIGINS` env, default localhost only | `tower_http::cors` config |
| 3.8 | Secrets — JWT secret min-length startup guard; admin key rotation doc | startup validation |
| 3.9 | Tests — sqlx-backed integration tests for order create overlap, deposit settle idempotency, admin auth | `cargo test` with test DB |
| 3.10 | Idempotency — `Idempotency-Key` header on `POST /orders` (retry-safe checkout) | table + middleware |

## Phase 4 — Missing domain features (vs original Flyrobe scope)

| # | Feature | Backend | Frontend |
|---|---------|---------|----------|
| 4.1 | Coupons — `coupons` table exists; validate+apply at checkout | ➕ `POST /coupons/validate`, order totals math | ➕ coupon field in checkout/cart |
| 4.2 | Reviews/ratings — `reviews` table exists | ➕ submit (post-COMPLETED), moderate in admin | ➕ stars on PDP + catalog |
| 4.3 | Alterations work orders — `alteration_work_orders` exists | ➕ CRUD + link to order ALTERATION stage | ➕ admin alterations queue |
| 4.4 | Logistics shipments — `logistics_shipments` exists | ➕ create on DISPATCHED/DELIVERED transitions, tracking events | ➕ tracking timeline on order page |
| 4.5 | Customer accounts (optional) — phone+OTP → order history | big; defer unless asked | login page + /account/orders |
| 4.6 | Notifications — order confirmations (email/WhatsApp) | ➕ provider adapter (honest: stub labelled demo until creds) | none |
| 4.7 | Prime subscription — `prime_plans` exists | ➕ subscribe/list, member pricing | ➕ prime banner + checkout discount |
| 4.8 | KYC document upload — `customer_kyc` exists | ➕ upload endpoint (media like dr-api) | ➕ KYC step for high-value orders |

## Phase 5 — Production readiness (separate track, NOT this specimen)

- Real payment gateway + webhooks, real OTP provider, shipping/courier API
- Managed Postgres + backups, secrets manager, HTTPS, WAF/rate-limit at edge
- Image CDN (93 local files won't scale), Next.js standalone deploy
- Legal: real rental agreement, GST invoices, grievance officer
- Rename decision: "Outfix" brand vs extracted Flyrobe assets — **assets are
  proprietary; local specimen only until replaced with licensed/own assets**

---

## Execution order (recommended)

1. **Phase 1** (storefront) — highest visible impact, mostly frontend
2. **Phase 2.1–2.4** (admin CRUD + order detail + cancel) — completes ops loop
3. **Phase 3.1–3.4** (rate limit, pagination, cancel, audit) — backend hardening
4. **Phase 2.5–2.8** (audit page, ops queue, deductions, password)
5. **Phase 4** — pick per business priority (recommend 4.1 coupons → 4.4 shipments → 4.3 alterations)
6. Phase 5 — separate project when going live

## Per-phase done-criteria

- Every visible control → real API call or visibly disabled with reason
- `cargo build` + `pnpm typecheck/lint/build` green
- E2E spot-check: storefront→order→admin transition→deposit settle
- No fake data, no inert buttons, honest demo labels on payments/OTP
