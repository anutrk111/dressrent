use sqlx::{PgPool, Row};
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
pub enum OpsError {
    #[error("DATABASE_UNAVAILABLE")]
    Database(#[from] sqlx::Error),
    #[error("NOT_FOUND")]
    NotFound,
    #[error("FORBIDDEN")]
    Forbidden,
    #[error("INVALID_STATE")]
    InvalidState,
    #[error("INVALID_TRANSITION")]
    InvalidTransition,
    #[error("CUSTOMER_IDENTITY_REQUIRED")]
    IdentityRequired,
    #[error("OTP_REQUIRED")]
    OtpRequired,
    #[error("OTP_INVALID")]
    OtpInvalid,
    #[error("OTP_LOCKED")]
    OtpLocked,
    #[error("OTP_MANIFEST_MISMATCH")]
    OtpManifest,
}

/// Allowed custody transitions keyed by task kind (docs/03 ops workflows).
fn allowed_transition(kind: &str, from: &str, to: &str) -> bool {
    matches!(
        (kind, from, to),
        ("COLLECTION", "OWNER", "STAFF_IN_TRANSIT")
            | ("COLLECTION", "STAFF_IN_TRANSIT", "COMPANY")
            | ("CLEANING", "COMPANY", "CLEANER")
            | ("CLEANING", "CLEANER", "COMPANY")
            | ("DELIVERY", "COMPANY", "STAFF_IN_TRANSIT")
            | ("DELIVERY", "STAFF_IN_TRANSIT", "CUSTOMER")
            | ("PICKUP", "CUSTOMER", "STAFF_IN_TRANSIT")
            | ("PICKUP", "STAFF_IN_TRANSIT", "COMPANY")
            | ("COLLECTION", "COMPANY", "OWNER")
    )
}

/// Readiness updates bound to custody transitions (BR-33/34).
fn readiness_for(to: &str) -> Option<&'static str> {
    match to {
        "CLEANER" => Some("CLEANING"),
        "CUSTOMER" => Some("IN_USE"),
        "COMPANY" => Some("INSPECTION"),
        "OWNER" => Some("AWAITING_COLLECTION"),
        _ => None,
    }
}

pub async fn assign_task(
    pool: &PgPool,
    creator: Uuid,
    kind: &str,
    order_item: Option<Uuid>,
    unit: Option<Uuid>,
    visit: Option<Uuid>,
    assignee: Uuid,
) -> Result<Uuid, OpsError> {
    sqlx::query_scalar(
        "INSERT INTO staff_tasks (kind,order_item_id,unit_id,visit_id,assigned_to,created_by) VALUES ($1,$2,$3,$4,$5,$6) RETURNING id",
    )
    .bind(kind)
    .bind(order_item)
    .bind(unit)
    .bind(visit)
    .bind(assignee)
    .bind(creator)
    .fetch_one(pool)
    .await
    .map_err(OpsError::Database)
}

/// Delivery gate (P0-05): a garment may enter CUSTOMER custody only for a
/// CONFIRMED item whose order has a server-verified CAPTURED payment and
/// whose customer holds an approved identity verification. Rechecked inside
/// the handover transaction, with the order row locked.
async fn assert_customer_handover_eligible(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    item: Option<Uuid>,
) -> Result<(), OpsError> {
    let item = item.ok_or(OpsError::IdentityRequired)?;
    let row = sqlx::query(
        "SELECT oi.state,o.user_id,o.checkout_session_id FROM order_items oi JOIN orders o ON o.id=oi.order_id WHERE oi.id=$1 FOR UPDATE OF o",
    )
    .bind(item)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or(OpsError::NotFound)?;
    if row.get::<String, _>("state") != "CONFIRMED" {
        return Err(OpsError::InvalidState);
    }
    let captured: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM payments WHERE checkout_session_id=$1 AND state='CAPTURED' AND verified_by IN ('EVENT','RECONCILIATION'))",
    )
    .bind(row.get::<Uuid, _>("checkout_session_id"))
    .fetch_one(&mut **tx)
    .await?;
    if !captured {
        return Err(OpsError::InvalidState);
    }
    let verified: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM customer_verification cv JOIN identity_submissions s ON s.id=cv.approved_submission_id WHERE cv.user_id=$1 AND s.status='APPROVED')",
    )
    .bind(row.get::<Uuid, _>("user_id"))
    .fetch_one(&mut **tx)
    .await?;
    if !verified {
        return Err(OpsError::IdentityRequired);
    }
    Ok(())
}

