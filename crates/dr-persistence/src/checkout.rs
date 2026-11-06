use crate::availability::{self, AvailabilityError};
use crate::crypto::{sha256, to_hex};
use sqlx::{PgPool, Row};
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
pub enum CheckoutError {
    #[error("DATABASE_UNAVAILABLE")]
    Database(#[from] sqlx::Error),
    #[error("NOT_FOUND")]
    NotFound,
    #[error("FORBIDDEN")]
    Forbidden,
    #[error("INVALID_STATE")]
    InvalidState,
    #[error("INVALID_SIGNATURE")]
    InvalidSignature,
    #[error("HOLD_EXPIRED")]
    HoldExpired,
    #[error("UNIT_UNAVAILABLE")]
    UnitConflict,
    #[error("CAPACITY_EXCEEDED")]
    CapacityExceeded,
    #[error("REFUND_CAP_EXCEEDED")]
    RefundCap,
    #[error("EXPIRED")]
    Expired,
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
pub struct QuoteItem {
    pub unit_id: Uuid,
    pub rental_start: String,
    pub rental_end: String,
    pub delivery_slot_id: Option<Uuid>,
    pub pickup_slot_id: Option<Uuid>,
    pub delivery_visit_key: Option<String>,
    pub pickup_visit_key: Option<String>,
}

pub const HOLD_SECS: i64 = 600;

/// Quote: per-unit terms lookup, price computed server-side (BR-23/27).
/// Blocks while any item is unavailable.
pub async fn create_quote(
    pool: &PgPool,
    user: Uuid,
    items: &[QuoteItem],
) -> Result<Uuid, CheckoutError> {
    if items.is_empty() {
        return Err(CheckoutError::InvalidState);
    }
    let mut rent = 0i64;
    let mut deposit = 0i64;
    let mut priced = Vec::new();
    for item in items {
        // Latest terms for the unit's listing.
        let row = sqlx::query(
            "SELECT t.rent_paise,t.deposit_paise FROM garment_units u JOIN variants v ON v.id=u.variant_id JOIN listing_terms t ON t.listing_id=v.listing_id JOIN listings l ON l.id=t.listing_id AND l.publication_state='ACTIVE' WHERE u.id=$1 ORDER BY t.revision DESC LIMIT 1",
        )
        .bind(item.unit_id)
        .fetch_optional(pool)
        .await?
        .ok_or(CheckoutError::NotFound)?;
        if !availability::bookable(pool, item.unit_id, &item.rental_start, &item.rental_end)
            .await
            .map_err(db_map)?
        {
            return Err(CheckoutError::UnitConflict);
        }
        let days = days_between(&item.rental_start, &item.rental_end).max(1);
        rent += row.get::<i64, _>("rent_paise") * days;
        deposit += row.get::<i64, _>("deposit_paise");
        priced.push(serde_json::json!({
            "unit_id": item.unit_id,
            "rental_start": item.rental_start,
            "rental_end": item.rental_end,
            "delivery_slot_id": item.delivery_slot_id,
            "pickup_slot_id": item.pickup_slot_id,
            "delivery_visit_key": item.delivery_visit_key,
            "pickup_visit_key": item.pickup_visit_key,
            "rent_paise": row.get::<i64,_>("rent_paise") * days,
            "deposit_paise": row.get::<i64,_>("deposit_paise"),
        }));
    }
    sqlx::query_scalar(
        "INSERT INTO quotes (user_id,items,total_rent_paise,total_deposit_paise,expires_at) VALUES ($1,$2,$3,$4,now()+interval '1 hour') RETURNING id",
    )
    .bind(user)
    .bind(serde_json::Value::Array(priced))
    .bind(rent)
    .bind(deposit)
    .fetch_one(pool)
    .await
    .map_err(CheckoutError::Database)
}

fn days_between(start: &str, end: &str) -> i64 {
    let start = chrono::NaiveDate::parse_from_str(&start[..10.min(start.len())], "%Y-%m-%d").ok();
    let end = chrono::NaiveDate::parse_from_str(&end[..10.min(end.len())], "%Y-%m-%d").ok();
    match (start, end) {
        (Some(s), Some(e)) => (e - s).num_days().max(1),
        _ => 1,
    }
}

/// Atomic checkout hold (docs/10 9.1): units + visit-keyed capacity inside one
/// transaction; the session row carries hold_expires_at for capture validation.
pub async fn create_checkout(
    pool: &PgPool,
    user: Uuid,
    quote: Uuid,
    agreement: Uuid,
) -> Result<Uuid, CheckoutError> {
    let row =
        sqlx::query("SELECT items,user_id FROM quotes WHERE id=$1 AND expires_at>now() FOR UPDATE")
            .bind(quote)
            .fetch_optional(pool)
            .await?
            .ok_or(CheckoutError::NotFound)?;
    if row.get::<Uuid, _>("user_id") != user {
        return Err(CheckoutError::Forbidden);
    }
    let items: Vec<serde_json::Value> =
        serde_json::from_value(row.get::<serde_json::Value, _>("items"))
            .map_err(|_| CheckoutError::InvalidState)?;
    let mut slots: Vec<(Uuid, String)> = Vec::new();
    for item in &items {
        for (slot_key, visit_key) in [
            ("delivery_slot_id", "delivery_visit_key"),
            ("pickup_slot_id", "pickup_visit_key"),
        ] {
            if let (Some(s), Some(v)) = (
                item[slot_key].as_str().and_then(|s| s.parse::<Uuid>().ok()),
                item[visit_key].as_str(),
            ) {
                slots.push((s, v.to_owned()));
            }
        }
    }
    let session = Uuid::new_v4();
    // TX-01: session + all holds in ONE transaction; per-item ranges (INV-04).
    let mut tx = pool.begin().await?;
    availability::expire_stale(&mut tx).await.map_err(db_err)?;
    let occupied: Vec<(Uuid, String)> = items
        .iter()
        .filter_map(|i| {
            i["unit_id"]
                .as_str()
                .and_then(|s| s.parse().ok())
                .map(|u: Uuid| (u, item_range(i)))
        })
        .collect();
    let mut seen = std::collections::HashSet::new();
    for (u, _) in &occupied {
        if !seen.insert(u) {
            return Err(CheckoutError::InvalidState); // duplicate unit in quote
        }
    }
    sqlx::query(
        "INSERT INTO checkout_sessions (id,user_id,quote_id,agreement_version_id,state,hold_expires_at) VALUES ($1,$2,$3,$4,'HELD',now()+make_interval(secs=>$5))",
    )
    .bind(session)
    .bind(user)
    .bind(quote)
    .bind(agreement)
    .bind(HOLD_SECS)
    .execute(&mut *tx)
    .await?;
    availability::hold_resources_tx(&mut tx, &occupied, &slots, session, HOLD_SECS)
        .await
        .map_err(map_availability)?;
    tx.commit().await?;
    Ok(session)
}

fn db_err(e: AvailabilityError) -> CheckoutError {
    match e {
        AvailabilityError::Database(e) => CheckoutError::Database(e),
        _ => CheckoutError::InvalidState,
    }
}

fn item_range(item: &serde_json::Value) -> String {
    format!(
        "[{},{})",
        item["rental_start"].as_str().unwrap_or_default(),
        item["rental_end"].as_str().unwrap_or_default()
    )
}

fn _unused(items: &[serde_json::Value], first: &serde_json::Value) -> String {
    // For multi-date orders the hold covers the union of all item ranges.
    let mut lo = first["rental_start"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let mut hi = first["rental_end"].as_str().unwrap_or_default().to_owned();
    for item in items {
        if let (Some(s), Some(e)) = (item["rental_start"].as_str(), item["rental_end"].as_str()) {
            if s < lo.as_str() {
                lo = s.to_owned();
            }
            if e > hi.as_str() {
                hi = e.to_owned();
            }
        }
    }
    format!("[{lo},{hi})")
}

fn map_availability(e: AvailabilityError) -> CheckoutError {
    match e {
        AvailabilityError::UnitConflict => CheckoutError::UnitConflict,
        AvailabilityError::CapacityExceeded => CheckoutError::CapacityExceeded,
        AvailabilityError::Database(e) => CheckoutError::Database(e),
        _ => CheckoutError::InvalidState,
    }
}
fn db_map(e: AvailabilityError) -> CheckoutError {
    map_availability(e)
}

/// Payment order creation (idempotent via UNIQUE(checkout_session_id)).
pub async fn create_payment_order(
    pool: &PgPool,
    user: Uuid,
    session: Uuid,
) -> Result<(Uuid, i64), CheckoutError> {
    let row = sqlx::query(
        "SELECT cs.user_id,cs.state,cs.hold_expires_at,q.total_rent_paise+q.total_deposit_paise AS amount FROM checkout_sessions cs JOIN quotes q ON q.id=cs.quote_id WHERE cs.id=$1 FOR UPDATE",
    )
    .bind(session)
    .fetch_optional(pool)
    .await?
    .ok_or(CheckoutError::NotFound)?;
    if row.get::<Uuid, _>("user_id") != user {
        return Err(CheckoutError::Forbidden);
    }
    if row.get::<String, _>("state") != "HELD" {
        return Err(CheckoutError::InvalidState);
    }
    if row.get::<chrono::DateTime<chrono::Utc>, _>("hold_expires_at") <= chrono::Utc::now() {
        return Err(CheckoutError::HoldExpired);
    }
    let amount: i64 = row.get("amount");
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO payments (checkout_session_id,amount_paise) VALUES ($1,$2) ON CONFLICT (checkout_session_id) DO NOTHING RETURNING id",
    )
    .bind(session)
    .bind(amount)
    .fetch_optional(pool)
    .await?
    .unwrap_or_else(Uuid::nil);
    if id == Uuid::nil() {
        let existing: (Uuid, i64) =
            sqlx::query_as("SELECT id,amount_paise FROM payments WHERE checkout_session_id=$1")
                .bind(session)
                .fetch_one(pool)
                .await?;
        return Ok(existing);
    }
    sqlx::query("UPDATE payments SET provider_order_id=$2 WHERE id=$1")
        .bind(id)
        .bind(id.to_string())
        .execute(pool)
        .await?;
    Ok((id, amount))
}

/// Verify + store + dedupe a provider event (store-first, docs/10 P4).
/// Returns the event payload when new.
pub async fn store_event(
    pool: &PgPool,
    raw: &[u8],
    signature: &str,
) -> Result<Option<serde_json::Value>, CheckoutError> {
    // Mock provider signature = sha256 hex of payload.
    if to_hex(&sha256(raw)) != signature {
        return Err(CheckoutError::InvalidSignature);
    }
    let payload: serde_json::Value =
        serde_json::from_slice(raw).map_err(|_| CheckoutError::InvalidSignature)?;
    let event_id = payload["event_id"].as_str().unwrap_or_default().to_owned();
    if event_id.is_empty() {
        return Err(CheckoutError::InvalidSignature);
    }
    let inserted = sqlx::query(
        "INSERT INTO provider_events (provider,event_id,event_type,payload_hash,payload) VALUES ('mock',$1,$2,$3,$4) ON CONFLICT (provider,event_id) DO NOTHING",
    )
    .bind(&event_id)
    .bind(payload["event_type"].as_str().unwrap_or(""))
    .bind(&sha256(raw)[..])
    .bind(&payload)
    .execute(pool)
    .await?
    .rows_affected();
    if inserted == 0 {
        return Ok(None); // already stored — dedupe (AT-12)
    }
    Ok(Some(payload))
}

/// Capture processing (docs/10 9.3): confirm everything or schedule a full
/// refund — never partial by accident.
pub async fn process_capture(
    pool: &PgPool,
    payload: &serde_json::Value,
) -> Result<String, CheckoutError> {
    let session_id: Uuid = payload["checkout_session_id"]
        .as_str()
        .and_then(|s| s.parse().ok())
        .ok_or(CheckoutError::NotFound)?;
    let mut tx = pool.begin().await?;
    availability::expire_stale(&mut tx).await.map_err(db_err)?;
    let row = sqlx::query(
        "SELECT p.id,p.amount_paise,cs.state,cs.hold_expires_at,cs.user_id,cs.quote_id FROM payments p JOIN checkout_sessions cs ON cs.id=p.checkout_session_id WHERE cs.id=$1 FOR UPDATE OF p,cs",
    )
    .bind(session_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(CheckoutError::NotFound)?;
    if row.get::<String, _>("state") == "CONFIRMED" {
        tx.commit().await?;
        return Ok("ALREADY_CONFIRMED".into());
    }
    let payment: Uuid = row.get("id");
    let amount: i64 = row.get("amount_paise");
    let user: Uuid = row.get("user_id");
    let quote: Uuid = row.get("quote_id");
    let fresh_hold = row.get::<String, _>("state") == "HELD"
        && row.get::<chrono::DateTime<chrono::Utc>, _>("hold_expires_at") > chrono::Utc::now();
    sqlx::query(
        "UPDATE payments SET state='CAPTURED',verified_by='EVENT',captured_at=now(),provider_payment_id=$2 WHERE id=$1",
    )
    .bind(payment)
    .bind(payload["provider_payment_id"].as_str().unwrap_or_default())
    .execute(&mut *tx)
    .await?;
    let items: Vec<serde_json::Value> = serde_json::from_value(
        sqlx::query_scalar::<_, serde_json::Value>("SELECT items FROM quotes WHERE id=$1")
            .bind(quote)
            .fetch_one(&mut *tx)
            .await?,
    )
    .map_err(|_| CheckoutError::InvalidState)?;
    if !fresh_hold {
        // Late capture: recheck every resource atomically (docs/10 9.3).
        let mut all_free = true;
        for item in &items {
            let unit: Uuid = item["unit_id"].as_str().unwrap().parse().unwrap();
            let blocked: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM unit_occupancy WHERE unit_id=$1 AND occupied_range && tstzrange($2::timestamptz,$3::timestamptz,'[)') AND state IN ('HELD','CONFIRMED','ACTIVE_BLOCK'))",
            )
            .bind(unit)
            .bind(item["rental_start"].as_str().unwrap())
            .bind(item["rental_end"].as_str().unwrap())
            .fetch_one(&mut *tx)
            .await?;
            if blocked {
                all_free = false;
            }
        }
        if all_free {
            for item in &items {
                let unit: Uuid = item["unit_id"].as_str().unwrap().parse().unwrap();
                sqlx::query("INSERT INTO unit_occupancy (unit_id,occupied_range,rental_range,state,holder_type,holder_id) VALUES ($1,$2::tstzrange,$2::tstzrange,'CONFIRMED','ORDER',$3)")
                    .bind(unit)
                    .bind(item_range(item))
                    .bind(session_id)
                    .execute(&mut *tx)
                    .await?;
            }
        } else {
            // Any item unavailable → expire session, reserve full refund.
            sqlx::query("UPDATE checkout_sessions SET state='REFUND_PENDING' WHERE id=$1")
                .bind(session_id)
                .execute(&mut *tx)
                .await?;
            sqlx::query(
                "UPDATE unit_occupancy SET state='EXPIRED' WHERE holder_id=$1 AND state='HELD'",
            )
            .bind(session_id)
            .execute(&mut *tx)
            .await?;
            sqlx::query("UPDATE capacity_reservations SET state='EXPIRED' WHERE holder_id=$1 AND state='HELD'")
                .bind(session_id)
                .execute(&mut *tx)
                .await?;
            sqlx::query(
                "INSERT INTO refund_requests (business_ref,payment_id,amount_paise,reason) VALUES ($1,$2,$3,'LATE_CAPTURE_UNAVAILABLE')",
            )
            .bind(format!("refund:{payment}:full"))
            .bind(payment)
            .bind(amount)
            .execute(&mut *tx)
            .await?;
            post_ledger_tx(
                &mut tx,
                &format!("capture-refund:{payment}"),
                &[
                    ("GATEWAY_CLEARING", 0, amount),
                    ("CUSTOMER_REFUND_PAYABLE", amount, 0),
                ],
            )
            .await?;
            sqlx::query("INSERT INTO money_balances (scope_type,scope_id,funded_paise,reserved_paise) VALUES ('PAYMENT',$1,$2,$2)")
                .bind(payment)
                .bind(amount)
                .execute(&mut *tx)
                .await?;
            sqlx::query("UPDATE provider_events SET processed_at=now() WHERE event_id=$1")
                .bind(payload["event_id"].as_str().unwrap_or_default())
                .execute(&mut *tx)
                .await?;
            tx.commit().await?;
            return Ok("FULL_REFUND".into());
        }
    } else {
        availability::confirm_hold(pool, session_id)
            .await
            .map_err(db_map)?;
    }
    // Order creation.
    let order_ref = format!("DR-{}", &session_id.to_string()[..8]);
    let order: Uuid = sqlx::query_scalar(
        "INSERT INTO orders (order_ref,user_id,checkout_session_id) VALUES ($1,$2,$3) RETURNING id",
    )
    .bind(&order_ref)
    .bind(user)
    .bind(session_id)
    .fetch_one(&mut *tx)
    .await?;
    let mut rent_total = 0i64;
    let mut deposit_total = 0i64;
    for (i, item) in items.iter().enumerate() {
        let unit: Uuid = item["unit_id"].as_str().unwrap().parse().unwrap();
        // Visit rows group by slot+address (O-04 PROPOSED).
        let delivery = visit_for(
            &mut tx,
            item,
            "delivery_slot_id",
            "delivery_visit_key",
            "DELIVERY",
        )
        .await?;
        let pickup = visit_for(
            &mut tx,
            item,
            "pickup_slot_id",
            "pickup_visit_key",
            "PICKUP",
        )
        .await?;
        let item_id: Uuid = sqlx::query_scalar(
            "INSERT INTO order_items (order_id,unit_id,delivery_visit_id,pickup_visit_id,rental_range,occupied_range,rent_paise,deposit_paise) VALUES ($1,$2,$3,$4,$5::tstzrange,$5::tstzrange,$6,$7) RETURNING id",
        )
        .bind(order)
        .bind(unit)
        .bind(delivery)
        .bind(pickup)
        .bind(item_range(item))
        .bind(item["rent_paise"].as_i64().unwrap_or(0))
        .bind(item["deposit_paise"].as_i64().unwrap_or(0))
        .fetch_one(&mut *tx)
        .await?;
        rent_total += item["rent_paise"].as_i64().unwrap_or(0);
        deposit_total += item["deposit_paise"].as_i64().unwrap_or(0);
        for (component, paise) in [
            ("RENT", item["rent_paise"].as_i64().unwrap_or(0)),
            ("DEPOSIT", item["deposit_paise"].as_i64().unwrap_or(0)),
        ] {
            sqlx::query("INSERT INTO payment_allocations (payment_id,order_item_id,component,allocated_paise,item_index) VALUES ($1,$2,$3,$4,$5)")
                .bind(payment).bind(item_id).bind(component).bind(paise).bind(i as i32)
                .execute(&mut *tx).await?;
        }
    }
    sqlx::query("UPDATE payments SET order_id=$2 WHERE id=$1")
        .bind(payment)
        .bind(order)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE checkout_sessions SET state='CONFIRMED' WHERE id=$1")
        .bind(session_id)
        .execute(&mut *tx)
        .await?;
    post_ledger_tx(
        &mut tx,
        &format!("capture:{payment}"),
        &[
            ("GATEWAY_CLEARING", rent_total + deposit_total, 0),
            ("DEFERRED_RENTAL", 0, rent_total),
            ("CUSTOMER_DEPOSIT_LIABILITY", 0, deposit_total),
        ],
    )
    .await?;
    sqlx::query(
        "INSERT INTO money_balances (scope_type,scope_id,funded_paise) VALUES ('PAYMENT',$1,$2)",
    )
    .bind(payment)
    .bind(rent_total + deposit_total)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE provider_events SET processed_at=now() WHERE event_id=$1")
        .bind(payload["event_id"].as_str().unwrap_or_default())
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok("CONFIRMED".into())
}

async fn visit_for(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    item: &serde_json::Value,
    slot_key: &str,
    key_field: &str,
    kind: &str,
) -> Result<Option<Uuid>, sqlx::Error> {
    let Some(slot) = item[slot_key].as_str().and_then(|s| s.parse::<Uuid>().ok()) else {
        return Ok(None);
    };
    let key = item[key_field].as_str().unwrap_or_default().to_owned();
    let existing: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM visits WHERE slot_id=$1 AND address_key=$2 AND state='SCHEDULED'",
    )
    .bind(slot)
    .bind(&key)
    .fetch_optional(&mut **tx)
    .await?;
    if let Some(id) = existing {
        sqlx::query("UPDATE visits SET item_refcount=item_refcount+1 WHERE id=$1")
            .bind(id)
            .execute(&mut **tx)
            .await?;
        return Ok(Some(id));
    }
    sqlx::query_scalar(
        "INSERT INTO visits (slot_id,kind,address_key) VALUES ($1,$2,$3) RETURNING id",
    )
    .bind(slot)
    .bind(kind)
    .bind(&key)
    .fetch_one(&mut **tx)
    .await
    .map(Some)
}

