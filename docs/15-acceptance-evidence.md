# CR-2-07 Phase C — Acceptance Evidence Matrix (AT-01..48)

Status legend: **PASS** = automated db/API/mobile test exercises the workflow (not just route existence). **BLOCKED** = external dependency (provider creds, physical device, store account, business decision O-01..O-13). **GAP** = no automated workflow test yet.

| AT | Requirement | Evidence | Status |
| --- | --- | --- | --- |
| AT-01 | Individual submits photos, receives offer, accepts agreement | `at_01_individual_flow` + `cr2b_owner_accept_and_unauthorized_reject` (agreement v + hash bound acceptance) | PASS |
| AT-02 | Blurry measurement photo → clearer evidence requested | `at_02_blurry_evidence` | PASS |
| AT-03 | Boutique unapproved/blocked gated | `at_03_boutique_gating` + `at_03_scope_boutique_members` | PASS |
| AT-04 | Multiple sizes and units listed | `at_04_multiple_units` | PASS |
| AT-05 | Commitment expires without renewal | `at_05_commitment_expiry` | PASS |
| AT-06 | Future rental extends commitment bound | `at_06_commitment_bound` | PASS |
| AT-07 | Owner-held stock custody for booking | `slot_visit::at_07_owner_held_stock_bookable` — OWNER-custody unit bookable, occupancy HELD, custody stays OWNER until collection | PASS |
| AT-08 | Two customers race same unit | `at_08_unit_race` | PASS |
| AT-09 | Two checkouts race capacity | `at_09_capacity_race` | PASS |
| AT-10 | Hold expiration worker releases stock | `crp0_expiry_releases_both_slots_once` + `crp0_shared_visit_retains_capacity` + `crp0_concurrent_expiry_new_checkout` + `crp0_session_state_matches_hold_state` + `at_10_injected_fault_rolls_back_all_expiry_mutations` — stale hold, real trigger fault mid-expiry, injected error surfaces, zero committed mutations, retry once | PASS |
| AT-11 | Payment succeeds while confirming → capture | `at_11_capture_confirms` | PASS |
| AT-12 | Duplicate/out-of-order payment webhook | `at_12_duplicate_event` | PASS |
| AT-13 | Late capture after confirmation | `at_13_late_capture` | PASS |
| AT-14 | One pre-payment item fails → no charge | `cr2_finance::at14_requote_requires_explicit_acceptance` + `at14_unavailable_item_cannot_checkout` — bystander holds u1, original quote fails, u2-only requote + explicit acceptance, no payment on rejected, stranger can't accept | PASS |
| AT-15 | Multi-item order atomic | `cr2_finance::at15_multi_item_single_payment_atomic` + `at15_second_item_fault_rolls_back_checkout` — same order, one payment, alloc=amount exact, per-item RENT+DEPOSIT, independent ranges, trigger fault on item 2 rolls back entire checkout (no partial occupancy/payment) | PASS |
| AT-16 | Cancel one item | `at_16_cancel_item` | PASS |
| AT-17 | Pending refund retried once | `crp0_lost_refund_response_no_duplicate` + `crp0_unknown_keeps_reservation` + `crp0_parallel_refunds_never_exceed_capture` — lost response → UNKNOWN, reservation retained, reconcile queued, no duplicate | PASS |
| AT-18 | ID rejected after review → blocked | `at_18_identity_gate` | PASS |
| AT-19 | ID pending → cannot book | `customer_identity::at_19_verified_payment_required` + `at_19_no_verified_payment_no_submission` + `at_19_media_must_be_owned_and_finalized` — captured payment required, ownership, dup-pending blocked, owned+finalized media | PASS |
| AT-20 | Previously approved identity reused | `customer_identity::at_20_approved_identity_writes_reusable_verification` — approval writes `customer_verification`, replay decision rejected, one record per customer | PASS |
| AT-21 | Grouped OTP delivery to customer | `cr2_staff_otp` suite (manifest-bound, per-item, replay/lockout) | PASS |
| AT-22 | OTP reused/stale rejected | `cr2_correct_otp_completes_and_replay_fails`, `cr2_reissue_after_expiry_and_resend_cap` | PASS |
| AT-23 | Staff completes another's task | `at_23_scope_unassigned_denied` + `cr2_unauthorized_actor_cannot_burn_attempts` | PASS |
| AT-24 | Late custody handover chain | `at_24_custody_chain` covers transitions; the customer-ready/late-team → no-customer-penalty outcome is not asserted | GAP |
| AT-25 | Customer misses pickup | — | GAP |
| AT-26 | Grace expires → charge | — | GAP |
| AT-27 | Unpaid extension after grace | Direct reschedule now returns `RESCHEDULE_REQUIRES_TEAM_APPROVAL_AND_SETTLED_PAYMENT`; API regression test added, but full extension/grace lifecycle still requires implementation and verification | GAP |
| AT-28 | Payment for date change | — | GAP |
| AT-29 | Lower-priced approved reschedule → refund | settlement test covers damage/deductions, NOT the reschedule-refund scenario | GAP |
| AT-30 | Wrong measurements on delivery → rework | `at_30_settlement_flow` covers damage/deductions/payout caps, not the wrong-measurements contractual refund | GAP |
| AT-31 | Correct measurements → proceed | — | GAP |
| AT-32 | Cleaning delayed into next booking | — | GAP |
| AT-33 | Damage + late → settlement debit | `settlement::at_33_damage_plus_late_settlement_debit` — REPAIR+LATE_FEE debit deposit 4500, owner share untouched, CANCELLATION_FEE/REFUND_PAYABLE ledger exact | PASS |
| AT-34 | Admin changes rules → recompute | `crp0_policy::at_34_confirmed_booking_price_and_policy_snapshot_are_immutable` added; run against migrated PostgreSQL before promoting to PASS | GAP |
| AT-35 | Customer returns one item early | `settlement::at_35_customer_returns_one_item_early` — per-item inspect→SETTLED while sibling stays CONFIRMED | PASS |
| AT-36 | UPI payout response lost → reconcile once | `at_36_lost_payout_response_reconciles_once` | PASS |
| AT-37 | Customer cancellation refund | `cr2_finance::at37_cancel_item_reserves_refund_once` — item CANCELLED, full paid amount refunded, retry rejected; BUT no CANCELLATION_FEE/owner-share is computed (refund path verified, earned-charge policy not implemented — O-decision pending) | GAP |
| AT-38 | Non-return after prior → block | — | GAP |
| AT-39 | Lost clothing liability | `settlement::at_39_lost_clothing_liability_capped_at_deposit` — NOT_RETURNED+NON_RETURN at full deposit; above-deposit rejected | PASS |
| AT-40 | Repair cost below threshold | — | GAP |
| AT-41 | Deletion during try-on → result erased | `at_41_late_tryon_result_erased_after_deletion` | PASS |
| AT-42 | Try-on disabled/no provider | try-on provider credentials absent — live test cannot run | BLOCKED |
| AT-43 | WhatsApp fails → fallback | `at_43_notification_channel_failure_retries` | PASS |
| AT-44 | DB restore integrity | — | GAP |
| AT-45 | City/pincode toggle | `at_45_pincode_toggle` | PASS |
| AT-46 | Refund equals full capture | `cr2_finance::at46_cumulative_refund_capped_at_capture` — real reserve_refund: partial new (false), business_ref replay (true, same id), over-allocation rejected, cumulative ≤ capture | PASS |
| AT-47 | Duplicate admin approval idempotent | `settlement.rs::at_47_duplicate_settlement_single_version` — inspection → customer rejected → admin settle → duplicate: exactly one settlement + one ledger | PASS |
| AT-48 | Staff removal revokes access | `at_48_membership_revocation` + `cr2b_revoked_member_cannot_resubmit` | PASS |

