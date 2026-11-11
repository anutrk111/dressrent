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
    #[error("INVALID_STATE")]
    InvalidState,
}

fn conflict(e: sqlx::Error) -> AvailabilityError {
    match &e {
        sqlx::Error::Database(db)
            if db.is_unique_violation() || db.code().as_deref() == Some("23P01") =>
        {
            AvailabilityError::UnitConflict
        }
        _ => AvailabilityError::Database(e),
    }
}

/// Lazy expiry of stale holds inside the caller's transaction (docs/10 9.2).
/// Expires the whole checkout session — unit rows, visit refs and counters —
/// so a stale HELD never counts as unexpired (INV-01).
pub async fn expire_stale(tx: &mut Transaction<'_, Postgres>) -> Result<(), AvailabilityError> {
    let stale: Vec<Uuid> = sqlx::query_scalar(
        "SELECT DISTINCT holder_id FROM unit_occupancy WHERE state='HELD' AND expires_at<=now() AND holder_id IS NOT NULL
         UNION SELECT DISTINCT holder_id FROM capacity_reservation_refs WHERE state='HELD' AND expires_at<=now()",
    )
    .fetch_all(&mut **tx)
    .await?;
    for holder in stale {
        expire_checkout_tx(tx, holder).await?;
    }
    Ok(())
}

