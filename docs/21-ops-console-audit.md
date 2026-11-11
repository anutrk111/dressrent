# Ops Console endpoint audit (dr-api backed, frontend/apps/admin)

Architecture: admin app -> same-origin BFF `/api/bff/[...path]` -> dr-api `/api/v1/admin/*`.
Auth: login ID+password -> session cookie (BFF). Server-side `require_permission(state,user,"<perm>")` enforced per handler.

## Permission model (already implemented in dr-api)
admin.access, calendar.manage, catalog.manage, compliance.review, finance.manage,
identity.review/.submit, inspection.review, ops.assign/.execute, order.view,
payout.execute, policy.manage, publication.approve, refund.execute,
valuation.review, users.manage — plus role-bindings/roles admin endpoints.

## Page -> client fns -> endpoints -> status
- analytics: getAnalytics{Overview,Revenue,Bookings} -> /admin/analytics/* — WORKING (real SQL aggregates)
- assessment: listInspections, recordInspection -> /admin/inspections — WORKING
- calendar: slot templates/instances, cities, pincodes, booking-policy -> /admin/{slot-*,cities,pincodes,booking-policy} — WORKING
- catalog: listing applications, admin listings, units, variants, publication decide -> /admin/{listing-applications,listings,units,designs,variants} + decidePublication — WORKING (publication.approve perm)
- compliance: partner applications decide -> /admin/partner-applications — WORKING (compliance.review)
- content: categories/designs/variants CRUD -> /admin/{categories,designs} — WORKING (catalog.manage)
- finance: payouts/refunds/settlements -> /admin/{payouts,refunds,settlements} — WORKING endpoints; provider capture BLOCKED (no payment provider — honest states)
- identity: submissions list/decide/download-intent -> /admin/identity-submissions — WORKING (identity.review); PII masked per policy
- integrations: /admin/integrations{,/{category},/enablement,/test} — config stored; provider TEST returns real-or-unavailable (per AGENTS/provider notes)
- messaging: notification templates/log -> /admin/notification-templates,notifications — WORKING (send = provider-blocked)
- ops: ops-overview, ops-reviews resolve, staff-tasks, cleaning-jobs -> WORKING
- settings: policy-versions, role-bindings, staff, audit-events, metrics, agreements, idempotency-records, tryon-sessions, renewals — WORKING read/config surfaces
- tryon: /admin/tryon-sessions — read-only list; provider BLOCKED
- valuation: valuations, offers, evidence decide, agreement versions -> /admin/{offers,agreements,policy-versions} — WORKING (valuation.review)

## Outfix specimen backend (separate DB `outfix`, port 8788)
Single-role admin JWT (no RBAC yet). Phase-1 hardening merged (PR #67):
order access tokens, fail-closed secrets, rate limits, audit log.
Gaps vs spec: no roles/permissions, no user management, no listing
lifecycle (different domain), payments simulated (labeled demo).

## RBAC plan
Reuse dr-api require_permission matrix verbatim for Ops Console.
For outfix-backend: add `role` claim to admin JWT + permission check
helper mirroring dr-api names (users.manage, catalog.manage, order.view,
finance.manage, publication.approve...) backed by admin_users table —
NOT a parallel user store; document that outfix specimen auth is
bootstrap-only until unified with dr-api identity.

## Outfix RBAC architecture (feat/outfix-rbac)

- Identity store: `admin_users` (outfix DB) — retained; this backend has its own
  DB by design. dr-api remains authoritative for the real platform; outfix is a
  specimen service. Permission NAMES mirror dr-api's matrix so a future unified
  identity can map 1:1. No browser-supplied role/permission is trusted.
- JWT carries `login_id` only (sub). Role + is_active are re-read from
  `admin_users` on EVERY request in auth_middleware -> prompt revocation and
  role changes; suspended users get 403 even with a valid token, and login
  refuses inactive accounts.
- Permissions resolved server-side via `role_permissions(role)`; handlers get
  `Extension<AdminCtx>` and call `require_perm`. Default-deny.
- Roles: SUPER_ADMIN(*), OPERATIONS, CATALOG, FINANCE, SUPPORT, FULFILLMENT.
- Route->perm: GETs -> order.view/admin.access; product writes -> catalog.manage;
  order status/cancel, unit status, alterations write -> ops.execute;
  deposit settle -> refund.execute; review moderate -> publication.approve;
  audit/dashboard -> admin.access; users mgmt -> users.manage.
- Self-escalation: admin_user_update rejects role/is_active changes when
  actor login_id == target login_id. All user changes audited.
