use crate::availability::{self, AvailabilityError};
use crate::crypto::sha256;
use sqlx::{Acquire, PgPool, Row};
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
    #[error("PAYMENT_MISMATCH")]
    PaymentMismatch,
    #[error("INVALID_EVENT")]
    InvalidEvent,
    #[error("EVENT_CONFLICT")]
    EventConflict,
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

/// Outcome of durably receiving a provider event.
#[derive(Debug, PartialEq, Eq)]
pub enum Receipt {
    /// New event stored and queued in one transaction.
    Accepted,
    /// Same event id and identical bytes already stored.
    Duplicate,
}

/// Durably receive an AUTHENTICATED provider event (the caller has already
/// verified the signature over the raw bytes). Inbox row and outbox work item
/// commit together, so a 2xx acknowledgement is never sent for an event that
/// could be lost (PAY-02). The same id with different bytes is a security
/// inconsistency: the stored event is quarantined and nothing is processed.
pub async fn receive_event(pool: &PgPool, raw: &[u8]) -> Result<Receipt, CheckoutError> {
    let payload: serde_json::Value =
        serde_json::from_slice(raw).map_err(|_| CheckoutError::InvalidEvent)?;
    let event_id = payload["event_id"].as_str().unwrap_or_default().to_owned();
    if event_id.is_empty() {
        return Err(CheckoutError::InvalidEvent);
    }
    let digest = sha256(raw);
    let mut tx = pool.begin().await?;
    let inserted: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO provider_events (provider,event_id,event_type,payload_hash,payload) VALUES ('gateway',$1,$2,$3,$4) ON CONFLICT (provider,event_id) DO NOTHING RETURNING id",
    )
    .bind(&event_id)
    .bind(payload["event_type"].as_str().unwrap_or(""))
    .bind(&digest[..])
    .bind(&payload)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(row) = inserted {
        sqlx::query("INSERT INTO outbox_events (event_type,payload) VALUES ('payment.event',$1)")
            .bind(serde_json::json!({ "provider_event_row": row }))
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        return Ok(Receipt::Accepted);
    }
    let (row, stored): (Uuid, Vec<u8>) = sqlx::query_as(
        "SELECT id,payload_hash FROM provider_events WHERE provider='gateway' AND event_id=$1 FOR UPDATE",
    )
    .bind(&event_id)
    .fetch_one(&mut *tx)
    .await?;
    if stored != digest[..] {
        sqlx::query("UPDATE provider_events SET status='QUARANTINED',last_error='EVENT_ID_REUSED_WITH_DIFFERENT_BODY',updated_at=now() WHERE id=$1")
            .bind(row)
            .execute(&mut *tx)
            .await?;
        sqlx::query("INSERT INTO audit_events (event_type,aggregate_id,payload) VALUES ('payment.event_conflict',$1,'{}')")
            .bind(row)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        return Err(CheckoutError::EventConflict);
    }
    tx.commit().await?;
    Ok(Receipt::Duplicate)
}

const MAX_EVENT_ATTEMPTS: i32 = 5;

/// Worker handler for one queued provider event. Idempotent: PROCESSED and
/// QUARANTINED events are no-ops, so a redelivered outbox item (crash after
/// the effect, before the ack) causes no second business effect.
/// Permanent faults quarantine; transient faults return Err so the outbox
/// retries with backoff, and exhausted attempts become DEAD (visible).
pub async fn handle_payment_event(pool: &PgPool, row: Uuid) -> Result<(), CheckoutError> {
    let rec = sqlx::query(
        "UPDATE provider_events SET status='PROCESSING',attempts=attempts+1,updated_at=now() WHERE id=$1 AND status IN ('RECEIVED','RETRYABLE','PROCESSING') RETURNING payload,attempts,event_type",
    )
    .bind(row)
    .fetch_optional(pool)
    .await?;
    let Some(rec) = rec else {
        return Ok(()); // already PROCESSED / QUARANTINED / DEAD
    };
    let payload: serde_json::Value = rec.get("payload");
    let attempts: i32 = rec.get("attempts");
    if rec.get::<String, _>("event_type") != "payment.captured" {
        settle_event(pool, row, "PROCESSED", None).await?;
        return Ok(());
    }
    let Some(evidence) = VerifiedCapture::from_event(&payload) else {
        settle_event(pool, row, "QUARANTINED", Some("INVALID_EVENT")).await?;
        return Ok(());
    };
    match process_capture(pool, &evidence).await {
        Ok(_) => {
            settle_event(pool, row, "PROCESSED", None).await?;
            Ok(())
        }
        Err(CheckoutError::PaymentMismatch) => {
            settle_event(pool, row, "QUARANTINED", Some("PAYMENT_MISMATCH")).await?;
            Ok(())
        }
        Err(e) => {
            let (status, code) = if attempts >= MAX_EVENT_ATTEMPTS {
                ("DEAD", "RETRIES_EXHAUSTED")
            } else {
                ("RETRYABLE", "TRANSIENT_FAILURE")
            };
            settle_event(pool, row, status, Some(code)).await?;
            Err(e)
        }
    }
}