/// Balanced posting; business_ref unique makes replays idempotent.
async fn post_ledger_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    business_ref: &str,
    entries: &[(&str, i64, i64)],
) -> Result<(), CheckoutError> {
    let txn: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO ledger_transactions (business_ref) VALUES ($1) ON CONFLICT (business_ref) DO NOTHING RETURNING id",
    )
    .bind(business_ref)
    .fetch_optional(&mut **tx)
    .await?;
    let Some(txn) = txn else {
        return Ok(()); // already posted — idempotent
    };
    let mut delta = 0i64;
    for (account, debit, credit) in entries {
        delta += debit - credit;
        sqlx::query("INSERT INTO ledger_entries (transaction_id,account_key,debit_paise,credit_paise) VALUES ($1,$2,$3,$4)")
            .bind(txn).bind(account).bind(debit).bind(credit)
            .execute(&mut **tx).await?;
    }
    if delta != 0 {
        return Err(CheckoutError::InvalidState);
    }
    Ok(())
}

/// Concurrency-safe refund reservation (docs/10 9.4): lock the payment balance
/// row and reserve only up to funded - completed - reserved.
pub async fn reserve_refund(
    pool: &PgPool,
    payment: Uuid,
    amount: i64,
    business_ref: &str,
) -> Result<Uuid, CheckoutError> {
    let mut tx = pool.begin().await?;
    let row = sqlx::query(
        "SELECT funded_paise,reserved_paise,completed_paise FROM money_balances WHERE scope_type='PAYMENT' AND scope_id=$1 FOR UPDATE",
    )
    .bind(payment)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(CheckoutError::NotFound)?;
    let available = row.get::<i64, _>("funded_paise")
        - row.get::<i64, _>("reserved_paise")
        - row.get::<i64, _>("completed_paise");
    if amount > available {
        return Err(CheckoutError::RefundCap);
    }
    sqlx::query("UPDATE money_balances SET reserved_paise=reserved_paise+$2 WHERE scope_type='PAYMENT' AND scope_id=$1 AND reserved_paise+completed_paise+$2<=funded_paise")
        .bind(payment)
        .bind(amount)
        .execute(&mut *tx)
        .await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO refund_requests (business_ref,payment_id,amount_paise,reason) VALUES ($1,$2,$3,'REQUESTED') RETURNING id",
    )
    .bind(business_ref)
    .bind(payment)
    .bind(amount)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(id)
}

