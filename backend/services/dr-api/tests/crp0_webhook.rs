#![cfg(feature = "db-tests")]
//! CR-P0-03: authenticated ingestion, durable inbox, worker retry/recovery.
mod common;
use common::*;
use dr_api::{AppState, router};
use dr_persistence::checkout::{self, Receipt};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

fn app(pool: &PgPool) -> axum::Router {
    router(AppState::for_tests(pool.clone()))
}

/// Seed a HELD session with a payment order; returns (session, amount).
async fn payable(pool: &PgPool) -> (Uuid, i64) {
    let (u, d) = (unit(pool).await, slot(pool, "DELIVERY", 5).await);
    let who = user(pool).await;
    let (session, _, amount) = paid_session(
        pool,
        who,
        &[item(
            u,
            &dt("2026-11-10"),
            &dt("2026-11-12"),
            Some((d, "h")),
            None,
        )],
    )
    .await;
    (session, amount)
}

fn capture_body(session: Uuid, amount: i64, event_id: &str, pay_ref: &str) -> String {
    json!({"event_id":event_id,"event_type":"payment.captured","checkout_session_id":session,"provider_payment_id":pay_ref,"amount_paise":amount,"currency":"INR"}).to_string()
}

async fn event_status(pool: &PgPool, event_id: &str) -> String {
    sqlx::query_scalar("SELECT status FROM provider_events WHERE event_id=$1")
        .bind(event_id)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_unsigned_webhook_rejected(pool: PgPool) {
    let app = app(&pool);
    let (session, amount) = payable(&pool).await;
    let raw = capture_body(session, amount, "e-1", "p-1");
    let (status, body) = post_webhook(&app, &raw, None).await;
    assert_eq!(status, 401);
    assert_eq!(body["code"], "INVALID_SIGNATURE");
    assert_eq!(
        count(&pool, "SELECT count(*) FROM provider_events").await,
        0
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM outbox_events WHERE event_type='payment.event'"
        )
        .await,
        0
    );
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_wrong_signature_rejected(pool: PgPool) {
    let app = app(&pool);
    let (session, amount) = payable(&pool).await;
    let raw = capture_body(session, amount, "e-2", "p-2");
    // Valid signature for a DIFFERENT body (tampered amount after signing).
    let tampered = capture_body(session, amount - 1, "e-2", "p-2");
    let (status, _) = post_webhook(&app, &tampered, Some(&sign(raw.as_bytes()))).await;
    assert_eq!(status, 401);
    assert_eq!(
        count(&pool, "SELECT count(*) FROM provider_events").await,
        0
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM payments WHERE state='CAPTURED'"
        )
        .await,
        0
    );
}

/// The old unkeyed scheme (plain SHA-256 of the body, computable by anyone)
/// must never authenticate an event.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_mock_signature_blocked_in_production(pool: PgPool) {
    let app = app(&pool);
    let (session, amount) = payable(&pool).await;
    let raw = capture_body(session, amount, "e-3", "p-3");
    let forged = dr_persistence::crypto::to_hex(&dr_persistence::crypto::sha256(raw.as_bytes()));
    let (status, _) = post_webhook(&app, &raw, Some(&forged)).await;
    assert_eq!(status, 401);
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM payments WHERE state='CAPTURED'"
        )
        .await,
        0
    );
    // No secret configured => fails closed rather than accepting anything.
    let mut state = AppState::for_tests(pool.clone());
    state.webhook_secret = None;
    let (status, _) = post_webhook(&router(state), &raw, Some(&forged)).await;
    assert_eq!(status, 503);
}

/// Same event id, different bytes: stored event quarantined, nothing processed.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_same_event_id_different_hash_quarantined(pool: PgPool) {
    let app = app(&pool);
    let (session, amount) = payable(&pool).await;
    let first = capture_body(session, amount, "e-4", "p-4");
    assert_eq!(
        post_webhook(&app, &first, Some(&sign(first.as_bytes())))
            .await
            .0,
        200
    );
    let second = capture_body(session, amount + 100, "e-4", "p-4");
    let (status, body) = post_webhook(&app, &second, Some(&sign(second.as_bytes()))).await;
    assert_eq!(
        (status.as_u16(), body["code"].as_str()),
        (409, Some("EVENT_CONFLICT"))
    );
    assert_eq!(event_status(&pool, "e-4").await, "QUARANTINED");
    drain_outbox(&pool).await;
    assert_eq!(
        count(&pool, "SELECT count(*) FROM orders").await,
        0,
        "quarantined event must not confirm"
    );
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM audit_events WHERE event_type='payment.event_conflict'"
        )
        .await,
        1
    );
}

