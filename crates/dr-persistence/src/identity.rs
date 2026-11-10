use crate::crypto;
use sqlx::{PgPool, Row};
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
pub enum IdentityError {
    #[error("DATABASE_UNAVAILABLE")]
    Database(#[from] sqlx::Error),
    #[error("OTP_RATE_LIMITED")]
    RateLimited,
    #[error("OTP_INVALID")]
    OtpInvalid,
    #[error("OTP_ALREADY_CONSUMED")]
    OtpConsumed,
    #[error("REFRESH_INVALID")]
    RefreshInvalid,
    #[error("REFRESH_REUSED")]
    RefreshReused,
    #[error("USER_SUSPENDED")]
    UserSuspended,
}

const OTP_REQUEST_WINDOW_SECS: i64 = 300;
const OTP_REQUEST_LIMIT: i64 = 5;
const OTP_TTL_SECS: i64 = 300;
const SESSION_TTL_SECS: i64 = 30 * 24 * 3600;

pub struct Challenge {
    pub id: Uuid,
    pub expires_at: chrono::DateTime<chrono::Utc>,
}

/// Rate limiting is database-authoritative: recent challenge count per mobile.
pub async fn request_otp(
    pool: &PgPool,
    mobile: &str,
    code: &str,
) -> Result<Challenge, IdentityError> {
    // Serialize per-mobile so concurrent requests cannot all pass the count
    // check before any of them inserts (flooding bypass).
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind(format!("otp-request:{mobile}"))
        .execute(&mut *tx)
        .await?;
    let recent: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM otp_challenges WHERE subject_mobile=$1 AND purpose='LOGIN' AND created_at>now()-make_interval(secs=>$2)",
    )
    .bind(mobile)
    .bind(OTP_REQUEST_WINDOW_SECS)
    .fetch_one(&mut *tx)
    .await?;
    if recent >= OTP_REQUEST_LIMIT {
        return Err(IdentityError::RateLimited);
    }
    let code_hash = crypto::sha256(code.as_bytes());
    let row = sqlx::query(
        "INSERT INTO otp_challenges (purpose,subject_mobile,code_hash,expires_at) VALUES ('LOGIN',$1,$2,now()+make_interval(secs=>$3)) RETURNING id,expires_at",
    )
    .bind(mobile)
    .bind(&code_hash[..])
    .bind(OTP_TTL_SECS)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Challenge {
        id: row.get("id"),
        expires_at: row.get("expires_at"),
    })
}

/// Atomic attempt increment plus consume. Two concurrent verifications with the
/// correct code produce exactly one consumed challenge.
pub async fn verify_otp(
    pool: &PgPool,
    challenge_id: Uuid,
    code: &str,
) -> Result<(), IdentityError> {
    // Each guess is ONE autocommitted statement: the attempt increment is
    // durable even when the code is wrong (a rolled-back tx would reset it),
    // and the cap lives in the WHERE so concurrent guessers can never exceed
    // max_attempts in total.
    let attempted = sqlx::query(
        "UPDATE otp_challenges SET attempt_count=attempt_count+1 WHERE id=$1 AND consumed_at IS NULL AND expires_at>now() AND attempt_count<max_attempts RETURNING code_hash",
    )
    .bind(challenge_id)
    .fetch_optional(pool)
    .await?;
    let Some(row) = attempted else {
        return Err(IdentityError::OtpInvalid);
    };
    let stored: Vec<u8> = row.get("code_hash");
    let given = crypto::sha256(code.as_bytes());
    if !crypto::ct_eq(&stored, &given) {
        return Err(IdentityError::OtpInvalid);
    }
    let consumed = sqlx::query(
        "UPDATE otp_challenges SET consumed_at=now() WHERE id=$1 AND consumed_at IS NULL AND expires_at>now()",
    )
    .bind(challenge_id)
    .execute(pool)
    .await?
    .rows_affected();
    match consumed {
        1 => Ok(()),
        _ => Err(IdentityError::OtpConsumed),
    }
}

