# Corrective Implementation Plan — Revision CR-1

Baseline: `main` at `821a017`. Supplements `docs/10-implementation-plan.md` rev 3; does not supersede it. BR-01–BR-65 binding; O-01–O-13 remain PROPOSED. `CR-P0` = critical corrective priority, not the original P0 phase. Release verdict: NO-GO until all gates verified.

## Defect register

| ID | Sev | Defect |
| --- | --- | --- |
| PAY-01 | CRITICAL | `store_event()` accepts publicly-computable raw-body SHA-256 hex as mock signature — no real provider HMAC/lookup |
| PAY-02 | CRITICAL | Provider event inserted before processing; failed first processing gets short-circuited by later duplicates — needs durable retry |
| PAY-03 | CRITICAL | `create_payment_order()` assigns local UUID as `provider_order_id` without a live gateway operation |
| TX-01 | CRITICAL | `create_checkout()` commits holds via `hold_resources(pool)` then inserts session separately — strand risk |
| TX-02 | CRITICAL | `process_capture()` calls `confirm_hold(pool)` which commits its own transaction inside the outer one |
| INV-01 | CRITICAL | `expire_stale()` marks rows EXPIRED without decrementing slot counters or expiring the session |
| INV-02 | CRITICAL | Late capture rechecks units but not delivery/pickup capacity |
| INV-03 | HIGH | `capacity_reservations` single `holder_id` + `UNIQUE(slot_id,visit_key)` breaks shared visits and key reuse |
| INV-04 | HIGH | Union range applied to every unit — overblocks per-item dates (BR-29) |
| FIN-01 | CRITICAL | Refund reservation never dispatches a provider command; worker is a `foundation.noop` stub |
| QA-01 | HIGH | CI doesn't run the prescribed acceptance/reconciliation gates; 18/48 AT automated |
| QA-02 | HIGH | verify scripts check unrelated env vars / missing provider-check script |
| PRODUCT-01 | HIGH | Web/admin home screens are placeholders; worker has no business handlers |

Also flagged: `days_between` uses calendar diff vs confirmed 24h policy (BR-22); prepayment checks not all enforced (BR-23/24/25/32); client-supplied `visit_key` can join unrelated customers (O-04 server-side normalization required).

## Target invariants (every PR must preserve)

- Verified money: events never self-establish capture; verify authenticity, refs, currency, amount, state, internal mapping; UNKNOWN → reconcile.
- Exactly one business effect per event/capture; duplicates/out-of-order cause no duplicate effect.
- All-or-nothing checkout: session + unit holds + both visit reservations + counters in one tx.
- All-or-nothing confirmation: one tx, defined lock order, no nested/pool commits.
- Whole-hold expiry as a session: units + visit refs + counters released exactly once.
- Late capture: reacquire every item's own window + both slots, else atomic full refund.
- Counter reconciliation: counters = distinct active visits; 0 ≤ r+c ≤ capacity.
- Financial limits: locked balances; reserved+completed ≤ funded; per-item deposit isolation; balanced ledger.
- Uncertain provider results keep unique business ref + reservation until reconciled.
- Immutable accepted terms (BR-29/48/63); server-side authorization; production rejects mocks/fixed OTP/test routes.

## Corrective phases

- CR-P0-00 — baseline + reproducible failing tests (`fix/dressrent-crp0-baseline`)
- CR-P0-01 — atomic allocation + whole-hold expiry (`fix/dressrent-crp0-inventory`): `_tx` helpers, session-scoped expiry, visit refcounting, per-item ranges, counter invariant, required `crp0_*` tests
- CR-P0-02 — verified capture + atomic order/ledger (`fix/dressrent-crp0-capture`): typed verified-capture command, `confirm_capture_tx` only path, disposition record
- CR-P0-03 — secure webhook inbox + worker retry/reconciliation (`fix/dressrent-crp0-webhook-recovery`): secret-signed verification, inbox states, SKIP LOCKED worker, quarantine
- CR-P0-04 — refund dispatch + money safety (`fix/dressrent-crp0-refunds`): provider commands in refund tx, worker-only external calls, UNKNOWN handling, reconciliation view
- CR-P0-05 — quote/policy guardrails (`fix/dressrent-crp0-quote-policy`): 24h duration policy, stale-term recheck, server-side visit grouping, horizon/lead-time
- CR-P0-06 — CI/evidence accuracy (`fix/dressrent-crp0-qa`): full gates in CI, honest BLOCKED separation, evidence capture

## Gates

- **Gate A** (internal merge): all corrective code + negative tests reviewed; zero CRITICAL defects; fault-injection/concurrency clean; migration forward verified.
- **Gate B** (sandbox): real provider creds + adapters; signed-webhook tamper + capture + refund + payout on sandbox; real OTP/storage/worker checks.
- **Gate C** (launch): all 48 AT pass with evidence; gating O decisions confirmed; security/backup/restore/observability; native builds + device + store approvals.

Launch target 10 Nov 2026 remains a goal, not evidence. Any incomplete gate is BLOCKED or FAIL; release stays NO-GO.

Full defect details, pseudocode, required test names and reporting template are in the source CR-1 document (project manager copy, 6 Nov 2026).

## Execution status (updated with each corrective PR)

| Phase | PR | State |
| --- | --- | --- |
| CR-P0-01 inventory (+ stabilization of #14) | #14, #15 | merged |
| CR-P0-02 atomic capture | #16 | merged |
| CR-P0-03 webhook inbox/worker | #17 | merged |
| CR-P0-04 refund commands | #18 | merged |
| CR-P0-05 policy guardrails | #19 | open |
| CR-P0-06 CI/evidence | this PR | open |

Known remaining defects: no real payment/refund/payout adapter (Gate B BLOCKED); owner payouts have no worker dispatch or provider command yet; `notification.send` and `tryon.render` outbox items have no worker handler (PRODUCT-01); web/admin screens beyond login are placeholders; booking_policy has no admin API; lead time, max rental and rounding values await business confirmation; 30 of 48 AT scenarios are not automated. Release verdict remains NO-GO.
