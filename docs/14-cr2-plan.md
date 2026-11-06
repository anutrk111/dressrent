# CR-2 production readiness plan (revision 1)

Executable plan for the CR-2 request. CR-1 (PRs #15–#20) is merged at
`8558b29`; this plan does not repeat that corrective work.

Baseline verified at plan time: `main` CI (Foundation workflow) is green on
the three latest merge runs (#18, #19, #20). Local evidence from CR-P0-06:
108 tests passed, 0 failed, fmt/clippy clean, invariants clean, forward
migration check passed, P10 exit 2 (blocked externals only, 0 FAIL).

Binding constraints for every phase:

- BR-01 through BR-65 are preserved; code that would contradict an
  unresolved business rule stays disabled or provisional.
- O-01 through O-13 stay PROPOSED until explicit business approval is
  recorded in `docs/09-decision-register.md`.
- No production deployment and no real-money provider configuration.
- Every phase lands through a `fix/` or `feat/` branch and a reviewed PR;
  no merge while required CI is red or pending.
- Each phase reports changed files, tests run, PASS/FAIL/BLOCKED evidence,
  PR link and remaining defects.

## Workstreams

### CR-2-01 Plan and CI verification (this document)

- Verify the three latest `main` merge runs are green: PASS (see above).
- Produce this plan and the dependency matrix below.

### CR-2-02 Worker handlers (no external credentials required)

Current state: `run_outbox_once` handles `payment.event`, `refund.requested`
and `foundation.noop` only. `notification.send` and `tryon.render` rows are
enqueued but fall through to failure and dead-letter after five attempts.
Payouts have `reserve_payout`/`complete_payout`/`mark_payout_unknown` but no
outbox event, no provider command and no dispatch — the same defect class
CR-P0-04 fixed for refunds. `order.confirmed` is recorded but fans out to no
notification.

Scope:

- Introduce a provider registry (`PaymentGateway`, `PayoutProvider`,
  `WhatsAppSender`, `TryOnProvider`) passed to `run_outbox_once` instead of a
  single gateway; production adapter selection stays guarded by
  `validate_registry`.
- `notification.send` handler: load the `notification_queue` row, resolve the
  recipient contact, call `WhatsAppSender::send_template` through a durable
  provider command (same pattern as refunds), record provider reference and
  state transitions; on ambiguous outcome keep the command `UNKNOWN` for
  reconciliation; never log template payloads containing personal data.
- `tryon.render` handler: load the `tryon_sessions` row, call
  `TryOnProvider::render` via provider command, store the render reference;
  if the session was cancelled/DELETED before the result lands, call
  `TryOnProvider::delete` and erase the result (AT-41).
- `tryon.expire` scheduled sweep: worker calls `expire_tryons` on a
  scheduled-command cadence.
- `payout.requested` end to end: `reserve_payout` enqueues the event in the
  same transaction; worker dispatches `PayoutProvider::pay` through a durable
  provider command keyed by `business_ref`; UNKNOWN outcomes are reconciled
  by `lookup` before any resend (AT-36: owner never paid twice); definitive
  failure releases the payable reservation exactly once; completion posts the
  balanced payout ledger transaction once.
- `order.confirmed` fan-out: enqueue the order-confirmation notification in
  the same handling, idempotent on the event.
- Tests: deterministic dispatch for each new kind, crash/replay for payout
  command states (RESERVED→SUBMITTING→UNKNOWN→SUCCEEDED/FAILED), AT-36-style
  double-pay prevention, AT-41 late-render deletion, notification retry and
  quarantine. Mutation check: payout without the command row must not call
  the provider twice.
- Migration `0808` only if payout/notification commands need columns the
  refund pattern does not already provide.

### CR-2-03 Admin controls API (no external credentials required)

`booking_policy` (migration `0807`) has no write path; `serviceable_pincodes`
and `slot_templates` have no admin endpoints at all.

Scope:

- `PATCH /api/v1/admin/booking-policy`: revisioned update of hold_secs,
  horizon_days, min_lead_minutes, max_rental_days under
  `admin.policy.write`-class permission. Every write bumps `revision` and
  records actor + timestamp; values stay `provisional=true` until a recorded
  business decision — the flag can only be cleared by an approved decision
  reference, never by the API alone. Past bookings keep their snapshotted
  revision (AT-34 already tested).
- `PUT /api/v1/admin/pincodes/{id}` activate/deactivate. Deactivation keeps
  existing commitments and flags them for operational review (AT-45
  behaviour — new bookings already reject unserviceable pincodes).
- `POST/PUT /api/v1/admin/slot-templates` and slot-capacity management for
  the shared Raipur capacity pools, with the existing
  `reserved+confirmed <= capacity` invariant enforced and monitored.
- Audit entries for every admin write (existing audit infrastructure).
- OpenAPI + client regeneration; permission-denied and revision-conflict
  tests.

### CR-2-04 Customer web app (apps/web)

Replace the placeholder page with the customer journey from
`docs/06-screens-and-permissions.md`: catalog/category discovery, listing
detail with size/measurements/deposit/late rules, dates and slot selection,
quote + rental-terms acceptance, checkout and payment initiation, order
tracking, per-item cancellation/reschedule requests, refund status,
post-payment identity submission, saved addresses. Uses only existing API
endpoints + `@dressrent/api-client` (client extended where endpoints lack
typed helpers). No client-side role checks substitute for authorization.

### CR-2-05 Admin dashboard (apps/admin)

Functional modules per `docs/06`: operations overview, partner compliance
decisions, valuation desk, catalog/inventory approvals, calendar/occupancy,
serviceability + slots (uses CR-2-03 endpoints), dispatch/staff tasks,
assessment, finance (refund queue, payouts, reconciliation, invariants),
booking-policy controls, audit. Server-side authorization on every call.

### CR-2-06 Staff Mode + owner/boutique screens (apps/mobile)

Replace `staff.tsx`, `owner.tsx`, `boutique.tsx` placeholders: staff task
list/detail, manifest, OTP transfer confirmation for selected items only
(AT-21/22), failed-attempt recording, cleaning intake/ready updates where
authorized; owner application/evidence/offer/listing/earnings flows;
boutique submission/staff/listing flows within granted scope.

### CR-2-07 AT-01..48 evidence

Current: 18 automated, 30 deferred to manual/E2E
(`scripts/at-coverage.py` machine-verifies the map).

Plan per deferred scenario:

- Automate where the harness already supports it once CR-2-02 lands:
  AT-36 (payout reconciliation), AT-41 (late try-on result deleted),
  AT-43 (notification channel retry).
- Documented E2E scripts for flows that need the new UI or multi-actor
  steps; each must name the executed commands/screens, the database
  assertions and the PASS/FAIL result — a scenario is not PASS on code
  review alone.
- Keep anything that needs a real provider (e.g. true UPI confirmation),
  physical device or store stage marked BLOCKED, not PASS.
- The at-coverage map stays machine-verified; zero-test filters still fail.

### CR-2-08 Real provider sandbox adapters — BLOCKED on credentials

Razorpay (payments, refunds, webhooks) and RazorpayX (UPI payouts) are
candidates only; the code assumes no provider behaviour. Before this phase
executes, the dependency register requires per-provider sandbox evidence for:
signature header name and algorithm, replay window, idempotency key header
and lifetime, lookup-by-reference semantics, terminal outcome set and
pagination. Real adapters implement the existing traits, are validated by
`validate_registry`, and are exercised only against sandbox credentials.

Blocked inputs: provider selection approval, Razorpay key ID/secret,
RazorpayX account + UPI test handle, WhatsApp BSP credentials, SMS/OTP
sender credentials, try-on provider credentials.

### CR-2-09 Native builds, devices, production security — partially BLOCKED

- Expo prebuild + EAS build configuration for Android and iOS (can prepare
  without accounts).
- Physical-device workflows (staff tasks, OTP transfers) need a device and
  a reachable API — BLOCKED without hardware.
- Signed store builds/submissions — BLOCKED without Google Play and Apple
  Developer accounts.
- Production security checklist (secret rotation, TLS, guard G-suite
  verification) — documentable now; external evidence remains BLOCKED.

## Dependency matrix

| Workstream | Depends on | External blocker | Business decision |
| --- | --- | --- | --- |
| CR-2-02 worker handlers | CR-1 merged | none (mock adapters in tests) | none |
| CR-2-03 admin controls API | CR-1 merged | none | values stay provisional until O-decisions |
| CR-2-04 customer web | API surface (merged) | none | O-01/O-03 affect which dates are bookable; UI shows provisional policy |
| CR-2-05 admin dashboard | CR-2-03 | none | none (writes keep provisional flag) |
| CR-2-06 mobile screens | API surface | device for on-device evidence | none |
| CR-2-07 AT evidence | CR-2-02/03/04/05/06 per scenario | provider creds for real-money rows | O-05/O-07/O-08/O-10/O-11/O-13 affect expected outcomes |
| CR-2-08 real providers | CR-2-02 command pattern | Razorpay/RazorpayX/WhatsApp/OTP/try-on credentials | provider selection approval |
| CR-2-09 builds/security | CR-2-06 | Apple/Google accounts, device hardware | store enrolment approval |

## Decisions blocking production (for approval)

1. Payment provider selection + Razorpay sandbox credentials — blocks
   CR-2-08 and real-mode evidence for AT-11/12/17/36/46.
2. RazorpayX (or alternative) UPI payout account + sandbox access — blocks
   real payout execution; internal command pattern proceeds without it.
3. WhatsApp BSP and SMS/OTP sender credentials — blocks real notification
   and OTP delivery (AT-43 real-mode).
4. Try-on provider credentials — blocks real try-on renders; the feature
   flag stays off by default.
5. Apple Developer + Google Play accounts — blocks CR-2-09 store stages.
6. O-01 through O-13 remain PROPOSED. The ones that change user-visible
   behaviour once decided: O-01 (custody/booking of owner-held stock,
   AT-07), O-05 (multi-item ID deadline, AT-19), O-07/O-11 (payout vs.
   refund ordering, AT-38), O-13 (reschedule vs cancellation bands, AT-27).
   All current code paths keep the documented provisional behaviour.

## Definition of done for CR-2

- Every deferred AT scenario is either automated, covered by a documented
  executed E2E run, or explicitly BLOCKED with the named external input.
- All six provider kinds have real adapter implementations or stay
  BLOCKED with evidence; mock adapters never reach production config.
- All three apps have functional workflows for their documented roles.
- `verify-phase.sh P10` runs end to end; release stays NO-GO until the
  external gates clear.
