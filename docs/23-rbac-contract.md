# RBAC / authorization contract — dr-api (source of truth)

Verified against migrations 0103/0601/0701/0817/0818/0819 + require_permission call sites.

## Identity
- Staff login: login_id + password only (no admin OTP/PIN). Customer OTP unchanged.
- Session via BFF cookie; server resolves permissions per request from DB
  (roles/role_permissions/role_bindings) — never trust browser-supplied role.
- Bootstrap: last SUPER_ADMIN-equivalent (ADMIN role) cannot be fully revoked;
  self-escalation blocked; city/boutique scoping via role_bindings.

## Permission vocabulary (permissions.key)
admin.access, users.manage, order.view, catalog.manage, valuation.review,
publication.approve, compliance.review, identity.review, media.private.read,
calendar.manage, ops.assign, ops.execute, dispatch.manage, task.perform,
inspection.review, inspection.submit, finance.manage, refund.execute,
payout.execute, deduction.approve, pricing.set, owner_share.set,
policy.manage, boutique.members.manage, integrations.manage

## Roles (roles.key) → permissions (role_permissions)
- ADMIN — ALL permissions (wildcard via SELECT all; users.manage added 0817)
- OPS_MANAGER — admin.access, order.view, calendar.manage, dispatch.manage,
  ops.assign, ops.execute, inspection.review, inspection.submit
- DISPATCHER — admin.access, order.view, dispatch.manage, ops.assign
- FINANCE — admin.access, order.view, finance.manage, refund.execute,
  payout.execute, deduction.approve
- CATALOG — admin.access, valuation.review, catalog.manage, pricing.set,
  publication.approve, owner_share.set (owner_share.set per 0103 set)
- IDENTITY_REVIEWER — admin.access, identity.review, media.private.read,
  compliance.review
- SUPPORT — admin.access, order.view
- FIELD_STAFF — task.perform, inspection.submit (no admin.access)

## Enforcement
- `require_permission(state, user, "<perm>", scope...)` in every protected
  handler; default-deny. Scoped variants take city/boutique args.
- Audit: admin_audit_log/audit-events on consequential actions.

## Outfix specimen backend (separate DB)
Mirrors this vocabulary: SUPER_ADMIN(*), OPERATIONS, CATALOG, FINANCE,
SUPPORT, FULFILLMENT; bootstrap-only SUPER_ADMIN = OUTFIX_ADMIN_ID.
Mapping: ADMIN≈SUPER_ADMIN; OPS_MANAGER≈OPERATIONS; CATALOG≈CATALOG;
FINANCE≈FINANCE; SUPPORT≈SUPPORT; FULFILLMENT≈FIELD_STAFF+ops.execute.

## Rules for new work
- Reuse these keys; do not invent parallel permission names.
- New permissions require migration INSERT + role_permissions grants +
  require_permission call sites + tests.
- UI may hide controls but server check is authoritative.