/// Crash after the inbox insert (before any processing): the event is durable
/// and a later worker pass processes it exactly once.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_event_crash_after_inbox_insert_recovers(pool: PgPool) {
    let app = app(&pool);
    let (session, amount) = payable(&pool).await;
    let raw = capture_body(session, amount, "e-5", "p-5");
    assert_eq!(
        post_webhook(&app, &raw, Some(&sign(raw.as_bytes())))
            .await
            .0,
        200
    );
    // "Crash": the worker never ran. State is durable and unprocessed.
    assert_eq!(event_status(&pool, "e-5").await, "RECEIVED");
    assert_eq!(count(&pool, "SELECT count(*) FROM orders").await, 0);
    // Provider redelivers the same bytes: accepted as duplicate, no second queue item.
    let (_, dup) = post_webhook(&app, &raw, Some(&sign(raw.as_bytes()))).await;
    assert_eq!(dup["duplicate"], true);
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM outbox_events WHERE event_type='payment.event'"
        )
        .await,
        1
    );
    // Worker restarts.
    drain_outbox(&pool).await;
    assert_eq!(event_status(&pool, "e-5").await, "PROCESSED");
    assert_eq!(count(&pool, "SELECT count(*) FROM orders").await, 1);
    assert_system_invariants(&pool).await;
}

/// Crash after the business effect committed but before the outbox ack: the
/// redelivered item is a no-op (still exactly one order and ledger posting).
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_event_crash_after_effect_before_ack_recovers_once(pool: PgPool) {
    let app = app(&pool);
    let (session, amount) = payable(&pool).await;
    let raw = capture_body(session, amount, "e-6", "p-6");
    post_webhook(&app, &raw, Some(&sign(raw.as_bytes()))).await;
    // Effect commits, then the worker "dies" before ack.
    let evidence =
        checkout::VerifiedCapture::from_event(&serde_json::from_str(&raw).unwrap()).unwrap();
    checkout::process_capture(&pool, &evidence).await.unwrap();
    // Lease expires; the item is reclaimed and handled again.
    sqlx::query("UPDATE outbox_events SET state='PROCESSING',lease_until=now()-interval '1s',lease_token=gen_random_uuid() WHERE event_type='payment.event'")
        .execute(&pool)
        .await
        .unwrap();
    drain_outbox(&pool).await;
    assert_eq!(count(&pool, "SELECT count(*) FROM orders").await, 1);
    assert_eq!(
        count(&pool, "SELECT count(*) FROM ledger_transactions").await,
        1
    );
    assert_eq!(event_status(&pool, "e-6").await, "PROCESSED");
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM outbox_events WHERE event_type='payment.event' AND state='DONE'"
        )
        .await,
        1
    );
    assert_system_invariants(&pool).await;
}

/// Duplicate delivery and a capture that arrives BEFORE its payment order
/// exists: retried, then applied exactly once.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_duplicate_and_out_of_order_event_once(pool: PgPool) {
    let app = app(&pool);
    let (u, d) = (unit(&pool).await, slot(&pool, "DELIVERY", 5).await);
    let who = user(&pool).await;
    let session = checkout_for(
        &pool,
        who,
        &[item(
            u,
            &dt("2026-11-10"),
            &dt("2026-11-12"),
            Some((d, "h")),
            None,
        )],
    )
    .await
    .unwrap();
    let raw = capture_body(session, 40000, "e-7", "p-7");
    for _ in 0..2 {
        post_webhook(&app, &raw, Some(&sign(raw.as_bytes()))).await;
    }
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM outbox_events WHERE event_type='payment.event'"
        )
        .await,
        1
    );
    drain_outbox(&pool).await; // no payment order yet -> transient failure
    assert_eq!(event_status(&pool, "e-7").await, "RETRYABLE");
    assert_eq!(count(&pool, "SELECT count(*) FROM orders").await, 0);
    checkout::create_payment_order(&pool, who, session)
        .await
        .unwrap();
    // Backoff elapsed.
    sqlx::query("UPDATE outbox_events SET next_attempt_at=now() WHERE event_type='payment.event'")
        .execute(&pool)
        .await
        .unwrap();
    drain_outbox(&pool).await;
    assert_eq!(event_status(&pool, "e-7").await, "PROCESSED");
    assert_eq!(count(&pool, "SELECT count(*) FROM orders").await, 1);
    assert_system_invariants(&pool).await;
}

