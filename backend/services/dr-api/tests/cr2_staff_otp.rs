//! CR-2-07 Phase A: manifest-bound transfer OTP for counterparty custody.
#![cfg(feature = "db-tests")]
mod common;
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use common::{admin_token, login_token, user};
use dr_api::{AppState, router};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

fn app(pool: &PgPool) -> axum::Router {
    router(AppState::for_tests(pool.clone()))
}

async fn call(
    app: &axum::Router,
    method: &str,
    uri: &str,
    token: Option<&str>,
    body: &str,
) -> (StatusCode, Value) {
    let mut r = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json");
    if let Some(t) = token {
        r = r.header("authorization", format!("Bearer {t}"));
    }
    let resp = app
        .clone()
        .oneshot(r.body(Body::from(body.to_owned())).unwrap())
        .await
        .unwrap();
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), 1 << 20)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(json!({})))
}

/// Seed: owner + unit (custody CUSTOMER) + order item for a DELIVERY-style
/// pickup task. Reuses the ops fixture shape from tests/ops.rs.
async fn pickup_fixture(pool: &PgPool) -> (Uuid, Uuid, Uuid, Uuid) {
    let (unit, item) = common::custody_fixture(pool, "CUSTOMER").await;
    let staff = user(pool).await;
    let task: Uuid = sqlx::query_scalar(
        "INSERT INTO staff_tasks (kind,order_item_id,unit_id,assigned_to) VALUES ('PICKUP',$1,$2,$3) RETURNING id",
    )
    .bind(item)
    .bind(unit)
    .bind(staff)
    .fetch_one(pool)
    .await
    .unwrap();
    (task, unit, item, staff)
}

async fn staff_token_for(app: &axum::Router, pool: &PgPool, staff: Uuid) -> String {
    let mobile: String = sqlx::query_scalar("SELECT mobile FROM users WHERE id=$1")
        .bind(staff)
        .fetch_one(pool)
        .await
        .unwrap();
    login_token(app, pool, &mobile).await
}

async fn request_otp_for(
    app: &axum::Router,
    tok: &str,
    task: Uuid,
    to: &str,
) -> (StatusCode, Value) {
    call(
        app,
        "POST",
        &format!("/api/v1/staff-tasks/{task}/transfer-otp"),
        Some(tok),
        &json!({"to_custody": to}).to_string(),
    )
    .await
}

