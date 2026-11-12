# Ops Console gap matrix (main @ ac41e6e, updated post PRs #70/#71)

Backend: dr-api 62 unique /api/v1/admin/* paths (88 require_permission call sites across handlers) + ~50 customer paths; api-client 128 exported functions; admin app 16 page areas. Counts measured by grep on route strings / exports / page dirs at ac41e6e.
Source of truth = code/migrations/routes, not README status claims.

## Phase 1 — Garment intake/catalog/stock
- Backend EXISTS (exact ops): designs list/create/update-name (GET/POST/PATCH — no delete); variants list/create (GET/POST — no update/delete); units list/create/detail/update-readiness-custody (GET/POST/PATCH — no delete); categories list/create/update; listing-applications + evidence/valuation/offer/publication decisions.
- DONE (PR #71): staff intake dialogs on /catalog — listing/variant dropdowns, size label, measurements, serial, validation.
- GAP: no bulk intake validate-preview-confirm; no storage-location field; condition/photos not captured at intake.

## Phase 2 — Availability calendar
- Backend EXISTS: slot-templates/instances, booking-policy, pincodes/cities, cleaning-jobs.
- EXISTS: unit-level block endpoint POST /api/v1/units/{id}/blocks (range+reason) wired in unit detail dialog.
- GAP: no unit-level visual calendar UI (confirmed bookings/holds/cleaning/blocks per unit per date). calendar page = slot capacity only.

## Phase 3 — Secure evidence review
- Backend EXISTS: media upload/download-intents (signed), identity-submissions, listing evidence decisions.
- DONE (partial): SecureImage component + download-intent flow used on /identity (PR #59) — identity evidence viewer exists.
- GAP: same secure viewer not yet wired into valuation/publication/inspection screens for garment evidence.

## Phase 4 — Roles/permissions
- DONE (existing + PR #70): settings/security page — user list, ManageRolesSheet grant/revoke with city scope, reason capture (audit), permission_keys on roles, suspend/reactivate/password-reset.

## Phase 5 — Notifications/approvals
- Backend EXISTS: notification-templates, notifications, ops-reviews.
- GAP: template create/edit/version/activate UI, send-with-approval-gate, retry/idempotency — messaging page is likely read-only list.

## Phase 6 — Try-on controls
- Backend EXISTS: tryon-sessions list; integrations config.
- GAP: kill switch/quota/retention settings + session cleanup monitoring UI.

## Phase 7 — Customer/partner support
- Backend EXISTS: admin/users, partner-applications, identity-submissions.
- GAP: unified privacy-safe customer support screen (masked identity, bookings, payment state, suspend w/ reason + session revocation).

## Phase 8 — Customer website/booking
- frontend/apps/web exists (P1+). GAP: verify multi-item cart per-item dates, product card data completeness vs BR requirements — needs page-by-page check.

## Priority order (remaining work only)
DONE: Phase 1 intake dialogs (PR #71), Phase 4 role UI + reason capture (PR #70 + existing security page), partial Phase 3 identity viewer (PR #59). NOTE: Phase 4/PR #69 users UI was built in the separate Outfix specimen app (frontend/apps/outfix) — it does NOT cover dr-api staff roles; do not conflate.
1. Phase 3 media viewer — extend SecureImage/download-intent to valuation/publication/inspection screens
2. Phase 2 unit-level visual calendar UI (block endpoint exists)
3. Phase 5 notifications workflow (templates/approval/retry)
4. Phase 6 try-on controls
5. Phase 7 customer/partner support screen
6. Phase 8 customer web audit+fixes
7. Phase 1 leftovers: bulk intake (needs atomic contract), storage-location field (needs migration+rule), intake-time photos/condition (needs media purpose taxonomy + schema decision)