pub async fn upsert_user(pool: &PgPool, mobile: &str) -> Result<(Uuid, bool), IdentityError> {
    let row = sqlx::query(
        "INSERT INTO users (mobile) VALUES ($1) ON CONFLICT (mobile) DO UPDATE SET mobile=EXCLUDED.mobile RETURNING id,status,is_admin",
    )
    .bind(mobile)
    .fetch_one(pool)
    .await?;
    if row.get::<String, _>("status") != "ACTIVE" {
        return Err(IdentityError::UserSuspended);
    }
    Ok((row.get("id"), row.get("is_admin")))
}

pub async fn admin_pin_hash(signing_key: &[u8], pin: &str) -> Vec<u8> {
    crypto::hmac_sha256(signing_key, format!("admin-pin:{pin}").as_bytes()).to_vec()
}

pub struct Session {
    pub user_id: Uuid,
    pub refresh_token: String,
}

pub async fn create_session(
    pool: &PgPool,
    user_id: Uuid,
    family: Option<(Uuid, i32)>,
) -> Result<Session, IdentityError> {
    let token = crypto::random_token();
    let (family_id, generation) = family.unwrap_or((Uuid::new_v4(), 0));
    sqlx::query(
        "INSERT INTO sessions (user_id,family_id,refresh_hash,generation,expires_at) VALUES ($1,$2,$3,$4,now()+make_interval(secs=>$5))",
    )
    .bind(user_id)
    .bind(family_id)
    .bind(&crypto::sha256(token.as_bytes())[..])
    .bind(generation)
    .bind(SESSION_TTL_SECS)
    .execute(pool)
    .await?;
    Ok(Session {
        user_id,
        refresh_token: token,
    })
}

/// Rotating refresh. A presented token whose session was already rotated or
/// revoked is reuse: the whole family is revoked in the same transaction.
pub async fn rotate_refresh(pool: &PgPool, token: &str) -> Result<Session, IdentityError> {
    let mut tx = pool.begin().await?;
    let row = sqlx::query(
        "SELECT id,user_id,family_id,generation,expires_at,rotated_to,revoked_at FROM sessions WHERE refresh_hash=$1 FOR UPDATE",
    )
    .bind(&crypto::sha256(token.as_bytes())[..])
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        return Err(IdentityError::RefreshInvalid);
    };
    if row.get::<Option<Uuid>, _>("rotated_to").is_some()
        || row
            .get::<Option<chrono::DateTime<chrono::Utc>>, _>("revoked_at")
            .is_some()
    {
        sqlx::query("UPDATE sessions SET revoked_at=now(),revoke_reason='REUSE' WHERE family_id=$1 AND revoked_at IS NULL")
            .bind(row.get::<Uuid, _>("family_id"))
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        return Err(IdentityError::RefreshReused);
    }
    if row.get::<chrono::DateTime<chrono::Utc>, _>("expires_at") <= chrono::Utc::now() {
        return Err(IdentityError::RefreshInvalid);
    }
    let user_id: Uuid = row.get("user_id");
    let family_id: Uuid = row.get("family_id");
    let generation: i32 = row.get("generation");
    // Suspended/disabled accounts cannot extend a session: kill the family.
    let active: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users WHERE id=$1 AND status='ACTIVE')")
            .bind(user_id)
            .fetch_one(&mut *tx)
            .await?;
    if !active {
        sqlx::query("UPDATE sessions SET revoked_at=now(),revoke_reason='SUSPENDED' WHERE family_id=$1 AND revoked_at IS NULL")
            .bind(family_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        return Err(IdentityError::RefreshInvalid);
    }
    let new_token = crypto::random_token();
    let new_id: Uuid = sqlx::query_scalar(
        "INSERT INTO sessions (user_id,family_id,refresh_hash,generation,expires_at) VALUES ($1,$2,$3,$4,now()+make_interval(secs=>$5)) RETURNING id",
    )
    .bind(user_id)
    .bind(family_id)
    .bind(&crypto::sha256(new_token.as_bytes())[..])
    .bind(generation + 1)
    .bind(SESSION_TTL_SECS)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE sessions SET rotated_to=$2,revoked_at=now(),revoke_reason='ROTATED' WHERE id=$1",
    )
    .bind(row.get::<Uuid, _>("id"))
    .bind(new_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Session {
        user_id,
        refresh_token: new_token,
    })
}