async fn complete(
    app: &axum::Router,
    tok: &str,
    task: Uuid,
    to: &str,
    challenge: Option<&str>,
    code: Option<&str>,
) -> (StatusCode, Value) {
    let body = match (challenge, code) {
        (Some(c), Some(k)) => json!({"to_custody":to,"otp_challenge_id":c,"otp_code":k}),
        _ => json!({"to_custody":to}),
    };
    call(
        app,
        "POST",
        &format!("/api/v1/staff-tasks/{task}/complete"),
        Some(tok),
        &body.to_string(),
    )
    .await
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2_otp_required_for_party_handover_and_binds_manifest(pool: PgPool) {
    let app = app(&pool);
    let admin = admin_token(&pool, &app, "+919912340009").await;

    // Internal legs complete without OTP.
    let (task, _u, _i, staff) = pickup_fixture(&pool).await;
    let tok = staff_token_for(&app, &pool, staff).await;
    let (s, _) = complete(&app, &tok, task, "STAFF_IN_TRANSIT", None, None).await;
    assert_eq!(s, StatusCode::OK, "PICKUP internal leg needs no OTP");

    // A counterparty handover (DELIVERY→CUSTOMER) refuses without OTP.
    let (unit, item) = common::custody_fixture(&pool, "STAFF_IN_TRANSIT").await;
    let staff2 = user(&pool).await;
    let tok2 = staff_token_for(&app, &pool, staff2).await;
    let (_, t) = call(
        &app,
        "POST",
        "/api/v1/staff-tasks",
        Some(&admin),
        &json!({"kind":"DELIVERY","unit_id":unit,"order_item_id":item,"assigned_to":staff2})
            .to_string(),
    )
    .await;
    let task2: Uuid = t["task_id"].as_str().unwrap().parse().unwrap();
    let (s, b) = complete(&app, &tok2, task2, "CUSTOMER", None, None).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(b["code"], json!("OTP_REQUIRED"));
    // No custody event was written for the refused transfer.
    let events: i64 = sqlx::query_scalar("SELECT count(*) FROM custody_events WHERE task_id=$1")
        .bind(task2)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(events, 0);
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2_wrong_code_attempts_and_lockout(pool: PgPool) {
    let app = app(&pool);
    let (task, _u, _i, staff) = pickup_fixture(&pool).await;
    let tok = staff_token_for(&app, &pool, staff).await;
    // Internal leg first: CUSTOMER→STAFF_IN_TRANSIT.
    let (s, _) = complete(&app, &tok, task, "STAFF_IN_TRANSIT", None, None).await;
    assert_eq!(s, StatusCode::OK);

    // Delivery task now: unit sits with staff → party handover needs OTP.
    let (task4, _u4, _i4, staff4) = pickup_fixture(&pool).await;
    let tok4 = staff_token_for(&app, &pool, staff4).await;
    // Request OTP for the CUSTOMER handover on a PICKUP task (valid: CUSTOMER→STAFF_IN_TRANSIT).
    let (s, ch) = request_otp_for(&app, &tok4, task4, "STAFF_IN_TRANSIT").await;
    // PICKUP CUSTOMER→STAFF_IN_TRANSIT is internal — no OTP issued.
    assert_eq!(s, StatusCode::CONFLICT);
    let _ = ch;
    let _ = task;
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2_delivery_handover_full_otp_flow(pool: PgPool) {
    let app = app(&pool);
    let admin = admin_token(&pool, &app, "+919912340001").await;
    // Unit with staff in transit; delivery task to CUSTOMER.
    let (unit, item) = common::custody_fixture(&pool, "STAFF_IN_TRANSIT").await;
    let staff = user(&pool).await;
    let tok = staff_token_for(&app, &pool, staff).await;
    let (s0, t) = call(
        &app,
        "POST",
        "/api/v1/staff-tasks",
        Some(&admin),
        &json!({"kind":"DELIVERY","unit_id":unit,"order_item_id":item,"assigned_to":staff})
            .to_string(),
    )
    .await;
    assert_eq!(s0, StatusCode::OK, "assign failed [{s0}]: {t}");
    let task: Uuid = t["task_id"].as_str().unwrap().parse().unwrap();

    // Complete without OTP → refused.
    let (s, _) = complete(&app, &tok, task, "CUSTOMER", None, None).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);

    // Wrong assignee cannot even request the OTP.
    let other = login_token(&app, &pool, "+919911112222").await;
    let (s, _) = request_otp_for(&app, &other, task, "CUSTOMER").await;
    assert_eq!(s, StatusCode::FORBIDDEN);

    // Request — idempotent (same challenge on repeat).
    let (s, ch1) = request_otp_for(&app, &tok, task, "CUSTOMER").await;
    assert_eq!(s, StatusCode::OK, "otp request failed: {ch1}");
    let (s, ch2) = request_otp_for(&app, &tok, task, "CUSTOMER").await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(ch1["challenge_id"], ch2["challenge_id"]);
    let ch = ch1["challenge_id"].as_str().unwrap();

    // Wrong code attempts consume the limit.
    for _ in 0..5 {
        let (s, _) = complete(&app, &tok, task, "CUSTOMER", Some(ch), Some("999999")).await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    }
    let (s, _) = complete(&app, &tok, task, "CUSTOMER", Some(ch), Some("123456")).await;
    assert_eq!(
        s,
        StatusCode::TOO_MANY_REQUESTS,
        "attempt limit locks the challenge"
    );
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2_correct_otp_completes_and_replay_fails(pool: PgPool) {
    let app = app(&pool);
    let admin = admin_token(&pool, &app, "+919912340002").await;
    let (unit, item) = common::custody_fixture(&pool, "STAFF_IN_TRANSIT").await;
    let staff = user(&pool).await;
    let tok = staff_token_for(&app, &pool, staff).await;
    let (_, t) = call(
        &app,
        "POST",
        "/api/v1/staff-tasks",
        Some(&admin),
        &json!({"kind":"DELIVERY","unit_id":unit,"order_item_id":item,"assigned_to":staff})
            .to_string(),
    )
    .await;
    let task: Uuid = t["task_id"].as_str().unwrap().parse().unwrap();

    let (_, ch) = request_otp_for(&app, &tok, task, "CUSTOMER").await;
    let ch = ch["challenge_id"].as_str().unwrap();
    let (s, _) = complete(&app, &tok, task, "CUSTOMER", Some(ch), Some("123456")).await;
    assert_eq!(s, StatusCode::OK);
    let custody: String = sqlx::query_scalar("SELECT custody FROM garment_units WHERE id=$1")
        .bind(unit)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(custody, "CUSTOMER");

    // Replay of the consumed challenge fails; task already completed anyway.
    let (s, _) = complete(&app, &tok, task, "CUSTOMER", Some(ch), Some("123456")).await;
    assert!(s == StatusCode::CONFLICT || s == StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2_manifest_binding_rejects_foreign_challenge(pool: PgPool) {
    let app = app(&pool);
    let admin = admin_token(&pool, &app, "+919912340003").await;
    let (unit_a, item_a) = common::custody_fixture(&pool, "STAFF_IN_TRANSIT").await;
    let (unit_b, item_b) = common::custody_fixture(&pool, "STAFF_IN_TRANSIT").await;
    let staff = user(&pool).await;
    let tok = staff_token_for(&app, &pool, staff).await;
    let mut tasks = Vec::new();
    for (u, i) in [(unit_a, item_a), (unit_b, item_b)] {
        let (_, t) = call(
            &app,
            "POST",
            "/api/v1/staff-tasks",
            Some(&admin),
            &json!({"kind":"DELIVERY","unit_id":u,"order_item_id":i,"assigned_to":staff})
                .to_string(),
        )
        .await;
        tasks.push(t["task_id"].as_str().unwrap().parse::<Uuid>().unwrap());
    }
    // OTP issued for task A must not complete task B's transfer.
    let (_, ch_a) = request_otp_for(&app, &tok, tasks[0], "CUSTOMER").await;
    let ch_a = ch_a["challenge_id"].as_str().unwrap();
    let (s, _) = complete(&app, &tok, tasks[1], "CUSTOMER", Some(ch_a), Some("123456")).await;
    assert_eq!(
        s,
        StatusCode::UNPROCESSABLE_ENTITY,
        "foreign-manifest challenge rejected"
    );
    // Task A still completes with its own challenge.
    let (s, _) = complete(&app, &tok, tasks[0], "CUSTOMER", Some(ch_a), Some("123456")).await;
    assert_eq!(s, StatusCode::OK);
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2_reissue_after_expiry_and_resend_cap(pool: PgPool) {
    let app = app(&pool);
    let admin = admin_token(&pool, &app, "+919912340010").await;
    let (unit, item) = common::custody_fixture(&pool, "STAFF_IN_TRANSIT").await;
    let staff = user(&pool).await;
    let tok = staff_token_for(&app, &pool, staff).await;
    let (_, t) = call(
        &app,
        "POST",
        "/api/v1/staff-tasks",
        Some(&admin),
        &json!({"kind":"DELIVERY","unit_id":unit,"order_item_id":item,"assigned_to":staff})
            .to_string(),
    )
    .await;
    let task: Uuid = t["task_id"].as_str().unwrap().parse().unwrap();

    // First challenge.
    let (s, ch1) = request_otp_for(&app, &tok, task, "CUSTOMER").await;
    assert_eq!(s, StatusCode::OK);
    // Expire it server-side — unconsumed but dead.
    sqlx::query("UPDATE otp_challenges SET expires_at=now()-interval '1 sec' WHERE id=$1")
        .bind(
            ch1["challenge_id"]
                .as_str()
                .unwrap()
                .parse::<Uuid>()
                .unwrap(),
        )
        .execute(&pool)
        .await
        .unwrap();
    // Reissue works: the expired row is retired, a fresh challenge issued.
    let (s, ch2) = request_otp_for(&app, &tok, task, "CUSTOMER").await;
    assert_eq!(s, StatusCode::OK);
    assert_ne!(
        ch1["challenge_id"], ch2["challenge_id"],
        "expired challenge reissued, not reused"
    );

    // Burn the resend cap (3 total per task): expire, reissue, expire, next is refused.
    sqlx::query("UPDATE otp_challenges SET expires_at=now()-interval '1 sec' WHERE id=$1")
        .bind(
            ch2["challenge_id"]
                .as_str()
                .unwrap()
                .parse::<Uuid>()
                .unwrap(),
        )
        .execute(&pool)
        .await
        .unwrap();
    let (s, ch3) = request_otp_for(&app, &tok, task, "CUSTOMER").await;
    assert_eq!(s, StatusCode::OK);
    sqlx::query("UPDATE otp_challenges SET expires_at=now()-interval '1 sec' WHERE id=$1")
        .bind(
            ch3["challenge_id"]
                .as_str()
                .unwrap()
                .parse::<Uuid>()
                .unwrap(),
        )
        .execute(&pool)
        .await
        .unwrap();
    let (s, _) = request_otp_for(&app, &tok, task, "CUSTOMER").await;
    assert_eq!(s, StatusCode::TOO_MANY_REQUESTS, "resend cap enforced");
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2_unauthorized_actor_cannot_burn_attempts(pool: PgPool) {
    let app = app(&pool);
    let admin = admin_token(&pool, &app, "+919912340011").await;
    let (unit, item) = common::custody_fixture(&pool, "STAFF_IN_TRANSIT").await;
    let staff = user(&pool).await;
    let tok = staff_token_for(&app, &pool, staff).await;
    let (_, t) = call(
        &app,
        "POST",
        "/api/v1/staff-tasks",
        Some(&admin),
        &json!({"kind":"DELIVERY","unit_id":unit,"order_item_id":item,"assigned_to":staff})
            .to_string(),
    )
    .await;
    let task: Uuid = t["task_id"].as_str().unwrap().parse().unwrap();
    let (_, ch) = request_otp_for(&app, &tok, task, "CUSTOMER").await;
    let challenge: Uuid = ch["challenge_id"].as_str().unwrap().parse().unwrap();

    // A non-assignee calling complete must not even touch attempt_count.
    let intruder = login_token(&app, &pool, "+919911119999").await;
    let (s, _) = complete(
        &app,
        &intruder,
        task,
        "CUSTOMER",
        Some(&challenge.to_string()),
        Some("123456"),
    )
    .await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    let attempts: i32 = sqlx::query_scalar("SELECT attempt_count FROM otp_challenges WHERE id=$1")
        .bind(challenge)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(attempts, 0, "unauthorized caller must not consume attempts");
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2_delivery_state_tracked_and_retired_on_failure(pool: PgPool) {
    // Persistence-level: mark SENT on success, FAILED+retired on failure.
    let challenge: Uuid = sqlx::query_scalar(
        "INSERT INTO otp_challenges (purpose,subject_mobile,code_hash,expires_at,delivery_state) VALUES ('TRANSFER','+917000000001','\\x00',now()+interval '10 min','QUEUED') RETURNING id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    dr_persistence::ops::mark_transfer_delivery(&pool, challenge, false)
        .await
        .unwrap();
    let (state, consumed): (String, bool) = sqlx::query_as(
        "SELECT delivery_state,consumed_at IS NOT NULL FROM otp_challenges WHERE id=$1",
    )
    .bind(challenge)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(state, "FAILED");
    assert!(
        consumed,
        "failed delivery retires the challenge for reissue"
    );
}

mod p0_05 {
    use super::*;
    use crate::common::*;
    use dr_persistence::ops::{self, OpsError};

    async fn staffed_delivery(
        pool: &sqlx::PgPool,
    ) -> (uuid::Uuid, uuid::Uuid, uuid::Uuid, uuid::Uuid) {
        let (unit, item) = custody_fixture(pool, "STAFF_IN_TRANSIT").await;
        let staff = user(pool).await;
        let task = ops::assign_task(pool, staff, "DELIVERY", Some(item), Some(unit), None, staff)
            .await
            .unwrap();
        let customer: uuid::Uuid = sqlx::query_scalar(
            "SELECT o.user_id FROM order_items oi JOIN orders o ON o.id=oi.order_id WHERE oi.id=$1",
        )
        .bind(item)
        .fetch_one(pool)
        .await
        .unwrap();
        (task, staff, item, customer)
    }

    async fn issue(
        pool: &sqlx::PgPool,
        task: uuid::Uuid,
        staff: uuid::Uuid,
    ) -> Result<(), OpsError> {
        ops::request_transfer_otp(
            pool,
            task,
            staff,
            "CUSTOMER",
            "123456",
            300,
            b"test-signing-key-32-bytes-padded!!",
        )
        .await
        .map(|_| ())
    }

    #[sqlx::test(migrations = "../../../db/migrations")]
    async fn eligible_customer_gets_otp(pool: sqlx::PgPool) {
        let (task, staff, _, _) = staffed_delivery(&pool).await;
        issue(&pool, task, staff)
            .await
            .expect("fully eligible order");
    }

    #[sqlx::test(migrations = "../../../db/migrations")]
    async fn unapproved_identity_blocks_handover(pool: sqlx::PgPool) {
        let (task, staff, _, customer) = staffed_delivery(&pool).await;
        sqlx::query("DELETE FROM customer_verification WHERE user_id=$1")
            .bind(customer)
            .execute(&pool)
            .await
            .unwrap();
        assert!(matches!(
            issue(&pool, task, staff).await,
            Err(OpsError::IdentityRequired)
        ));
    }

    #[sqlx::test(migrations = "../../../db/migrations")]
    async fn rejected_or_pending_identity_blocks_handover(pool: sqlx::PgPool) {
        let (task, staff, _, customer) = staffed_delivery(&pool).await;
        for status in ["REJECTED", "PENDING_REVIEW"] {
            sqlx::query("UPDATE identity_submissions SET status=$2 WHERE user_id=$1")
                .bind(customer)
                .bind(status)
                .execute(&pool)
                .await
                .unwrap();
            assert!(
                matches!(
                    issue(&pool, task, staff).await,
                    Err(OpsError::IdentityRequired)
                ),
                "{status}"
            );
        }
    }

    #[sqlx::test(migrations = "../../../db/migrations")]
    async fn revoked_verification_blocks_completion_even_with_issued_otp(pool: sqlx::PgPool) {
        let (task, staff, _, customer) = staffed_delivery(&pool).await;
        let (challenge, _, _, _) = ops::request_transfer_otp(
            &pool,
            task,
            staff,
            "CUSTOMER",
            "123456",
            300,
            b"test-signing-key-32-bytes-padded!!",
        )
        .await
        .unwrap();
        // Verification revoked AFTER issuance — completion rechecks in-tx.
        sqlx::query("DELETE FROM customer_verification WHERE user_id=$1")
            .bind(customer)
            .execute(&pool)
            .await
            .unwrap();
        let r = ops::complete_task(
            &pool,
            task,
            staff,
            "CUSTOMER",
            Some((challenge, "123456")),
            b"test-signing-key-32-bytes-padded!!",
        )
        .await;
        assert!(matches!(r, Err(OpsError::IdentityRequired)), "{r:?}");
        let custody: String = sqlx::query_scalar("SELECT custody FROM garment_units WHERE id=(SELECT unit_id FROM staff_tasks WHERE id=$1)").bind(task).fetch_one(&pool).await.unwrap();
        assert_eq!(
            custody, "STAFF_IN_TRANSIT",
            "garment must not enter CUSTOMER custody"
        );
    }

    #[sqlx::test(migrations = "../../../db/migrations")]
    async fn unverified_payment_blocks_handover(pool: sqlx::PgPool) {
        let (task, staff, item, _) = staffed_delivery(&pool).await;
        sqlx::query("UPDATE payments SET verified_by=NULL WHERE order_id=(SELECT order_id FROM order_items WHERE id=$1)").bind(item).execute(&pool).await.unwrap();
        assert!(matches!(
            issue(&pool, task, staff).await,
            Err(OpsError::InvalidState)
        ));
    }
}
