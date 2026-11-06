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

/// Complete a task with a custody move: validates the transition, writes the
/// append-only custody event, updates the unit, and closes the task — one
/// transaction (AT-24/25/26).
pub async fn complete_task(
    pool: &PgPool,
    task: Uuid,
    actor: Uuid,
    to_custody: &str,
) -> Result<(), OpsError> {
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
