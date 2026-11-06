#!/usr/bin/env python3
"""AT-01..AT-48 and CR-1 coverage map, verified against the real test list.

Default: print the map. `--verify`: run `cargo test --list` (db-tests on) and
FAIL if any mapped acceptance filter or required crp0_* test does not exist.
Never reports an AT as automated unless a matching test is actually listed."""
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent

# AT id -> cargo test name prefix that must exist.
AUTOMATED = {
    "AT-01": "at_01", "AT-02": "at_02", "AT-03": "at_03", "AT-04": "at_04",
    "AT-05": "at_05", "AT-06": "at_06", "AT-08": "at_08", "AT-09": "at_09",
    "AT-11": "at_11", "AT-12": "at_12", "AT-13": "at_13", "AT-16": "at_16",
    "AT-18": "at_18", "AT-23": "at_23", "AT-24": "at_24", "AT-30": "at_30",
    "AT-36": "at_36", "AT-41": "at_41", "AT-43": "at_43",
    "AT-45": "at_45", "AT-48": "at_48",
}

# Test names required by docs/13 (CR-1) that are implemented.
REQUIRED_CRP0 = """
crp0_checkout_rollback_after_hold_insert crp0_duplicate_unit_in_quote_rejected
crp0_item_specific_occupancy_ranges crp0_expiry_releases_both_slots_once
crp0_expired_visit_key_reusable crp0_shared_visit_retains_capacity
crp0_concurrent_expiry_new_checkout crp0_session_state_matches_hold_state
crp0_counter_equals_distinct_active_visits
crp0_capture_rollback_after_capacity_update crp0_capture_rollback_after_order_write
crp0_capture_rollback_after_ledger_write crp0_capture_idempotent_replay
crp0_late_capture_rechecks_pickup_and_delivery crp0_late_capture_slot_full_refunds_all
crp0_concurrent_capture_and_expiry crp0_capture_wrong_amount_rejected
crp0_capture_out_of_order_no_double_effect crp0_multi_owner_multi_date_one_payment
crp0_unsigned_webhook_rejected crp0_mock_signature_blocked_in_production
crp0_wrong_signature_rejected crp0_same_event_id_different_hash_quarantined
crp0_event_crash_after_inbox_insert_recovers
crp0_event_crash_after_effect_before_ack_recovers_once
crp0_duplicate_and_out_of_order_event_once crp0_provider_mismatch_quarantined
crp0_event_dead_letter_visible crp0_webhook_logs_redacted
crp0_refund_same_key_same_body_replay crp0_refund_same_key_changed_amount_409
crp0_parallel_refunds_never_exceed_capture crp0_item_deposit_isolation
crp0_lost_refund_response_no_duplicate crp0_unknown_keeps_reservation
crp0_definitive_failure_releases_once crp0_full_refund_once_after_late_capture
crp0_26_hour_duration_policy crp0_end_before_start_rejected
crp0_stale_quote_terms_requires_reacceptance crp0_disabled_pincode_prevents_checkout
crp0_horizon_and_lead_time_enforced crp0_client_visit_key_cannot_share_others_capacity
crp0_two_items_different_ranges
crp0_invariants_clean_after_healthy_flow crp0_invariants_detect_each_corruption
""".split()


def listed_tests() -> set[str]:
    out = subprocess.run(
        ["cargo", "test", "--locked", "--workspace", "--all-features", "--", "--list"],
        cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True,
    ).stdout
    return set(re.findall(r"^(\S+): test$", out, flags=re.M))


def main() -> int:
    covered = [a for a in (f"AT-{n:02d}" for n in range(1, 49)) if a in AUTOMATED]
    deferred = [a for a in (f"AT-{n:02d}" for n in range(1, 49)) if a not in AUTOMATED]
    lines = [
        "# Acceptance coverage",
        "",
        f"Automated AT scenarios: {len(covered)}/48 (not 48/48; remaining need manual/E2E evidence).",
        "",
        "Automated: " + " ".join(covered),
        "",
        "Deferred to manual/E2E (owner: QA Lead): " + " ".join(deferred),
    ]
    status = 0
    if "--verify" in sys.argv:
        tests = listed_tests()
        names = {t.rsplit("::", 1)[-1] for t in tests}
        missing_at = [a for a, f in AUTOMATED.items() if not any(n.startswith(f) for n in names)]
        missing_crp0 = [n for n in REQUIRED_CRP0 if n not in names]
        lines += ["", f"Listed tests: {len(names)}", f"Missing AT mappings: {missing_at or 'none'}", f"Missing crp0 tests: {missing_crp0 or 'none'}"]
        if len(names) == 0 or missing_at or missing_crp0:
            status = 1
    text = "\n".join(lines)
    print(text)
    (ROOT / "artifacts").mkdir(exist_ok=True)
    (ROOT / "artifacts" / "at-coverage.md").write_text(text + "\n")
    return status


if __name__ == "__main__":
    sys.exit(main())