async fn settle_event(
    pool: &PgPool,
    row: Uuid,
    status: &str,
    error: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE provider_events SET status=$2,last_error=$3,processed_at=CASE WHEN $2='PROCESSED' THEN COALESCE(processed_at,now()) ELSE processed_at END,updated_at=now() WHERE id=$1",
    )
    .bind(row)
    .bind(status)
    .bind(error)
    .execute(pool)
    .await?;
    Ok(())
}

/// Provider-authenticated capture evidence. Built only AFTER the caller has
/// verified provider authenticity; the DB routine never accepts raw JSON.
#[derive(Debug, Clone)]
pub struct VerifiedCapture {
    pub session_id: Uuid,
    pub provider_event_id: String,
    pub provider_payment_id: String,
    pub amount_paise: i64,
    pub currency: String,
}

impl VerifiedCapture {
    pub fn from_event(payload: &serde_json::Value) -> Option<Self> {
        Some(Self {
            session_id: payload["checkout_session_id"].as_str()?.parse().ok()?,
            provider_event_id: payload["event_id"].as_str()?.to_owned(),
            provider_payment_id: payload["provider_payment_id"].as_str()?.to_owned(),
            amount_paise: payload["amount_paise"].as_i64()?,
            currency: payload["currency"].as_str()?.to_owned(),
        })
    }
}

type Holds = (Vec<(Uuid, String)>, Vec<(Uuid, String)>);

