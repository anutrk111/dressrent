# CR-2-07 Release Gate — Evidence and Blockers

Status: **NO-GO** until every mandatory gate is satisfied. Each gate records
its current state, required evidence and specific blocker.

| Gate | Status | Required evidence | Blocker |
| --- | --- | --- | --- |
| Financial correctness | PARTIAL | AT-10/11/12/13/16/17/29/30/33/36/37/46/47 workflow tests; refund/payout/settlement idempotency; ledger balance | Outstanding AT-29/30/37/38/40/44 and deposit-side policy evidence; AT-33/35/39 now mapped in acceptance matrix |
| Access control & abuse | PARTIAL | AT-03/18/23/48 scope tests; revoked/unrelated rejection; OTP custody | AT-25/26/27/38 still GAP; AT-19/20 now mapped in acceptance matrix |
| Inventory & operational | PARTIAL | AT-04/05/06/07/08/09/10/16/24/45 capacity/occupancy/state | AT-24/25-28/31/32/34 remain GAP; AT-07/14/19/20 now mapped in acceptance matrix |
| Backup/restore | NOT-VERIFIED | AT-44 disposable-environment restore drill: bookings, ledger, pending commands, idempotency, audit, FK integrity | Mechanism proven (pg_dump/pg_restore + FK integrity on users/sessions/cities); financial fixture coverage pending — partially tested |
| Native device validation | BLOCKED | EAS dev-build install on physical Android/iOS: Keychain/Keystore session, native upload, OTP custody, logout/account-switch | No device + no store/EAS account |
| External providers | BLOCKED | Razorpay capture/refund, WhatsApp send/deliver, UPI payout, try-on render — sandbox credentials + webhooks | No provider credentials |
| Business decisions | OPEN | O-01..O-13 explicit confirmation (unpaid extension, identification, try-on timing, retention, routing, repair, maintenance, loss liability, damage threshold, dispute, payout schedule, pricing, bundle) | All 13 PROPOSED — none confirmed |

## Required before GO

1. All 48 AT rows = PASS or documented-BLOCKED with evidence.
2. Financial ledger balanced across every AT-11..17/29/30/33/36/37/46/47 scenario.
3. AT-44 restore drill executed and recorded.
4. Device validation on real Android + iOS hardware.
5. Live-provider sandbox flows verified (not mocked).
6. O-01..O-13 individually approved or explicitly deferred.

## Currently verified (automated, CI-referenced)

- Acceptance documentation currently maps 33/48 PASS, 14 GAP and 1 provider BLOCKED; PR-specific execution still requires CI evidence.
- `cr2_partner_media` (13 tests), `cr2_finance` (AT-46), `settlement` (AT-30/47), `crp0_inventory` (AT-10 family), `crp0_refunds` (AT-17 family), `cr2_staff_otp` (AT-21/22), `ops` (AT-23/24), `catalog`/`identity`/`availability`/`crp0_policy` suites — all pass on the latest `docs/dressrent-cr2-phase-c` CI.
- Mobile: `sessionCore`/`attachmentGuard`/`offerGuard`/`authFlow`/`nativeUpload` suites — 23+ tests.

## Explicitly not claimed

- Physical-device session/upload validation.
- Live-provider integration (all mocked).
- Business decisions (O-01..O-13 PROPOSED).
- Production deployment readiness.
