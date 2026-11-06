use sqlx::{PgPool, Postgres, Row, Transaction};
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
pub enum AvailabilityError {
    #[error("DATABASE_UNAVAILABLE")]
    Database(#[from] sqlx::Error),
    #[error("UNIT_UNAVAILABLE")]
    UnitConflict,
    #[error("CAPACITY_EXCEEDED")]
    CapacityExceeded,
    #[error("NOT_FOUND")]
    NotFound,
    #[error("FORBIDDEN")]
    Forbidden,
    #[error("EXCEPTION_RECORDED")]
    BlockException,
}

/// Lazy expiry inside a transaction: marks stale HELD occupancy/capacity as
/// EXPIRED and frees their slot counters. Called before every reservation.
pub async fn expire_stale(tx: &mut Transaction<'_, Postgres>) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE capacity_reservations SET state='EXPIRED' WHERE state='HELD' AND expires_at<=now()",
    )
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "UPDATE unit_occupancy SET state='EXPIRED' WHERE state='HELD' AND expires_at<=now()",
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Atomic hold (docs/10 9.1): lock slots ascending, insert HELD occupancy per
/// unit (exclusion constraint protects), conditional capacity increment.
pub async fn hold_resources(
    pool: &PgPool,
    units: &[Uuid],
    slots: &[(Uuid, String)], // (slot_id, visit_key)
    occupied: &str,           // tstzrange literal, e.g. '[2026-11-10,2026-11-12)'
    rental: &str,
    holder: Uuid,
    hold_secs: i64,
) -> Result<(), AvailabilityError> {
    let mut tx = pool.begin().await?;
    expire_stale(&mut tx).await?;
    // Deterministic lock order: slot_instances ascending.
    let mut slot_ids: Vec<Uuid> = slots.iter().map(|(id, _)| *id).collect();
    slot_ids.sort();
    for slot_id in &slot_ids {
        sqlx::query("SELECT id FROM slot_instances WHERE id=$1 FOR UPDATE")
            .bind(slot_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|_| AvailabilityError::NotFound)?;
    }
    // Insert unit occupancy first (exclusion violation aborts the whole hold).
    for unit in units {
        sqlx::query(
            "INSERT INTO unit_occupancy (unit_id,occupied_range,rental_range,state,holder_type,holder_id,expires_at) VALUES ($1,$2::tstzrange,$3::tstzrange,'HELD','CHECKOUT',$4,now()+make_interval(secs=>$5))",
        )
        .bind(unit)
        .bind(occupied)
        .bind(rental)
        .bind(holder)
        .bind(hold_secs)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(db)
                if db.is_unique_violation()
                    || db.code().as_deref() == Some("23P01") =>
            {
                AvailabilityError::UnitConflict
            }
            _ => AvailabilityError::Database(e),
        })?;
    }
    // Visit-keyed capacity: join an existing reservation or create one.
    for (slot_id, visit_key) in slots {
        let existing: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM capacity_reservations WHERE slot_id=$1 AND visit_key=$2 AND state IN ('HELD','CONFIRMED')",
        )
        .bind(slot_id)
        .bind(visit_key)
        .fetch_optional(&mut *tx)
        .await?;
        if existing.is_none() {
            sqlx::query(
                "INSERT INTO capacity_reservations (slot_id,visit_key,holder_id,expires_at) VALUES ($1,$2,$3,now()+make_interval(secs=>$4))",
            )
            .bind(slot_id)
            .bind(visit_key)
            .bind(holder)
            .bind(hold_secs)
            .execute(&mut *tx)
            .await?;
            let bumped = sqlx::query(
                "UPDATE slot_instances SET reserved_count=reserved_count+1 WHERE id=$1 AND reserved_count+confirmed_count<capacity",
            )
            .bind(slot_id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
            if bumped == 0 {
                return Err(AvailabilityError::CapacityExceeded);
            }
        }
    }
    tx.commit().await?;
    Ok(())
}