/// Revoke the refresh session matching this token (logout). Returns true
/// when a live session was revoked.
pub async fn revoke_refresh(pool: &PgPool, refresh_token: &str) -> Result<bool, sqlx::Error> {
    let n = sqlx::query(
        "UPDATE sessions SET revoked_at=now() WHERE refresh_hash=$1 AND revoked_at IS NULL",
    )
    .bind(&crate::crypto::sha256(refresh_token.as_bytes())[..])
    .execute(pool)
    .await?
    .rows_affected();
    Ok(n > 0)
}

pub const ADMIN_PIN_MAX_ATTEMPTS: i32 = 5;
const ADMIN_PIN_USER_WINDOW_SECS: i64 = 900;
const ADMIN_PIN_USER_MAX_FAILURES: i64 = 10;

#[derive(Debug, PartialEq, Eq)]
pub enum FactorGate {
    /// Attempt recorded durably; caller may now compare the PIN.
    Proceed,
    /// Challenge exhausted/consumed or user temporarily locked out.
    Locked,
}

/// Records one PIN attempt BEFORE the comparison, autocommitted so a wrong
/// PIN can never roll its own increment back. Enforces: per-challenge cap,
/// one-time consumption, and a per-user rolling lockout across challenges.
pub async fn admin_factor_begin_attempt(
    pool: &PgPool,
    user: Uuid,
    challenge: Uuid,
) -> Result<FactorGate, IdentityError> {
    let recent: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(attempt_count),0)::bigint FROM admin_factor_attempts WHERE user_id=$1 AND consumed_at IS NULL AND last_attempt_at>now()-make_interval(secs=>$2)",
    )
    .bind(user)
    .bind(ADMIN_PIN_USER_WINDOW_SECS)
    .fetch_one(pool)
    .await?;
    if recent >= ADMIN_PIN_USER_MAX_FAILURES {
        return Ok(FactorGate::Locked);
    }
    let row = sqlx::query(
        "INSERT INTO admin_factor_attempts (challenge_id,user_id,attempt_count) VALUES ($1,$2,1)
         ON CONFLICT (challenge_id) DO UPDATE SET attempt_count=admin_factor_attempts.attempt_count+1,last_attempt_at=now()
         WHERE admin_factor_attempts.consumed_at IS NULL AND admin_factor_attempts.attempt_count<$3 AND admin_factor_attempts.user_id=$2
         RETURNING attempt_count",
    )
    .bind(challenge)
    .bind(user)
    .bind(ADMIN_PIN_MAX_ATTEMPTS)
    .fetch_optional(pool)
    .await?;
    Ok(if row.is_some() {
        FactorGate::Proceed
    } else {
        FactorGate::Locked
    })
}

/// Atomically consumes the factor challenge after a correct PIN. Exactly one
/// concurrent caller wins; replays get false and must not receive a session.
pub async fn admin_factor_consume(pool: &PgPool, challenge: Uuid) -> Result<bool, IdentityError> {
    let n = sqlx::query(
        "UPDATE admin_factor_attempts SET consumed_at=now() WHERE challenge_id=$1 AND consumed_at IS NULL",
    )
    .bind(challenge)
    .execute(pool)
    .await?
    .rows_affected();
    Ok(n == 1)
}
