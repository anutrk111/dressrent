# Repository working instructions

Implement only the authorized phase. Preserve BR-01 through BR-65. Open O-01 through O-13 decisions stay PROPOSED until explicit business confirmation is recorded.

## Implemented surface

P0 foundation plus P1 identity/access/media API. Endpoints under /api/v1: auth/otp/request, auth/otp/verify, auth/refresh, me, media/upload-intents, media/{id}/content (PUT upload, GET download), media/{id}/finalize, media/{id}/download-intent, boutiques/{id}/members. Customer-purpose identity submission does not exist until P5; supplier-purpose submissions arrive in P2.

Set OTP_FIXED_CODE=123456 for local customer OTP login in development. It is rejected in production by startup guard G2. Customers authenticate with OTP. Admin and staff authenticate with login ID + password only; do not require or present OTP, admin PIN, or a second-factor step for staff/admin sign-in. Keep customer OTP login unchanged. Staff password login must retain Argon2id hashing, rate limits/lockout, uniform credential errors, forced first-login password change, and audited account/password operations. Never describe a password-only admin login as stronger than multi-factor authentication; production readiness must be evaluated against the recorded business/security decision and release gates.

## Local setup

Use Rust 1.95.0 with rustfmt/clippy, Node 24 and the pinned pnpm version.

- Copy .env.example to .env and source it in your shell. The file contains local-only values.
- Run docker compose -f deploy/docker-compose.dev.yml up -d --wait, then create the MinIO buckets once with docker compose -f deploy/docker-compose.dev.yml --profile init run --rm bucket-init.
- Run cargo run -p dr-api -- migrate before services.
- API uses 8787, web 3100, admin 3200, PostgreSQL 55432, Redis 56379 and MinIO 59000/59001.
- A physical phone needs an API URL reachable from that phone. Set EXPO_PUBLIC_API_URL accordingly.

## Checks

Run bash scripts/verify-phase.sh P0 through P10 for an evidence report (artifacts/verify-P*.md carry source SHA, PostgreSQL and migration versions). It returns 0 only for a complete pass, 1 on failure and 2 on remaining blockers.

Rust checks are cargo fmt --all --check, cargo clippy --workspace --all-targets -- -D warnings and cargo test --workspace. PostgreSQL integration tests require DATABASE_URL and cargo test -p dr-persistence --features db-tests (API HTTP/db tests: cargo test -p dr-api --features db-tests).

Use bash scripts/cargo-test-filter.sh FILTER for one nonempty test filter. Zero matching tests fail. Use bash scripts/openapi-check.sh to verify generated OpenAPI and client types.

Run pnpm install --frozen-lockfile, pnpm -r lint and pnpm -r typecheck. Build each web app and export each mobile platform separately.

## Boundaries

No client-side role control substitutes for authorization. Never print secrets, OTPs, identity data or signed URLs. P0 logs allowlisted request identifiers and status only. Production cannot use fixed OTPs, mocks, development bypasses or dev-routes. A reference in provider notes does not imply idempotency.

Source interfaces in P0 are foundation contracts. Real providers and P1+ workflows remain future work. Do not assert a phase passes when tests are skipped or external dependencies are blocked.

## Corrective plan CR-1 (docs/13)

- `cargo run -p dr-api -- check-invariants` exits nonzero on ledger imbalance, duplicate orders, counter drift, orphan money commands, abandoned payment events and similar. CI runs it after migrating a clean database.
- `bash scripts/migration-forward-check.sh` validates migrations 0802+ on a database that already holds data (needs psql).
- `python3 scripts/at-coverage.py --verify` fails if a mapped AT filter or required crp0_* test does not exist. Automated acceptance coverage is 18/48; do not claim more.
- Test fixtures must use clock-relative dates (`common::dt`); absolute dates silently expire.
- Payment provider is not named: webhook scheme, refund idempotency and lookup are BLOCKED until sandbox evidence is recorded in docs/11.

## Staff accounts + ID/password login

Staff users are created in the admin UI (Security → + New user) or via `POST /api/v1/admin/users` — both require the `users.manage` permission (granted to `ADMIN`; never grantable by an actor who lacks every permission it confers). Roles are the fixed set seeded in migration 0817: ADMIN, FIELD_STAFF, OPS_MANAGER, DISPATCHER, FINANCE, CATALOG, IDENTITY_REVIEWER, SUPPORT; grants may be city-scoped. Lifecycle ops (edit, reset password, suspend/reactivate, grant/revoke bindings) live under `/api/v1/admin/users/{id}*` and `/api/v1/admin/role-bindings/{id}`; `is_admin` is never settable through any endpoint.

Staff sign in with ID + password (`POST /api/v1/auth/password-login`, Argon2id, 5 failures lock the id for 15 minutes, uniform INVALID_CREDENTIALS). An admin-set password forces a first-login change: the login returns `password_change_required` + a one-shot `pw_change` token (10 min, single-use via password-version match), completed at `POST /api/v1/auth/password-change`. Signed-in users can change their own password at `POST /api/v1/me/password`. Customers stay OTP-only.

`DR_NEW_PASSWORD=... cargo run -p dr-api -- set-password <mobile> <login_id>` remains for bootstrapping the FIRST super admin only — do not use it for routine provisioning. Confirmed implementation direction for this task: admin/staff login uses login ID + password only, with no OTP/PIN login step. Customer login remains OTP-only.

## Admin analytics

`/api/v1/admin/analytics/{overview,revenue,bookings,inventory,funnel,partners}` — IST `from`/`to` date ranges, `city` (UUID | `unassigned`), `compare` for the previous window. Access: `analytics.view` (ADMIN/FINANCE/OPS_MANAGER); money fields serialize null without `finance.manage`, and `/revenue` rejects non-finance callers with 403. `scripts/seed-analytics-demo.sh` seeds demo data for local dashboards — development-only, never wired into deploys.