/// Authentic-but-wrong event (amount differs from the internal payment):
/// quarantined for reconciliation, never confirmed.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_provider_mismatch_quarantined(pool: PgPool) {
    let app = app(&pool);
    let (session, amount) = payable(&pool).await;
    let raw = capture_body(session, amount - 500, "e-8", "p-8");
    assert_eq!(
        post_webhook(&app, &raw, Some(&sign(raw.as_bytes())))
            .await
            .0,
        200
    );
    drain_outbox(&pool).await;
    assert_eq!(event_status(&pool, "e-8").await, "QUARANTINED");
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM payments WHERE state='CAPTURED'"
        )
        .await,
        0
    );
    assert_eq!(count(&pool, "SELECT count(*) FROM orders").await, 0);
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM outbox_events WHERE event_type='payment.event' AND state='DONE'"
        )
        .await,
        1,
        "permanent fault is acked, not retried forever"
    );
}

/// Exhausted retries become DEAD on both the event and the outbox item.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_event_dead_letter_visible(pool: PgPool) {
    let app = app(&pool);
    let who = user(&pool).await;
    let raw = capture_body(Uuid::new_v4(), 40000, "e-9", "p-9"); // unknown session: never succeeds
    let _ = who;
    post_webhook(&app, &raw, Some(&sign(raw.as_bytes()))).await;
    for _ in 0..6 {
        drain_outbox(&pool).await;
        sqlx::query("UPDATE outbox_events SET next_attempt_at=now() WHERE event_type='payment.event' AND state='PENDING'").execute(&pool).await.unwrap();
    }
    assert_eq!(event_status(&pool, "e-9").await, "DEAD");
    assert_eq!(
        count(
            &pool,
            "SELECT count(*) FROM outbox_events WHERE event_type='payment.event' AND state='DEAD'"
        )
        .await,
        1
    );
    let last_error: String =
        sqlx::query_scalar("SELECT last_error FROM provider_events WHERE event_id='e-9'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(last_error, "RETRIES_EXHAUSTED");
}

/// Rejections never echo payload/secret material, and a REAL quarantine path
/// stores only a fixed error code (no payload text).
#[sqlx::test(migrations = "../../../db/migrations")]
async fn crp0_webhook_logs_redacted(pool: PgPool) {
    let app = app(&pool);
    let (session, amount) = payable(&pool).await;
    let marker = "secret-looking-ref-123";
    let (status, rejected) = post_webhook(
        &app,
        &capture_body(session, amount, "e-10", marker),
        Some("bad"),
    )
    .await;
    assert_eq!(status, 401);
    let text = rejected.to_string();
    for leaked in [marker, "test-webhook-secret", &session.to_string()] {
        assert!(!text.contains(leaked), "response leaked {leaked}");
    }
    // Authentic event with a wrong amount goes through the real mismatch path.
    let raw = capture_body(session, amount - 1, "e-11", marker);
    assert_eq!(
        post_webhook(&app, &raw, Some(&sign(raw.as_bytes())))
            .await
            .0,
        200
    );
    drain_outbox(&pool).await;
    assert_eq!(event_status(&pool, "e-11").await, "QUARANTINED");
    let errs: Vec<Option<String>> = sqlx::query_scalar("SELECT last_error FROM provider_events")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert!(
        errs.iter()
            .flatten()
            .all(|e| e.chars().all(|c| c.is_ascii_uppercase() || c == '_')),
        "{errs:?}"
    );
    assert!(errs.iter().flatten().all(|e| !e.contains(marker)));
    let _ = Receipt::Accepted;
}