/// Per-item unit windows and visit-keyed slots from a quote snapshot.
fn holds_from_items(items: &[serde_json::Value]) -> Holds {
    let units = items
        .iter()
        .filter_map(|i| {
            i["unit_id"]
                .as_str()
                .and_then(|s| s.parse::<Uuid>().ok())
                .map(|u| (u, item_range(i)))
        })
        .collect();
    let mut slots = Vec::new();
    for item in items {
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
    (units, slots)
}

/// Atomic verified capture (CR-P0-02, docs/10 9.3). ONE transaction:
/// session lock -> payment lock -> resources (units, both slots) -> order,
/// allocations, ledger. Confirms every resource or creates a full-refund
/// obligation; the terminal disposition is stored so replays are no-ops.
/// No helper below commits on its own (TX-02).
pub async fn process_capture(
    pool: &PgPool,
    evidence: &VerifiedCapture,
) -> Result<String, CheckoutError> {
    let session_id = evidence.session_id;
    let mut tx = pool.begin().await?;
    // Lock order: session, then payment.
    let session = sqlx::query(
        "SELECT state,user_id,quote_id,(hold_expires_at > now()) AS live FROM checkout_sessions WHERE id=$1 FOR UPDATE",
    )
    .bind(session_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(CheckoutError::NotFound)?;
    let pay = sqlx::query(
        "SELECT id,amount_paise,currency,disposition,provider_payment_id FROM payments WHERE checkout_session_id=$1 FOR UPDATE",
    )
    .bind(session_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(CheckoutError::NotFound)?;
    let payment: Uuid = pay.get("id");
    if let Some(done) = pay.get::<Option<String>, _>("disposition") {
        tx.commit().await?;
        return Ok(if done == "CONFIRMED" {
            "ALREADY_CONFIRMED".into()
        } else {
            "ALREADY_FULL_REFUND".into()
        });
    }
    // Authenticity of the numbers: must match the internal payment exactly.
    let amount: i64 = pay.get("amount_paise");
    if evidence.amount_paise != amount || evidence.currency != pay.get::<String, _>("currency") {
        return Err(CheckoutError::PaymentMismatch);
    }
    let reused: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM payments WHERE provider_payment_id=$1 AND id<>$2)",
    )
    .bind(&evidence.provider_payment_id)
    .bind(payment)
    .fetch_one(&mut *tx)
    .await?;
    if reused {
        return Err(CheckoutError::PaymentMismatch);
    }
    let user: Uuid = session.get("user_id");
    let quote: Uuid = session.get("quote_id");
    let state: String = session.get("state");
    let live: bool = session.get("live");
    sqlx::query(
        "UPDATE payments SET state='CAPTURED',verified_by='EVENT',captured_at=now(),provider_payment_id=$2,provider_event_id=$3 WHERE id=$1",
    )
    .bind(payment)
    .bind(&evidence.provider_payment_id)
    .bind(&evidence.provider_event_id)
    .execute(&mut *tx)
    .await?;
    let items: Vec<serde_json::Value> = serde_json::from_value(
        sqlx::query_scalar::<_, serde_json::Value>("SELECT items FROM quotes WHERE id=$1")
            .bind(quote)
            .fetch_one(&mut *tx)
            .await?,
    )
    .map_err(|_| CheckoutError::InvalidState)?;
    let (unit_holds, slot_holds) = holds_from_items(&items);

    let confirmed_in_place = if state == "HELD" && live {
        // Fresh hold: convert the exact HELD rows, then assert the counts so a
        // partial confirmation can never commit silently.
        availability::confirm_hold_tx(&mut tx, session_id)
            .await
            .map_err(db_err)?;
        let units_ok: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM unit_occupancy WHERE holder_id=$1 AND state='CONFIRMED'",
        )
        .bind(session_id)
        .fetch_one(&mut *tx)
        .await?;
        units_ok == unit_holds.len() as i64
    } else {
        false
    };

    if !confirmed_in_place {
        // Stale (or inconsistent) hold: expire the WHOLE session, then try to
        // reacquire every unit and both slots for each item's own window.
        availability::expire_checkout_tx(&mut tx, session_id)
            .await
            .map_err(db_err)?;
        sqlx::query("UPDATE checkout_sessions SET state='EXPIRED' WHERE id=$1 AND state='HELD'")
            .bind(session_id)
            .execute(&mut *tx)
            .await?;
        let mut sp = tx.begin().await?;
        match availability::hold_resources_tx(&mut sp, &unit_holds, &slot_holds, session_id, 60)
            .await
        {
            Ok(()) => {
                availability::confirm_hold_tx(&mut sp, session_id)
                    .await
                    .map_err(db_err)?;
                sp.commit().await?;
            }
            Err(
                availability::AvailabilityError::UnitConflict
                | availability::AvailabilityError::CapacityExceeded,
            ) => {
                // Roll back ONLY the partial acquisition, then record the full
                // refund obligation and its durable provider command.
                sp.rollback().await?;
                return full_refund_disposition(tx, session_id, payment, amount).await;
            }
            Err(e) => return Err(db_err(e)),
        }
    }

    // Order, per-item allocations, ledger — same transaction as the holds.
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
        let unit: Uuid = item["unit_id"]
            .as_str()
            .and_then(|s| s.parse().ok())
            .ok_or(CheckoutError::InvalidState)?;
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
        let rent = item["rent_paise"].as_i64().unwrap_or(0);
        let deposit = item["deposit_paise"].as_i64().unwrap_or(0);
        let item_id: Uuid = sqlx::query_scalar(
            "INSERT INTO order_items (order_id,unit_id,delivery_visit_id,pickup_visit_id,rental_range,occupied_range,rent_paise,deposit_paise) VALUES ($1,$2,$3,$4,$5::tstzrange,$5::tstzrange,$6,$7) RETURNING id",
        )
        .bind(order)
        .bind(unit)
        .bind(delivery)
        .bind(pickup)
        .bind(item_range(item))
        .bind(rent)
        .bind(deposit)
        .fetch_one(&mut *tx)
        .await?;
        rent_total += rent;
        deposit_total += deposit;
        for (component, paise) in [("RENT", rent), ("DEPOSIT", deposit)] {
            sqlx::query("INSERT INTO payment_allocations (payment_id,order_item_id,component,allocated_paise,item_index) VALUES ($1,$2,$3,$4,$5)")
                .bind(payment)
                .bind(item_id)
                .bind(component)
                .bind(paise)
                .bind(i as i32)
                .execute(&mut *tx)
                .await?;
        }
    }
    if rent_total + deposit_total != amount {
        return Err(CheckoutError::PaymentMismatch); // rolls everything back
    }
    sqlx::query("UPDATE payments SET order_id=$2,disposition='CONFIRMED' WHERE id=$1")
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
            ("GATEWAY_CLEARING", amount, 0),
            ("DEFERRED_RENTAL", 0, rent_total),
            ("CUSTOMER_DEPOSIT_LIABILITY", 0, deposit_total),
        ],
    )
    .await?;
    sqlx::query(
        "INSERT INTO money_balances (scope_type,scope_id,funded_paise) VALUES ('PAYMENT',$1,$2)",
    )
    .bind(payment)
    .bind(amount)
    .execute(&mut *tx)
    .await?;
    sqlx::query("INSERT INTO outbox_events (event_type,payload) VALUES ('order.confirmed',$1)")
        .bind(serde_json::json!({"order_id": order, "payment_id": payment}))
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE provider_events SET status='PROCESSED',processed_at=now(),updated_at=now() WHERE provider='gateway' AND event_id=$1")
        .bind(&evidence.provider_event_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok("CONFIRMED".into())
}

