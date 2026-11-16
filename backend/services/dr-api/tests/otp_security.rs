#![cfg(feature = "db-tests")]
//! P0-02: OTP brute-force protection — failed attempts are durable.
mod common;
use dr_persistence::identity::{self, IdentityError};
use sqlx::PgPool;

const MOBILE: &str = "+917700000001";

#[sqlx::test(migrations = "../../../db/migrations")]
async fn failed_attempts_are_durable_and_lock_after_max(pool: PgPool) {
    let ch = identity::request_otp(&pool, MOBILE, "123456")
        .await
        .unwrap();
    for _ in 0..5 {
        let e = identity::verify_otp(&pool, ch.id, "000000")
            .await
            .unwrap_err();
        assert!(matches!(e, IdentityError::OtpInvalid));
    }
    let n: i32 = sqlx::query_scalar("SELECT attempt_count FROM otp_challenges WHERE id=$1")
        .bind(ch.id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(n, 5, "failed attempts must persist (not roll back)");
    // Correct code AFTER the cap is still refused — brute-force exhausted.
    let e = identity::verify_otp(&pool, ch.id, "123456")
        .await
        .unwrap_err();
    assert!(matches!(e, IdentityError::OtpInvalid), "{e:?}");
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn concurrent_guesses_cannot_exceed_cap(pool: PgPool) {
    let ch = identity::request_otp(&pool, MOBILE, "123456")
        .await
        .unwrap();
    let mut set = tokio::task::JoinSet::new();
    for i in 0..20 {
        let p = pool.clone();
        set.spawn(async move { identity::verify_otp(&p, ch.id, &format!("{i:06}")).await });
    }
    while set.join_next().await.is_some() {}
    let n: i32 = sqlx::query_scalar("SELECT attempt_count FROM otp_challenges WHERE id=$1")
        .bind(ch.id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(
        n <= 5,
        "20 concurrent guesses consumed {n} attempts (max 5)"
    );
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn correct_code_consumes_once_and_replay_fails(pool: PgPool) {
    let ch = identity::request_otp(&pool, MOBILE, "123456")
        .await
        .unwrap();
    assert!(identity::verify_otp(&pool, ch.id, "123456").await.is_ok());
    let e = identity::verify_otp(&pool, ch.id, "123456")
        .await
        .unwrap_err();
    assert!(matches!(e, IdentityError::OtpInvalid), "{e:?}");
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn concurrent_correct_code_yields_single_success(pool: PgPool) {
    let ch = identity::request_otp(&pool, MOBILE, "123456")
        .await
        .unwrap();
    let mut set = tokio::task::JoinSet::new();
    for _ in 0..8 {
        let p = pool.clone();
        set.spawn(async move { identity::verify_otp(&p, ch.id, "123456").await.is_ok() });
    }
    let mut ok = 0;
    while let Some(r) = set.join_next().await {
        if r.unwrap() {
            ok += 1;
        }
    }
    assert_eq!(ok, 1, "exactly one concurrent verification may succeed");
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn expired_challenge_rejected(pool: PgPool) {
    let ch = identity::request_otp(&pool, MOBILE, "123456")
        .await
        .unwrap();
    sqlx::query("UPDATE otp_challenges SET expires_at=now()-interval '1 second' WHERE id=$1")
        .bind(ch.id)
        .execute(&pool)
        .await
        .unwrap();
    let e = identity::verify_otp(&pool, ch.id, "123456")
        .await
        .unwrap_err();
    assert!(matches!(e, IdentityError::OtpInvalid), "{e:?}");
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn request_flooding_is_rate_limited_even_concurrently(pool: PgPool) {
    let mut set = tokio::task::JoinSet::new();
    for _ in 0..30 {
        let p = pool.clone();
        set.spawn(async move { identity::request_otp(&p, MOBILE, "123456").await.is_ok() });
    }
    let mut ok = 0;
    while let Some(r) = set.join_next().await {
        if r.unwrap() {
            ok += 1;
        }
    }
    let total: i64 =
        sqlx::query_scalar("SELECT count(*) FROM otp_challenges WHERE subject_mobile=$1")
            .bind(MOBILE)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(ok as i64, total);
    assert!(total <= 5, "flood created {total} challenges");
}