/// Drop one checkout's reference to a visit reservation (single source of
/// truth for counter maintenance). The slot counter changes only when the
/// last active reference leaves, or when the reservation's state class
/// changes (CONFIRMED with only HELD refs left reverts to HELD).
pub async fn drop_ref_tx(
    tx: &mut Transaction<'_, Postgres>,
    reservation: Uuid,
    holder: Uuid,
    terminal: &str, // 'EXPIRED' or 'RELEASED'
) -> Result<(), AvailabilityError> {
    let slot_state: Option<(Uuid, String)> =
        sqlx::query_as("SELECT slot_id,state FROM capacity_reservations WHERE id=$1 FOR UPDATE")
            .bind(reservation)
            .fetch_optional(&mut **tx)
            .await?;
    let Some((slot, state)) = slot_state else {
        return Ok(());
    };
    sqlx::query("UPDATE capacity_reservation_refs SET state='RELEASED' WHERE reservation_id=$1 AND holder_id=$2 AND state<>'RELEASED'")
        .bind(reservation)
        .bind(holder)
        .execute(&mut **tx)
        .await?;
    if !matches!(state.as_str(), "HELD" | "CONFIRMED") {
        return Ok(());
    }
    let (active, confirmed): (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE state<>'RELEASED'), count(*) FILTER (WHERE state='CONFIRMED') FROM capacity_reservation_refs WHERE reservation_id=$1",
    )
    .bind(reservation)
    .fetch_one(&mut **tx)
    .await?;
    if active == 0 {
        sqlx::query("UPDATE capacity_reservations SET state=$2 WHERE id=$1")
            .bind(reservation)
            .bind(terminal)
            .execute(&mut **tx)
            .await?;
        let column = if state == "CONFIRMED" {
            "confirmed_count"
        } else {
            "reserved_count"
        };
        sqlx::query(&format!(
            "UPDATE slot_instances SET {column}={column}-1 WHERE id=$1 AND {column}>0"
        ))
        .bind(slot)
        .execute(&mut **tx)
        .await?;
    } else if state == "CONFIRMED" && confirmed == 0 {
        sqlx::query("UPDATE capacity_reservations SET state='HELD' WHERE id=$1")
            .bind(reservation)
            .execute(&mut **tx)
            .await?;
        sqlx::query("UPDATE slot_instances SET confirmed_count=confirmed_count-1,reserved_count=reserved_count+1 WHERE id=$1 AND confirmed_count>0")
            .bind(slot)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

/// Whole-hold expiry (CR-P0-01): lock the session row; if HELD and due, mark
/// EXPIRED, release every unit row and this checkout's visit refs, decrement
/// slot counters only when the last active reference leaves (shared visits
/// keep capacity for other sessions, INV-03).
pub async fn expire_checkout_tx(
    tx: &mut Transaction<'_, Postgres>,
    holder: Uuid,
) -> Result<(), AvailabilityError> {
    let session: Option<(String, Option<chrono::DateTime<chrono::Utc>>)> = sqlx::query_as(
        "SELECT state,hold_expires_at FROM checkout_sessions WHERE id=$1 FOR UPDATE",
    )
    .bind(holder)
    .fetch_optional(&mut **tx)
    .await?;
    if let Some((state, due)) = session {
        let terminal = matches!(
            state.as_str(),
            "CONFIRMED" | "EXPIRED" | "RELEASED" | "REFUNDED"
        );
        if terminal {
            return Ok(());
        }
        if state == "HELD" && due.is_some_and(|d| d > chrono::Utc::now()) {
            return Ok(()); // live hold — not due
        }
        sqlx::query("UPDATE checkout_sessions SET state='EXPIRED' WHERE id=$1 AND state='HELD'")
            .bind(holder)
            .execute(&mut **tx)
            .await?;
    }
    sqlx::query("UPDATE unit_occupancy SET state='EXPIRED' WHERE holder_id=$1 AND state='HELD'")
        .bind(holder)
        .execute(&mut **tx)
        .await?;
    // Release this checkout's refs; a reservation dies only with its last ref.
    let held: Vec<Uuid> = sqlx::query_scalar(
        "SELECT reservation_id FROM capacity_reservation_refs WHERE holder_id=$1 AND state='HELD' ORDER BY reservation_id",
    )
    .bind(holder)
    .fetch_all(&mut **tx)
    .await?;
    for reservation in held {
        drop_ref_tx(tx, reservation, holder, "EXPIRED").await?;
    }
    Ok(())
}

/// Atomic hold inside the caller's transaction (CR-P0-01/TX-01): lock slots
/// ascending, insert HELD occupancy per unit (exclusion protects), join or
/// create visit reservations via refs — one counter per active visit.
pub async fn hold_resources_tx(
    tx: &mut Transaction<'_, Postgres>,
    units: &[(Uuid, String)], // (unit_id, occupied_range literal)
    slots: &[(Uuid, String)], // (slot_id, visit_key)
    holder: Uuid,
    hold_secs: i64,
) -> Result<(), AvailabilityError> {
    let mut slot_ids: Vec<Uuid> = slots.iter().map(|(id, _)| *id).collect();
    slot_ids.sort();
    slot_ids.dedup();
    for slot_id in &slot_ids {
        sqlx::query("SELECT id FROM slot_instances WHERE id=$1 FOR UPDATE")
            .bind(slot_id)
            .fetch_one(&mut **tx)
            .await
            .map_err(|_| AvailabilityError::NotFound)?;
    }
    // Duplicate unit IDs rejected — one unit appears once per hold.
    let mut sorted: Vec<&(Uuid, String)> = units.iter().collect();
    sorted.sort_by_key(|(u, _)| *u);
    for (unit, range) in &sorted {
        sqlx::query(
            "INSERT INTO unit_occupancy (unit_id,occupied_range,rental_range,state,holder_type,holder_id,expires_at) VALUES ($1,$2::tstzrange,$2::tstzrange,'HELD','CHECKOUT',$3,now()+make_interval(secs=>$4))",
        )
        .bind(unit)
        .bind(range)
        .bind(holder)
        .bind(hold_secs)
        .execute(&mut **tx)
        .await
        .map_err(conflict)?;
    }
    for (slot_id, visit_key) in slots {
        // Join the live reservation for this physical visit, else create one.
        let reservation: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM capacity_reservations WHERE slot_id=$1 AND visit_key=$2 AND state IN ('HELD','CONFIRMED')",
        )
        .bind(slot_id)
        .bind(visit_key)
        .fetch_optional(&mut **tx)
        .await?;
        let reservation = match reservation {
            Some(id) => id,
            None => {
                let bumped = sqlx::query(
                    "UPDATE slot_instances SET reserved_count=reserved_count+1 WHERE id=$1 AND reserved_count+confirmed_count<capacity",
                )
                .bind(slot_id)
                .execute(&mut **tx)
                .await?
                .rows_affected();
                if bumped == 0 {
                    return Err(AvailabilityError::CapacityExceeded);
                }
                sqlx::query_scalar(
                    "INSERT INTO capacity_reservations (slot_id,visit_key,holder_id,expires_at) VALUES ($1,$2,$3,now()+make_interval(secs=>$4)) RETURNING id",
                )
                .bind(slot_id)
                .bind(visit_key)
                .bind(holder)
                .bind(hold_secs)
                .fetch_one(&mut **tx)
                .await?
            }
        };
        // Record this checkout's reference — idempotent for the same holder.
        sqlx::query(
            "INSERT INTO capacity_reservation_refs (reservation_id,holder_id,expires_at) VALUES ($1,$2,now()+make_interval(secs=>$3)) ON CONFLICT DO NOTHING",
        )
        .bind(reservation)
        .bind(holder)
        .bind(hold_secs)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

/// Convenience wrapper: a hold as its own transaction (used outside capture).
pub async fn hold_resources(
    pool: &PgPool,
    units: &[Uuid],
    slots: &[(Uuid, String)],
    occupied: &str,
    _rental: &str,
    holder: Uuid,
    hold_secs: i64,
) -> Result<(), AvailabilityError> {
    let mut tx = pool.begin().await?;
    expire_stale(&mut tx).await?;
    let units: Vec<(Uuid, String)> = units.iter().map(|u| (*u, occupied.to_owned())).collect();
    hold_resources_tx(&mut tx, &units, slots, holder, hold_secs).await?;
    tx.commit().await?;
    Ok(())
}

/// Confirm inside the caller's tx (TX-02 fix): unit rows → CONFIRMED; refs →
/// CONFIRMED; slot counters move reserved→confirmed per confirmed reservation.
pub async fn confirm_hold_tx(
    tx: &mut Transaction<'_, Postgres>,
    holder: Uuid,
) -> Result<(), AvailabilityError> {
    sqlx::query("UPDATE unit_occupancy SET state='CONFIRMED' WHERE holder_id=$1 AND state='HELD' AND (expires_at IS NULL OR expires_at>now())")
        .bind(holder)
        .execute(&mut **tx)
        .await?;
    let confirmed: Vec<Uuid> = sqlx::query_scalar(
        "UPDATE capacity_reservation_refs SET state='CONFIRMED' WHERE holder_id=$1 AND state='HELD' RETURNING reservation_id",
    )
    .bind(holder)
    .fetch_all(&mut **tx)
    .await?;
    for reservation in confirmed {
        let slot: Option<Uuid> = sqlx::query_scalar(
            "UPDATE capacity_reservations SET state='CONFIRMED' WHERE id=$1 AND state='HELD' RETURNING slot_id",
        )
        .bind(reservation)
        .fetch_optional(&mut **tx)
        .await?;
        if let Some(slot) = slot {
            sqlx::query("UPDATE slot_instances SET reserved_count=reserved_count-1,confirmed_count=confirmed_count+1 WHERE id=$1")
                .bind(slot)
                .execute(&mut **tx)
                .await?;
        }
    }
    Ok(())
}

/// Release every resource of a hold exactly once (caller-owned tx).
pub async fn release_hold_tx(
    tx: &mut Transaction<'_, Postgres>,
    holder: Uuid,
) -> Result<u64, AvailabilityError> {
    let units = sqlx::query("UPDATE unit_occupancy SET state='RELEASED' WHERE holder_id=$1 AND state='HELD' RETURNING id")
        .bind(holder)
        .execute(&mut **tx)
        .await?;
    let held: Vec<Uuid> = sqlx::query_scalar(
        "SELECT reservation_id FROM capacity_reservation_refs WHERE holder_id=$1 AND state='HELD' ORDER BY reservation_id",
    )
    .bind(holder)
    .fetch_all(&mut **tx)
    .await?;
    for reservation in held {
        drop_ref_tx(tx, reservation, holder, "RELEASED").await?;
    }
    Ok(units.rows_affected())
}

/// Standalone release wrapper for compatibility.
pub async fn release_hold(pool: &PgPool, holder: Uuid) -> Result<u64, AvailabilityError> {
    let mut tx = pool.begin().await?;
    let n = release_hold_tx(&mut tx, holder).await?;
    tx.commit().await?;
    Ok(n)
}

/// Standalone confirm wrapper (P4 capture must instead call confirm_hold_tx
/// inside its own transaction — TX-02).
pub async fn confirm_hold(pool: &PgPool, holder: Uuid) -> Result<(), AvailabilityError> {
    let mut tx = pool.begin().await?;
    expire_stale(&mut tx).await?;
    confirm_hold_tx(&mut tx, holder).await?;
    tx.commit().await?;
    Ok(())
}

/// O-12 PROPOSED: a block overlapping a confirmed booking keeps the booking
/// and records an operational exception.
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
    .map_err(conflict)?;
    tx.commit().await?;
    Ok(())
}

/// Eligibility (O-01/O-03 PROPOSED): unit exists, listing commitment covers
/// the full rental interval, no conflicting active occupancy.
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

/// Counter invariant (CR-P0-01): each slot's counters equal distinct active
/// visits in each state; 0 <= reserved+confirmed <= capacity.
pub async fn counter_invariant(pool: &PgPool) -> Result<Vec<(Uuid, i64, i64, i64)>, sqlx::Error> {
    sqlx::query(
        "SELECT id,reserved_count,confirmed_count,capacity FROM slot_instances WHERE (SELECT count(*) FROM capacity_reservations r WHERE r.slot_id=slot_instances.id AND r.state='HELD')<>reserved_count OR (SELECT count(*) FROM capacity_reservations r WHERE r.slot_id=slot_instances.id AND r.state='CONFIRMED')<>confirmed_count OR reserved_count+confirmed_count>capacity",
    )
    .fetch_all(pool)
    .await
    .map(|rows| {
        rows.iter()
            .map(|r| {
                (
                    r.get::<Uuid, _>("id"),
                    r.get::<i32, _>("reserved_count") as i64,
                    r.get::<i32, _>("confirmed_count") as i64,
                    r.get::<i32, _>("capacity") as i64,
                )
            })
            .collect()
    })
}

/// Bookable slots for the customer site: instances with remaining capacity
/// inside the booking horizon for the (single live) serviceable city.
#[derive(Debug, serde::Serialize)]
pub struct OpenSlot {
    pub slot_id: Uuid,
    pub kind: String,
    pub starts_at: chrono::DateTime<chrono::Utc>,
    pub ends_at: chrono::DateTime<chrono::Utc>,
    pub remaining: i64,
}

pub async fn open_slots(
    pool: &PgPool,
    kind: &str,
    days: i64,
) -> Result<Vec<OpenSlot>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT id,kind,lower(slot_range) AS starts_at,upper(slot_range) AS ends_at,(capacity-reserved_count-confirmed_count)::bigint AS remaining FROM slot_instances WHERE kind=$1 AND upper(slot_range)>now() AND lower(slot_range)<now()+make_interval(days=>$2) AND capacity>reserved_count+confirmed_count ORDER BY lower(slot_range) LIMIT 100",
    )
    .bind(kind)
    .bind(days.clamp(1, 90) as i32)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| OpenSlot {
            slot_id: r.get("id"),
            kind: r.get("kind"),
            starts_at: r.get("starts_at"),
            ends_at: r.get("ends_at"),
            remaining: r.get("remaining"),
        })
        .collect())
}
