# Ops Console gap matrix (main @ ac41e6e, updated post PRs #70/#71)

Backend: dr-api ~121 admin routes (88 require_permission call sites) + ~50 customer routes; api-client ~130 fns; admin app 16 page areas.
Source of truth = code/migrations/routes, not README status claims.

## Phase 1 — Garment intake/catalog/stock
- Backend EXISTS: designs CRUD, variants, units CRUD, listing-applications + evidence/valuation/offer/publication decisions, categories.
- DONE (PR #71): staff intake dialogs on /catalog — listing/variant dropdowns, size label, measurements, serial, validation.
- GAP: no bulk intake validate-preview-confirm; no storage-location field; condition/photos not captured at intake.

## Phase 2 — Availability calendar
- Backend EXISTS: slot-templates/instances, booking-policy, pincodes/cities, cleaning-jobs.
- EXISTS: unit-level block endpoint POST /api/v1/units/{id}/blocks (range+reason) wired in unit detail dialog.
- GAP: no unit-level visual calendar UI (confirmed bookings/holds/cleaning/blocks per unit per date). calendar page = slot capacity only.

## Phase 3 — Secure evidence review
- Backend EXISTS: media upload/download-intents, identity-submissions, listing evidence decisions.
- GAP: admin UI secure media viewer on valuation/publication/inspection screens — likely missing or uses unsigned URLs.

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

## Priority order (dependency)
1. Phase 1 UI (intake wizard) — backend ready, highest ops value
2. Phase 4 role UI — security-critical, backend ready
3. Phase 3 media viewer — security-sensitive, reuses media intents
4. Phase 2 calendar — needs possible backend additions (unit blocks)
5. Phase 5 notifications workflow
6. Phase 6 try-on controls
7. Phase 7 support screen
8. Phase 8 customer web audit+fixes