/// Refund command data for the caller's provider call. The provider call uses
/// business_ref as its idempotency key (Razorpay X-Refund-Idempotency; mock
/// dedupes by key). UNKNOWN outcomes keep the reservation (9.4).
pub async fn refund_command(pool: &PgPool, refund: Uuid) -> Result<(String, i64), CheckoutError> {
    let row = sqlx::query(
        "SELECT business_ref,amount_paise FROM refund_requests WHERE id=$1 AND state IN ('RESERVED','UNKNOWN') FOR UPDATE",
    )
    .bind(refund)
    .fetch_optional(pool)
    .await?
    .ok_or(CheckoutError::NotFound)?;
    Ok((row.get("business_ref"), row.get("amount_paise")))
}

/// Mark a refund UNKNOWN after an ambiguous provider outcome — the reservation
/// stays until reconciliation resolves it.
pub async fn mark_refund_unknown(pool: &PgPool, refund: Uuid) -> Result<(), CheckoutError> {
    sqlx::query("UPDATE refund_requests SET state='UNKNOWN' WHERE id=$1 AND state='RESERVED'")
        .bind(refund)
        .execute(pool)
        .await?;
    Ok(())
}

/// Complete a refund after a confirmed provider call: balances and ledger move
/// in the same transaction.
pub async fn complete_refund(pool: &PgPool, refund: Uuid) -> Result<(), CheckoutError> {
    let mut tx = pool.begin().await?;
    let row = sqlx::query(
        "SELECT payment_id,amount_paise FROM refund_requests WHERE id=$1 AND state IN ('RESERVED','UNKNOWN') FOR UPDATE",
    )
    .bind(refund)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(CheckoutError::NotFound)?;
    let payment: Uuid = row.get("payment_id");
    let amount: i64 = row.get("amount_paise");
    sqlx::query("UPDATE refund_requests SET state='COMPLETED' WHERE id=$1")
        .bind(refund)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE money_balances SET reserved_paise=reserved_paise-$2,completed_paise=completed_paise+$2 WHERE scope_type='PAYMENT' AND scope_id=$1")
        .bind(payment)
        .bind(amount)
        .execute(&mut *tx)
        .await?;
    post_ledger_tx(
        &mut tx,
        &format!("refund:{refund}"),
        &[
            ("CUSTOMER_REFUND_PAYABLE", amount, 0),
            ("GATEWAY_CLEARING", 0, amount),
        ],
    )
    .await?;
    tx.commit().await?;
    Ok(())
}