/// Release all resources of one hold exactly once (docs/10 9.2).
pub async fn release_hold(pool: &PgPool, holder: Uuid) -> Result<u64, AvailabilityError> {
    let mut tx = pool.begin().await?;
    let units = sqlx::query("UPDATE unit_occupancy SET state='RELEASED' WHERE holder_id=$1 AND state='HELD' RETURNING id")
        .bind(holder)
        .execute(&mut *tx)
        .await?;
    // Free capacity only for reservations this hold owns.
    let freed = sqlx::query(
        "UPDATE capacity_reservations SET state='RELEASED' WHERE holder_id=$1 AND state='HELD' RETURNING slot_id",
    )
    .bind(holder)
    .fetch_all(&mut *tx)
    .await?;
    for row in &freed {
        sqlx::query("UPDATE slot_instances SET reserved_count=reserved_count-1 WHERE id=$1 AND reserved_count>0")
            .bind(row.get::<Uuid, _>("slot_id"))
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(units.rows_affected())
}

/// Convert a live hold to CONFIRMED (capture path, P4 reuses this).
pub async fn confirm_hold(pool: &PgPool, holder: Uuid) -> Result<(), AvailabilityError> {
    let mut tx = pool.begin().await?;
    sqlx::query("UPDATE unit_occupancy SET state='CONFIRMED' WHERE holder_id=$1 AND state='HELD' AND (expires_at IS NULL OR expires_at>now())")
        .bind(holder)
        .execute(&mut *tx)
        .await?;
    let slots = sqlx::query(
        "UPDATE capacity_reservations SET state='CONFIRMED' WHERE holder_id=$1 AND state='HELD' AND expires_at>now() RETURNING slot_id",
    )
    .bind(holder)
    .fetch_all(&mut *tx)
    .await?;
    for row in &slots {
        sqlx::query("UPDATE slot_instances SET reserved_count=reserved_count-1,confirmed_count=confirmed_count+1 WHERE id=$1")
            .bind(row.get::<Uuid, _>("slot_id"))
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// O-12 PROPOSED: a block that overlaps a confirmed booking keeps the booking
/// and records an operational exception instead of failing silently.
pub async fn create_block(
    pool: &PgPool,
    unit: Uuid,
    range: &str,
    creator: Uuid,
    reason: &str,
) -> Result<(), AvailabilityError> {
    let mut tx = pool.begin().await?;
    let confirmed: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM unit_occupancy WHERE unit_id=$1 AND occupied_range && $2::tstzrange AND state='CONFIRMED'",
    )
    .bind(unit)
    .bind(range)
    .fetch_one(&mut *tx)
    .await?;
    if confirmed > 0 {
        sqlx::query("INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,'availability.block_exception',$2,$3)")
            .bind(creator)
            .bind(unit)
            .bind(serde_json::json!({"range":range,"reason":reason,"conflicts":confirmed}))
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        return Err(AvailabilityError::BlockException);
    }
    sqlx::query(
        "INSERT INTO unit_occupancy (unit_id,kind,occupied_range,state,holder_type,holder_id) VALUES ($1,'BLOCK',$2::tstzrange,'ACTIVE_BLOCK','ADMIN',$3)",
    )
    .bind(unit)
    .bind(range)
    .bind(creator)
    .execute(&mut *tx)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db)
            if db.is_unique_violation() || db.code().as_deref() == Some("23P01") =>
        {
            AvailabilityError::UnitConflict
        }
        _ => AvailabilityError::Database(e),
    })?;
    tx.commit().await?;
    Ok(())
}

/// Eligibility (O-01/O-03 PROPOSED): unit must exist, listing commitment must
/// cover the full rental interval, no conflicting active occupancy.
pub async fn bookable(
    pool: &PgPool,
    unit: Uuid,
    rental_start: &str,
    rental_end: &str,
) -> Result<bool, AvailabilityError> {
    let blocked: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM unit_occupancy WHERE unit_id=$1 AND occupied_range && tstzrange($2::timestamptz,$3::timestamptz,'[)') AND state IN ('HELD','CONFIRMED','ACTIVE_BLOCK'))",
    )
    .bind(unit)
    .bind(rental_start)
    .bind(rental_end)
    .fetch_one(pool)
    .await?;
    if blocked {
        return Ok(false);
    }
    let committed: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM garment_units u JOIN variants v ON v.id=u.variant_id JOIN listings l ON l.id=v.listing_id JOIN listing_commitments c ON c.listing_id=l.id WHERE u.id=$1 AND l.publication_state='ACTIVE' AND c.state='ACTIVE' AND c.start_at<=$2::timestamptz AND c.end_at>=$3::timestamptz)",
    )
    .bind(unit)
    .bind(rental_start)
    .bind(rental_end)
    .fetch_one(pool)
    .await?;
    Ok(committed)
}

pub async fn serviceable(pool: &PgPool, pincode: &str) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM serviceable_pincodes WHERE pincode=$1 AND active)",
    )
    .bind(pincode)
    .fetch_one(pool)
    .await
}