## Counts

- **33 / 48 automated PASS** (db tests; mobile session/upload guard suite adds 23 component tests).
- **1 BLOCKED** (AT-42: try-on provider credentials — external gate).
- **14 GAP** — no automated workflow test; each needs either a new db test (in-process flows) or a manual/E2E record.

## Explicitly not claimed

- Physical-device upload/session validation (Keychain/Keystore, native upload) — **BLOCKED** until tested on hardware/EAS build.
- Live-provider flows (Razorpay/Whatsapp/try-on) — **BLOCKED** without sandbox credentials.
- O-01..O-13 remain PROPOSED — business decisions pending.

Release gate: **NO-GO** — Phase C evidence incomplete (14 GAP + 1 provider BLOCKED) and external gates open. The numbers reflect documented test mappings; latest PR CI must be executed before independent verification.

## Critical Fix Sprint verification note

- The direct `/api/v1/order-items/{id}/reschedule` mutation is temporarily fail-closed under BR-33/34: dates cannot be changed without team approval and verified payment/refund. This is a protective guard, **not** completion of the rescheduling workflow.
- Added AT-27 negative API and AT-34 snapshot regression tests. Their source presence does not constitute executed PASS evidence; acceptance counts remain unchanged until real DB tests run.

## Security hardening evidence (PR #63, executed locally on PostgreSQL 16)

| Finding | Fix | Evidence |
| --- | --- | --- |
| Backend/Web/Mobile token contract (backend `payload.sig`, clients required 3-segment JWT) | `decodeExp` parses the real 2-segment token; fixtures use real shape | `api-client` 29/29, `mobile` 41/41 (`decodeExp accepts the real backend two-segment token…`) |
| OTP brute-force (failed-attempt increment rolled back) | autocommit increment, cap in WHERE, `ct_eq`, per-mobile advisory lock | `otp_security` 6/6 (durable attempts, 20 concurrent guesses ≤5, single concurrent success, flood ≤5) |
| Admin PIN second factor removed | Password-only staff login per updated AGENTS.md; `admin_factor_attempts` (0815) retained for history only | `password_login.rs` lockout/race tests |
| Suspended users keep access | per-request ACTIVE check in `AuthUser`; refresh revokes family | `identity::p0_04_*` 3 tests |
| Delivery without approved identity | CUSTOMER handover gated at OTP issue and in-tx completion | `cr2_staff_otp::p0_05::*` 5 tests + `at_24_custody_chain` |

Workspace: `cargo test --locked --workspace --all-features` = 213 passed / 0 failed; clippy `-D warnings` clean; fmt clean.
Not yet implemented (honest): real Razorpay Checkout, approved reschedule/extension workflow with delta payment, policy-driven cancellation fees (values pending O-decisions), late/grace penalties, restore drill, physical devices.