/// Full-refund disposition (late capture, any resource unavailable): the
/// captured funds are owed back. Ledger: DR gateway clearing (cash in),
/// CR customer refund payable (obligation). The refund request carries a
/// durable provider command that only the worker dispatches.
async fn full_refund_disposition(
    mut tx: sqlx::Transaction<'_, sqlx::Postgres>,
    session_id: Uuid,
    payment: Uuid,
    amount: i64,
) -> Result<String, CheckoutError> {
    sqlx::query("UPDATE checkout_sessions SET state='REFUND_PENDING' WHERE id=$1")
        .bind(session_id)
        .execute(&mut *tx)
        .await?;
    let business_ref = format!("refund:{payment}:full");
    let refund: Uuid = sqlx::query_scalar(
        "INSERT INTO refund_requests (business_ref,payment_id,amount_paise,reason) VALUES ($1,$2,$3,'LATE_CAPTURE_UNAVAILABLE') ON CONFLICT (business_ref) DO UPDATE SET reason=refund_requests.reason RETURNING id",
    )
    .bind(&business_ref)
    .bind(payment)
    .bind(amount)
    .fetch_one(&mut *tx)
    .await?;
    post_ledger_tx(
        &mut tx,
        &format!("capture-refund:{payment}"),
        &[
            ("GATEWAY_CLEARING", amount, 0),
            ("CUSTOMER_REFUND_PAYABLE", 0, amount),
        ],
    )
    .await?;
    sqlx::query("INSERT INTO money_balances (scope_type,scope_id,funded_paise,reserved_paise) VALUES ('PAYMENT',$1,$2,$2) ON CONFLICT (scope_type,scope_id,component) DO NOTHING")
        .bind(payment)
        .bind(amount)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE payments SET disposition='FULL_REFUND_PENDING' WHERE id=$1")
        .bind(payment)
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO outbox_events (event_type,payload) VALUES ('refund.requested',$1)")
        .bind(serde_json::json!({"refund_id": refund, "payment_id": payment}))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok("FULL_REFUND".into())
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