/// Complete a task with a custody move: validates the transition, writes the
/// append-only custody event, updates the unit, and closes the task — one
/// transaction (AT-24/25/26).
pub async fn complete_task(
    pool: &PgPool,
    task: Uuid,
    actor: Uuid,
    to_custody: &str,
    otp: Option<(Uuid, &str)>,
    signing_key: &[u8],
) -> Result<(), OpsError> {
    // Claim the OTP attempt first so abuse survives a rolled-back custody
    // tx; consume happens inside the tx below.
    if let Some((challenge, code)) = otp {
        claim_transfer_otp_attempt(pool, challenge, task, actor, code, signing_key).await?;
    }
    let mut tx = pool.begin().await?;
    let row = sqlx::query(
        "SELECT kind,unit_id,assigned_to,state,order_item_id FROM staff_tasks WHERE id=$1 FOR UPDATE",
    )
    .bind(task)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(OpsError::NotFound)?;
    if row.get::<String, _>("state") != "OPEN" && row.get::<String, _>("state") != "IN_PROGRESS" {
        return Err(OpsError::InvalidState);
    }
    if row.get::<Option<Uuid>, _>("assigned_to") != Some(actor) {
        return Err(OpsError::Forbidden);
    }
    let kind: String = row.get("kind");
    let unit: Uuid = row
        .get::<Option<Uuid>, _>("unit_id")
        .ok_or(OpsError::InvalidState)?;
    let current: String =
        sqlx::query_scalar("SELECT custody FROM garment_units WHERE id=$1 FOR UPDATE")
            .bind(unit)
            .fetch_one(&mut *tx)
            .await?;
    if !allowed_transition(&kind, &current, to_custody) {
        return Err(OpsError::InvalidTransition);
    }
    if to_custody == "CUSTOMER" {
        assert_customer_handover_eligible(&mut tx, row.get::<Option<Uuid>, _>("order_item_id"))
            .await?;
    }
    // Counterparty handovers cannot complete without a verified, manifest-
    // bound transfer OTP (docs/06: OTP confirms only that exact transfer).
    if requires_otp(to_custody) {
        let (challenge, _code) = otp.ok_or(OpsError::OtpRequired)?;
        // Attempt was claimed before this tx (see above); the consume here
        // binds it to the exact manifest being written.
        let manifest = manifest_hash(
            task,
            unit,
            &current,
            to_custody,
            row.get::<Option<Uuid>, _>("order_item_id"),
        );
        consume_transfer_otp(&mut tx, challenge, task, &manifest).await?;
    }
    sqlx::query(
        "INSERT INTO custody_events (unit_id,from_custody,to_custody,task_id,actor_id) VALUES ($1,$2,$3,$4,$5)",
    )
    .bind(unit)
    .bind(&current)
    .bind(to_custody)
    .bind(task)
    .bind(actor)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE garment_units SET custody=$2 WHERE id=$1")
        .bind(unit)
        .bind(to_custody)
        .execute(&mut *tx)
        .await?;
    if let Some(readiness) = readiness_for(to_custody) {
        // Cleaning return goes READY via the cleaning-job path; custody→COMPANY
        // after pickup goes INSPECTION.
        sqlx::query("UPDATE garment_units SET readiness=$2 WHERE id=$1")
            .bind(unit)
            .bind(readiness)
            .execute(&mut *tx)
            .await?;
    }
    // Delivered → item state DELIVERED; pickup arrive → RETURNED.
    if let Some(item) = row.get::<Option<Uuid>, _>("order_item_id") {
        if to_custody == "CUSTOMER" {
            sqlx::query("UPDATE order_items SET state='DELIVERED' WHERE id=$1")
                .bind(item)
                .execute(&mut *tx)
                .await?;
        }
        if kind == "PICKUP" && to_custody == "COMPANY" {
            sqlx::query("UPDATE order_items SET state='RETURNED' WHERE id=$1")
                .bind(item)
                .execute(&mut *tx)
                .await?;
        }
    }
    sqlx::query("UPDATE staff_tasks SET state='COMPLETED',completed_at=now() WHERE id=$1")
        .bind(task)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// Dispatch a cleaning job: units move COMPANY→CLEANER (BR-33).
pub async fn dispatch_cleaning(
    pool: &PgPool,
    creator: Uuid,
    cleaner: &str,
    units: &[Uuid],
) -> Result<Uuid, OpsError> {
    let mut tx = pool.begin().await?;
    let job: Uuid = sqlx::query_scalar(
        "INSERT INTO cleaning_jobs (cleaner_name,dispatched_at) VALUES ($1,now()) RETURNING id",
    )
    .bind(cleaner)
    .fetch_one(&mut *tx)
    .await?;
    for unit in units {
        let current: String =
            sqlx::query_scalar("SELECT custody FROM garment_units WHERE id=$1 FOR UPDATE")
                .bind(unit)
                .fetch_one(&mut *tx)
                .await?;
        if current != "COMPANY" {
            return Err(OpsError::InvalidTransition);
        }
        sqlx::query("INSERT INTO cleaning_job_items (job_id,unit_id) VALUES ($1,$2)")
            .bind(job)
            .bind(unit)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "INSERT INTO custody_events (unit_id,from_custody,to_custody,actor_id,note) VALUES ($1,'COMPANY','CLEANER',$2,$3)",
        )
        .bind(unit)
        .bind(creator)
        .bind(format!("job:{job}"))
        .execute(&mut *tx)
        .await?;
        sqlx::query("UPDATE garment_units SET custody='CLEANER',readiness='CLEANING' WHERE id=$1")
            .bind(unit)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(job)
}

/// Cleaning return: units back to COMPANY, readiness READY (BR-33).
pub async fn return_cleaning(pool: &PgPool, job: Uuid, actor: Uuid) -> Result<(), OpsError> {
    let mut tx = pool.begin().await?;
    let units: Vec<Uuid> =
        sqlx::query_scalar("SELECT unit_id FROM cleaning_job_items WHERE job_id=$1 FOR UPDATE")
            .bind(job)
            .fetch_all(&mut *tx)
            .await?;
    if units.is_empty() {
        return Err(OpsError::NotFound);
    }
    for unit in &units {
        sqlx::query(
            "INSERT INTO custody_events (unit_id,from_custody,to_custody,actor_id,note) VALUES ($1,'CLEANER','COMPANY',$2,$3)",
        )
        .bind(unit)
        .bind(actor)
        .bind(format!("job:{job}:return"))
        .execute(&mut *tx)
        .await?;
        sqlx::query("UPDATE garment_units SET custody='COMPANY',readiness='READY' WHERE id=$1")
            .bind(unit)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("UPDATE cleaning_jobs SET state='RETURNED',returned_at=now() WHERE id=$1")
        .bind(job)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// Custody timeline for a unit (audit view).
pub async fn custody_chain(
    pool: &PgPool,
    unit: Uuid,
) -> Result<Vec<(String, String, Uuid)>, OpsError> {
    sqlx::query(
        "SELECT from_custody,to_custody,actor_id FROM custody_events WHERE unit_id=$1 ORDER BY created_at",
    )
    .bind(unit)
    .fetch_all(pool)
    .await
    .map(|rows| {
        rows.iter()
            .map(|r| {
                (
                    r.get::<String, _>("from_custody"),
                    r.get::<String, _>("to_custody"),
                    r.get::<Uuid, _>("actor_id"),
                )
            })
            .collect()
    })
    .map_err(OpsError::Database)
}

/// Transitions to a business counterparty need recipient OTP (docs/06:
/// "OTP confirms only that exact transfer"). Internal legs do not.
fn requires_otp(to_custody: &str) -> bool {
    matches!(to_custody, "CUSTOMER" | "OWNER")
}

/// Keyed OTP hash — an unsalted sha256 of a 6-digit code is trivially
/// brute-forceable if the table leaks; HMAC under the token signing key.
fn otp_code_hash(signing_key: &[u8], code: &str) -> Vec<u8> {
    crate::crypto::hmac_sha256(signing_key, format!("transfer-otp:{code}").as_bytes()).to_vec()
}

/// Canonical manifest the OTP binds to (docs/06 grouped-transfer rule).
fn manifest_hash(task: Uuid, unit: Uuid, from: &str, to: &str, item: Option<Uuid>) -> Vec<u8> {
    crate::crypto::sha256(
        format!(
            "transfer:v1|{task}|{unit}|{from}|{to}|{}",
            item.map(|i| i.to_string()).unwrap_or_default()
        )
        .as_bytes(),
    )
    .to_vec()
}

/// Resolve the OTP recipient: the counterparty receiving/handing over, not
/// the staff member. DELIVERY/PICKUP → order customer; COLLECTION → owner.
async fn recipient_mobile(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    kind: &str,
    unit: Uuid,
    item: Option<Uuid>,
) -> Result<String, OpsError> {
    let mobile: Option<String> = match kind {
        "DELIVERY" | "PICKUP" => {
            sqlx::query_scalar(
                "SELECT u.mobile FROM order_items i JOIN orders o ON o.id=i.order_id JOIN users u ON u.id=o.user_id WHERE i.id=$1",
            )
            .bind(item.ok_or(OpsError::InvalidState)?)
            .fetch_optional(&mut **tx)
            .await?
        }
        "COLLECTION" => {
            sqlx::query_scalar(
                "SELECT u.mobile FROM garment_units g JOIN variants v ON v.id=g.variant_id JOIN listings l ON l.id=v.listing_id JOIN partner_profiles p ON p.id=l.partner_profile_id JOIN users u ON u.id=p.owner_user_id WHERE g.id=$1",
            )
            .bind(unit)
            .fetch_optional(&mut **tx)
            .await?
        }
        _ => None,
    };
    mobile.ok_or(OpsError::NotFound)
}

/// Issue a manifest-bound transfer OTP to the counterparty. Idempotent: a
/// repeat request for the same task+manifest returns the live challenge.
pub async fn request_transfer_otp(
    pool: &PgPool,
    task: Uuid,
    actor: Uuid,
    to_custody: &str,
    code: &str,
    ttl_secs: i32,
    signing_key: &[u8],
) -> Result<(Uuid, chrono::DateTime<chrono::Utc>, bool, String), OpsError> {
    let mut tx = pool.begin().await?;
    let row = sqlx::query(
        "SELECT kind,unit_id,assigned_to,state,order_item_id FROM staff_tasks WHERE id=$1 FOR UPDATE",
    )
    .bind(task)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(OpsError::NotFound)?;
    if row.get::<Option<Uuid>, _>("assigned_to") != Some(actor) {
        return Err(OpsError::Forbidden);
    }
    if !matches!(
        row.get::<String, _>("state").as_str(),
        "OPEN" | "IN_PROGRESS"
    ) {
        return Err(OpsError::InvalidState);
    }
    let kind: String = row.get("kind");
    let unit: Uuid = row
        .get::<Option<Uuid>, _>("unit_id")
        .ok_or(OpsError::InvalidState)?;
    let from: String = sqlx::query_scalar("SELECT custody FROM garment_units WHERE id=$1")
        .bind(unit)
        .fetch_one(&mut *tx)
        .await?;
    if !allowed_transition(&kind, &from, to_custody) || !requires_otp(to_custody) {
        return Err(OpsError::InvalidTransition);
    }
    let item: Option<Uuid> = row.get("order_item_id");
    if to_custody == "CUSTOMER" {
        assert_customer_handover_eligible(&mut tx, item).await?;
    }
    let manifest = manifest_hash(task, unit, &from, to_custody, item);
    let mobile = recipient_mobile(&mut tx, &kind, unit, item).await?;
    // Retire live challenges that can never verify again (expired or
    // attempt-locked) — a safe reissue needs the unique slot freed.
    sqlx::query(
        "UPDATE otp_challenges SET consumed_at=now() WHERE purpose='TRANSFER' AND transfer_id=$1 AND consumed_at IS NULL AND (expires_at<=now() OR attempt_count>=max_attempts)",
    )
    .bind(task)
    .execute(&mut *tx)
    .await?;
    // Resend cap: total challenges per task stays small under reissue.
    let issued: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM otp_challenges WHERE purpose='TRANSFER' AND transfer_id=$1",
    )
    .bind(task)
    .fetch_one(&mut *tx)
    .await?;
    if issued >= 3 {
        return Err(OpsError::OtpLocked);
    }
    // created = this insert actually landed a row (not code-hash inference).
    let created_row = sqlx::query(
        "INSERT INTO otp_challenges (purpose,subject_mobile,transfer_id,manifest_hash,code_hash,expires_at,delivery_state,resend_no) \
         VALUES ('TRANSFER',$1,$2,$3,$4,now()+make_interval(secs=>$5),'QUEUED',$6) ON CONFLICT DO NOTHING RETURNING id,expires_at",
    )
    .bind(&mobile)
    .bind(task)
    .bind(&manifest)
    .bind(otp_code_hash(signing_key, code))
    .bind(ttl_secs)
    .bind(issued as i32)
    .fetch_optional(&mut *tx)
    .await?;
    let (challenge, expires, created) = match created_row {
        Some(r) => (r.get("id"), r.get("expires_at"), true),
        None => {
            let r = sqlx::query(
                "SELECT id,expires_at FROM otp_challenges WHERE purpose='TRANSFER' AND transfer_id=$1 AND manifest_hash=$2 AND consumed_at IS NULL",
            )
            .bind(task)
            .bind(&manifest)
            .fetch_one(&mut *tx)
            .await?;
            (r.get("id"), r.get("expires_at"), false)
        }
    };
    tx.commit().await?;
    Ok((challenge, expires, created, mobile))
}

/// Phase 1 (own commit): claim one attempt and check the code. Must be a
/// separate transaction — counting attempts inside the failing custody tx
/// would roll the audit back (abuse would never accumulate).
async fn claim_transfer_otp_attempt(
    pool: &PgPool,
    challenge: Uuid,
    task: Uuid,
    actor: Uuid,
    code: &str,
    signing_key: &[u8],
) -> Result<(), OpsError> {
    // Authorization first: an actor not assigned to the task must not burn
    // attempts or otherwise touch challenge state. Sequential auto-committed
    // calls are fine — the auth check is a guard, not part of the write.
    let assigned: Option<Option<Uuid>> =
        sqlx::query_scalar("SELECT assigned_to FROM staff_tasks WHERE id=$1")
            .bind(task)
            .fetch_optional(pool)
            .await?;
    match assigned {
        Some(Some(a)) if a == actor => {}
        Some(_) => return Err(OpsError::Forbidden),
        None => return Err(OpsError::NotFound),
    }
    // Auto-committed: the failed attempt must persist even though the
    // verification below fails — this is the abuse audit trail.
    let attempted = sqlx::query(
        "UPDATE otp_challenges SET attempt_count=attempt_count+1 WHERE id=$1 AND purpose='TRANSFER' AND transfer_id=$2 AND consumed_at IS NULL AND expires_at>now() RETURNING code_hash,attempt_count,max_attempts",
    )
    .bind(challenge)
    .bind(task)
    .fetch_optional(pool)
    .await?;
    let Some(row) = attempted else {
        return Err(OpsError::OtpInvalid); // consumed, expired, or unknown task
    };
    if row.get::<i32, _>("attempt_count") > row.get::<i32, _>("max_attempts") {
        return Err(OpsError::OtpLocked);
    }
    if row.get::<Vec<u8>, _>("code_hash") != otp_code_hash(signing_key, code) {
        return Err(OpsError::OtpInvalid);
    }
    Ok(())
}

/// Mark the delivery outcome of a transfer challenge. A failed send retires
/// the challenge so the next request reissues — the recipient can never be
/// permanently stuck with a code that never arrived.
pub async fn mark_transfer_delivery(
    pool: &PgPool,
    challenge: Uuid,
    delivered: bool,
) -> Result<(), OpsError> {
    if delivered {
        sqlx::query("UPDATE otp_challenges SET delivery_state='SENT' WHERE id=$1")
            .bind(challenge)
            .execute(pool)
            .await?;
    } else {
        sqlx::query(
            "UPDATE otp_challenges SET delivery_state='FAILED',consumed_at=now() WHERE id=$1 AND consumed_at IS NULL",
        )
        .bind(challenge)
        .execute(pool)
        .await?;
    }
    Ok(())
}

/// Phase 2 (inside the custody tx): re-check the challenge against the
/// CURRENT manifest and consume it atomically with the custody write, so a
/// concurrent completion or a changed manifest can never slip through.
async fn consume_transfer_otp(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    challenge: Uuid,
    task: Uuid,
    manifest: &[u8],
) -> Result<(), OpsError> {
    let row = sqlx::query(
        "UPDATE otp_challenges SET consumed_at=now() WHERE id=$1 AND purpose='TRANSFER' AND transfer_id=$2 AND manifest_hash=$3 AND consumed_at IS NULL AND expires_at>now() RETURNING id",
    )
    .bind(challenge)
    .bind(task)
    .bind(manifest)
    .fetch_optional(&mut **tx)
    .await?;
    match row {
        Some(_) => Ok(()),
        None => {
            // Distinguish manifest mismatch from consumed/expired for the audit.
            let bound: Option<Vec<u8>> = sqlx::query_scalar(
                "SELECT manifest_hash FROM otp_challenges WHERE id=$1 AND purpose='TRANSFER'",
            )
            .bind(challenge)
            .fetch_optional(&mut **tx)
            .await?;
            match bound {
                Some(m) if m != manifest => Err(OpsError::OtpManifest),
                _ => Err(OpsError::OtpInvalid),
            }
        }
    }
}
