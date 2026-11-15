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
    #[error("ORDER_REF_CONFLICT")]
    OrderRefConflict,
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
    #[error("IDEMPOTENCY_CONFLICT")]
    IdempotencyConflict,
    #[error("{0}")]
    Policy(&'static str),
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
pub struct QuoteItem {
    pub unit_id: Uuid,
    pub rental_start: String,
    pub rental_end: String,
    pub delivery_slot_id: Option<Uuid>,
    pub pickup_slot_id: Option<Uuid>,
    /// Client label used only to group this customer's own items into one
    /// physical visit; the server scopes it to the customer (O-04 PROPOSED).
    pub delivery_visit_key: Option<String>,
    pub pickup_visit_key: Option<String>,
    /// Required with a delivery slot; checked against enabled pincodes (BR-32).
    pub delivery_pincode: Option<String>,
}

/// Provisional rounding policies (BR-22: admin-determined, not yet confirmed).
/// Unknown values are refused instead of guessed.
pub fn charge_periods(
    start: chrono::DateTime<chrono::Utc>,
    end: chrono::DateTime<chrono::Utc>,
    policy: &str,
) -> Result<i64, CheckoutError> {
    const DAY: i64 = 86_400;
    let secs = (end - start).num_seconds();
    if secs <= 0 {
        return Err(CheckoutError::Policy("INVALID_RANGE"));
    }
    let periods = match policy {
        "CEIL_DAY" => (secs + DAY - 1) / DAY,
        "FLOOR_DAY" => secs / DAY,
        "NEAREST_DAY" => (secs + DAY / 2) / DAY,
        _ => return Err(CheckoutError::Policy("ROUNDING_POLICY_UNRESOLVED")),
    };
    Ok(periods.max(1))
}

fn parse_instant(text: &str) -> Result<chrono::DateTime<chrono::Utc>, CheckoutError> {
    chrono::DateTime::parse_from_rfc3339(text)
        .map(|d| d.with_timezone(&chrono::Utc))
        .map_err(|_| CheckoutError::Policy("INVALID_RANGE"))
}

/// Server-scoped visit key: the same client label from two customers can never
/// join one reservation (O-04 stays PROPOSED: one visit per customer address).
fn server_visit_key(user: Uuid, kind: &str, slot: Uuid, client_key: &str) -> String {
    let digest =
        sha256(format!("{user}|{kind}|{slot}|{}", client_key.trim().to_lowercase()).as_bytes());
    crate::crypto::to_hex(&digest[..16])
}

struct Policy {
    revision: i32,
    hold_secs: i64,
    horizon_days: i64,
    min_lead_minutes: i64,
    max_rental_days: Option<i64>,
    provisional: bool,
}

async fn load_policy<'e, E: sqlx::PgExecutor<'e>>(exec: E) -> Result<Policy, sqlx::Error> {
    let r = sqlx::query(
        "SELECT revision,hold_secs,horizon_days,min_lead_minutes,max_rental_days,provisional FROM booking_policy",
    )
    .fetch_one(exec)
    .await?;
    Ok(Policy {
        revision: r.get("revision"),
        hold_secs: r.get::<i32, _>("hold_secs") as i64,
        horizon_days: r.get::<i32, _>("horizon_days") as i64,
        min_lead_minutes: r.get::<i32, _>("min_lead_minutes") as i64,
        max_rental_days: r.get::<Option<i32>, _>("max_rental_days").map(i64::from),
        provisional: r.get("provisional"),
    })
}

/// Booking-window and serviceability guards shared by quote and checkout.
async fn check_window<'e, E: sqlx::PgExecutor<'e>>(
    exec: E,
    policy: &Policy,
    start: chrono::DateTime<chrono::Utc>,
    end: chrono::DateTime<chrono::Utc>,
    pincode: Option<&str>,
    needs_delivery: bool,
) -> Result<(), CheckoutError> {
    let now = chrono::Utc::now();
    if end <= start {
        return Err(CheckoutError::Policy("INVALID_RANGE"));
    }
    if start < now + chrono::Duration::minutes(policy.min_lead_minutes) {
        return Err(CheckoutError::Policy("BELOW_MIN_LEAD_TIME"));
    }
    if start > now + chrono::Duration::days(policy.horizon_days) {
        return Err(CheckoutError::Policy("OUTSIDE_BOOKING_HORIZON"));
    }
    if let Some(max) = policy.max_rental_days
        && (end - start) > chrono::Duration::days(max)
    {
        return Err(CheckoutError::Policy("EXCEEDS_MAX_RENTAL"));
    }
    if needs_delivery {
        let ok: bool =
            match pincode {
                Some(code) => sqlx::query_scalar(
                    "SELECT EXISTS(SELECT 1 FROM serviceable_pincodes WHERE pincode=$1 AND active)",
                )
                .bind(code)
                .fetch_one(exec)
                .await?,
                None => false,
            };
        if !ok {
            return Err(CheckoutError::Policy("PINCODE_NOT_SERVICEABLE"));
        }
    }
    Ok(())
}

/// Quote (BR-22..25/32, server-priced): per-item exact elapsed duration under
/// the listing's rounding policy, window/serviceability guards, and an
/// immutable snapshot of terms + policy revisions (BR-48/63).
pub async fn create_quote(
    pool: &PgPool,
    user: Uuid,
    items: &[QuoteItem],
) -> Result<Uuid, CheckoutError> {
    if items.is_empty() {
        return Err(CheckoutError::InvalidState);
    }
    let mut seen = std::collections::HashSet::new();
    if !items.iter().all(|i| seen.insert(i.unit_id)) {
        return Err(CheckoutError::InvalidState); // duplicate unit in one quote
    }
    let policy = load_policy(pool).await?;
    let mut rent = 0i64;
    let mut deposit = 0i64;
    let mut priced = Vec::new();
    for item in items {
        let start = parse_instant(&item.rental_start)?;
        let end = parse_instant(&item.rental_end)?;
        check_window(
            pool,
            &policy,
            start,
            end,
            item.delivery_pincode.as_deref(),
            item.delivery_slot_id.is_some(),
        )
        .await?;
        let row = sqlx::query(
            "SELECT t.revision,t.rent_paise,t.deposit_paise,t.rounding_policy FROM garment_units u JOIN variants v ON v.id=u.variant_id JOIN listing_terms t ON t.listing_id=v.listing_id JOIN listings l ON l.id=t.listing_id AND l.publication_state='ACTIVE' WHERE u.id=$1 ORDER BY t.revision DESC LIMIT 1",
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
        let rounding: String = row.get("rounding_policy");
        let periods = charge_periods(start, end, &rounding)?;
        let item_rent = row.get::<i64, _>("rent_paise") * periods;
        let item_deposit = row.get::<i64, _>("deposit_paise");
        rent += item_rent;
        deposit += item_deposit;
        // P0-01: a selected slot MUST carry a visit key — a garment hold
        // without its capacity hold is a bug, not an option.
        for (slot, kind) in [
            (item.delivery_slot_id, "DELIVERY"),
            (item.pickup_slot_id, "PICKUP"),
        ] {
            let Some(s) = slot else { continue };
            let row = sqlx::query("SELECT kind FROM slot_instances WHERE id=$1")
                .bind(s)
                .fetch_optional(pool)
                .await?
                .ok_or(CheckoutError::Policy("SLOT_INVALID"))?;
            if row.get::<String, _>("kind") != kind {
                return Err(CheckoutError::Policy("SLOT_KIND_MISMATCH"));
            }
        }
        let key = |kind: &str, slot: Option<Uuid>, client: &Option<String>| match (slot, client) {
            (Some(s), Some(c)) => Ok(Some(server_visit_key(user, kind, s, c))),
            (Some(_), _) => Err(CheckoutError::Policy("VISIT_KEY_REQUIRED")),
            _ => Ok(None),
        };
        priced.push(serde_json::json!({
            "unit_id": item.unit_id,
            "rental_start": item.rental_start,
            "rental_end": item.rental_end,
            "delivery_slot_id": item.delivery_slot_id,
            "pickup_slot_id": item.pickup_slot_id,
            "delivery_visit_key": key("DELIVERY", item.delivery_slot_id, &item.delivery_visit_key)?,
            "pickup_visit_key": key("PICKUP", item.pickup_slot_id, &item.pickup_visit_key)?,
            "delivery_pincode": item.delivery_pincode,
            "term_revision": row.get::<i32, _>("revision"),
            "rounding_policy": rounding,
            "periods": periods,
            "policy_revision": policy.revision,
            "policy_provisional": policy.provisional,
            "rent_paise": item_rent,
            "deposit_paise": item_deposit,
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

/// Atomic checkout hold (docs/10 9.1). Inside ONE transaction: lock the quote,
/// re-verify every item against CURRENT terms/commitment/window/pincode (a
/// changed term requires a fresh accepted quote, BR-30/63), then create the
/// session and all holds. Hold length comes from policy (BR-27).
pub async fn create_checkout(
    pool: &PgPool,
    user: Uuid,
    quote: Uuid,
    agreement: Uuid,
) -> Result<Uuid, CheckoutError> {
    let mut tx = pool.begin().await?;
    let row =
        sqlx::query("SELECT items,user_id FROM quotes WHERE id=$1 AND expires_at>now() FOR UPDATE")
            .bind(quote)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(CheckoutError::NotFound)?;
    if row.get::<Uuid, _>("user_id") != user {
        return Err(CheckoutError::Forbidden);
    }
    let items: Vec<serde_json::Value> =
        serde_json::from_value(row.get::<serde_json::Value, _>("items"))
            .map_err(|_| CheckoutError::InvalidState)?;
    let agreement_ok: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM agreement_versions WHERE id=$1 AND kind='CUSTOMER')",
    )
    .bind(agreement)
    .fetch_one(&mut *tx)
    .await?;
    if !agreement_ok {
        return Err(CheckoutError::InvalidState);
    }
    availability::expire_stale(&mut tx).await.map_err(db_err)?;
    let policy = load_policy(&mut *tx).await?;
    let mut slots: Vec<(Uuid, String)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for item in &items {
        let unit: Uuid = item["unit_id"]
            .as_str()
            .and_then(|s| s.parse().ok())
            .ok_or(CheckoutError::InvalidState)?;
        if !seen.insert(unit) {
            return Err(CheckoutError::InvalidState);
        }
        let start = parse_instant(item["rental_start"].as_str().unwrap_or_default())?;
        let end = parse_instant(item["rental_end"].as_str().unwrap_or_default())?;
        check_window(
            &mut *tx,
            &policy,
            start,
            end,
            item["delivery_pincode"].as_str(),
            item["delivery_slot_id"].as_str().is_some(),
        )
        .await?;
        // Current terms must equal the accepted snapshot, and the listing must
        // still be ACTIVE with a commitment covering the whole rental.
        let current = sqlx::query(
            "SELECT t.revision,t.rent_paise,t.deposit_paise,t.rounding_policy,EXISTS(SELECT 1 FROM listing_commitments c WHERE c.listing_id=l.id AND c.state='ACTIVE' AND c.start_at<=$2::timestamptz AND c.end_at>=$3::timestamptz) AS committed FROM garment_units u JOIN variants v ON v.id=u.variant_id JOIN listings l ON l.id=v.listing_id AND l.publication_state='ACTIVE' JOIN listing_terms t ON t.listing_id=l.id WHERE u.id=$1 ORDER BY t.revision DESC LIMIT 1",
        )
        .bind(unit)
        .bind(item["rental_start"].as_str().unwrap_or_default())
        .bind(item["rental_end"].as_str().unwrap_or_default())
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(CheckoutError::Policy("QUOTE_STALE"))?;
        let periods = charge_periods(start, end, &current.get::<String, _>("rounding_policy"))?;
        let unchanged = i64::from(current.get::<i32, _>("revision"))
            == item["term_revision"].as_i64().unwrap_or(-1)
            && current.get::<i64, _>("rent_paise") * periods
                == item["rent_paise"].as_i64().unwrap_or(-1)
            && current.get::<i64, _>("deposit_paise")
                == item["deposit_paise"].as_i64().unwrap_or(-1);
        if !unchanged || !current.get::<bool, _>("committed") {
            return Err(CheckoutError::Policy("QUOTE_STALE"));
        }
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
    let occupied: Vec<(Uuid, String)> = items
        .iter()
        .filter_map(|i| {
            i["unit_id"]
                .as_str()
                .and_then(|s| s.parse().ok())
                .map(|u: Uuid| (u, item_range(i)))
        })
        .collect();
    sqlx::query(
        "INSERT INTO checkout_sessions (id,user_id,quote_id,agreement_version_id,state,hold_expires_at) VALUES ($1,$2,$3,$4,'HELD',now()+make_interval(secs=>$5))",
    )
    .bind(session)
    .bind(user)
    .bind(quote)
    .bind(agreement)
    .bind(policy.hold_secs as f64)
    .execute(&mut *tx)
    .await?;
    availability::hold_resources_tx(&mut tx, &occupied, &slots, session, policy.hold_secs)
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
    // order_ref: full session UUID — collision-resistant (122-bit) and
    // deterministic per session; the disposition guard above ensures a
    // session produces at most one order, so no retry loop is needed.
    let order_ref = format!("DR-{}", session_id);
    let order: Uuid = match sqlx::query_scalar(
        "INSERT INTO orders (order_ref,user_id,checkout_session_id) VALUES ($1,$2,$3) RETURNING id",
    )
    .bind(&order_ref)
    .bind(user)
    .bind(session_id)
    .fetch_one(&mut *tx)
    .await
    {
        Ok(id) => id,
        // Unique violation on order_ref: whole tx rolls back — payment
        // stays undispositioned so the provider event can be retried.
        Err(sqlx::Error::Database(e)) if e.code().as_deref() == Some("23505") => {
            return Err(CheckoutError::OrderRefConflict);
        }
        Err(e) => return Err(CheckoutError::Database(e)),
    };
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
            "INSERT INTO order_items (order_id,unit_id,delivery_visit_id,pickup_visit_id,rental_range,occupied_range,rent_paise,deposit_paise,term_revision) VALUES ($1,$2,$3,$4,$5::tstzrange,$5::tstzrange,$6,$7,$8) RETURNING id",
        )
        .bind(order)
        .bind(unit)
        .bind(delivery)
        .bind(pickup)
        .bind(item_range(item))
        .bind(rent)
        .bind(deposit)
        .bind(item["term_revision"].as_i64().unwrap_or(1) as i32)
        .fetch_one(&mut *tx)
        .await?;
        rent_total += rent;
        deposit_total += deposit;
        for (component, paise) in [("RENT", rent), ("DEPOSIT", deposit)] {
            let alloc: Uuid = sqlx::query_scalar("INSERT INTO payment_allocations (payment_id,order_item_id,component,allocated_paise,item_index) VALUES ($1,$2,$3,$4,$5) RETURNING id")
                .bind(payment)
                .bind(item_id)
                .bind(component)
                .bind(paise)
                .bind(i as i32)
                .fetch_one(&mut *tx)
                .await?;
            // Per-item/component funding limit (one item never funds another).
            sqlx::query("INSERT INTO money_balances (scope_type,scope_id,component,funded_paise) VALUES ('ALLOCATION',$1,$2,$3)")
                .bind(alloc)
                .bind(component)
                .bind(paise)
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
    let hash = refund_hash(payment, amount, None);
    let refund: Uuid = sqlx::query_scalar(
        "INSERT INTO refund_requests (business_ref,payment_id,amount_paise,reason,request_hash) VALUES ($1,$2,$3,'LATE_CAPTURE_UNAVAILABLE',$4) RETURNING id",
    )
    .bind(&business_ref)
    .bind(payment)
    .bind(amount)
    .bind(&hash)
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
    refund_command_tx(&mut tx, refund, payment, amount, &business_ref, &hash).await?;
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

type Tx<'a> = sqlx::Transaction<'a, sqlx::Postgres>;

fn refund_hash(payment: Uuid, amount: i64, item: Option<(Uuid, &str)>) -> Vec<u8> {
    let tag = format!(
        "{payment}|{amount}|{}",
        item.map(|(i, c)| format!("{i}:{c}")).unwrap_or_default()
    );
    sha256(tag.as_bytes()).to_vec()
}

/// Reserve funds under the canonical lock order (docs/10 9.4): payment balance
/// first, then allocation balances sorted by id. Each limit is a conditional
/// UPDATE, so reserved+completed can never exceed funded even under races.
/// `parts` = (allocation id, paise). Returns false when any limit would break.
async fn reserve_balances_tx(
    tx: &mut Tx<'_>,
    payment: Uuid,
    total: i64,
    parts: &[(Uuid, i64)],
) -> Result<bool, sqlx::Error> {
    let ok = sqlx::query("UPDATE money_balances SET reserved_paise=reserved_paise+$2,revision=revision+1 WHERE scope_type='PAYMENT' AND scope_id=$1 AND reserved_paise+completed_paise+$2<=funded_paise")
        .bind(payment)
        .bind(total)
        .execute(&mut **tx)
        .await?
        .rows_affected();
    if ok != 1 {
        return Ok(false);
    }
    let mut sorted = parts.to_vec();
    sorted.sort_by_key(|(id, _)| *id);
    for (alloc, paise) in sorted {
        let ok = sqlx::query("UPDATE money_balances SET reserved_paise=reserved_paise+$2,revision=revision+1 WHERE scope_type='ALLOCATION' AND scope_id=$1 AND reserved_paise+completed_paise+$2<=funded_paise")
            .bind(alloc)
            .bind(paise)
            .execute(&mut **tx)
            .await?
            .rows_affected();
        if ok != 1 {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Durable provider command + worker work item for a refund, created in the
/// SAME transaction as the reservation. Only the worker talks to the gateway.
async fn refund_command_tx(
    tx: &mut Tx<'_>,
    refund: Uuid,
    payment: Uuid,
    amount: i64,
    business_ref: &str,
    hash: &[u8],
) -> Result<(), sqlx::Error> {
    let command: Uuid = sqlx::query_scalar(
        "INSERT INTO provider_commands (provider,operation,business_ref,payload,request_hash) VALUES ('gateway','refund',$1,$2,$3) RETURNING id",
    )
    .bind(business_ref)
    .bind(serde_json::json!({"payment_id": payment, "amount_paise": amount}))
    .bind(hash)
    .fetch_one(&mut **tx)
    .await?;
    sqlx::query("UPDATE refund_requests SET provider_command_id=$2 WHERE id=$1")
        .bind(refund)
        .bind(command)
        .execute(&mut **tx)
        .await?;
    sqlx::query("INSERT INTO outbox_events (event_type,payload) VALUES ('refund.requested',$1)")
        .bind(serde_json::json!({"refund_id": refund}))
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// Staff refund of ONE order item component (RENT or DEPOSIT). `RESERVED` is an
/// internal accounting commitment only - never a bank refund. Idempotent on
/// business_ref: same body replays, a changed body is a conflict.
/// The obligation is posted when reserved: DR the item's liability, CR refund
/// payable; completion later does DR payable / CR gateway clearing.
pub async fn reserve_refund(
    pool: &PgPool,
    payment: Uuid,
    amount: i64,
    business_ref: &str,
    item: (Uuid, &str),
) -> Result<(Uuid, bool), CheckoutError> {
    if amount <= 0 || !matches!(item.1, "RENT" | "DEPOSIT") {
        return Err(CheckoutError::InvalidState);
    }
    let hash = refund_hash(payment, amount, Some(item));
    let mut tx = pool.begin().await?;
    let created: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO refund_requests (business_ref,payment_id,amount_paise,reason,request_hash) VALUES ($1,$2,$3,'REQUESTED',$4) ON CONFLICT (business_ref) DO NOTHING RETURNING id",
    )
    .bind(business_ref)
    .bind(payment)
    .bind(amount)
    .bind(&hash)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(refund) = created else {
        let (id, stored): (Uuid, Option<Vec<u8>>) =
            sqlx::query_as("SELECT id,request_hash FROM refund_requests WHERE business_ref=$1")
                .bind(business_ref)
                .fetch_one(&mut *tx)
                .await?;
        return if stored.as_deref() == Some(&hash[..]) {
            Ok((id, true))
        } else {
            Err(CheckoutError::IdempotencyConflict)
        };
    };
    let alloc: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM payment_allocations WHERE payment_id=$1 AND order_item_id=$2 AND component=$3",
    )
    .bind(payment)
    .bind(item.0)
    .bind(item.1)
    .fetch_optional(&mut *tx)
    .await?;
    let alloc = alloc.ok_or(CheckoutError::NotFound)?;
    if !reserve_balances_tx(&mut tx, payment, amount, &[(alloc, amount)]).await? {
        return Err(CheckoutError::RefundCap); // rolls the whole request back
    }
    sqlx::query("INSERT INTO refund_allocations (refund_request_id,order_item_id,component,paise) VALUES ($1,$2,$3,$4)")
        .bind(refund)
        .bind(item.0)
        .bind(item.1)
        .bind(amount)
        .execute(&mut *tx)
        .await?;
    let liability = if item.1 == "DEPOSIT" {
        "CUSTOMER_DEPOSIT_LIABILITY"
    } else {
        "DEFERRED_RENTAL"
    };
    post_ledger_tx(
        &mut tx,
        &format!("refund-obligation:{refund}"),
        &[
            (liability, amount, 0),
            ("CUSTOMER_REFUND_PAYABLE", 0, amount),
        ],
    )
    .await?;
    refund_command_tx(&mut tx, refund, payment, amount, business_ref, &hash).await?;
    tx.commit().await?;
    Ok((refund, false))
}

/// Cancellation refund of one item (BR-27/50/55): reserves exactly this item's
/// rent and deposit against ITS OWN allocations, so no other item's funds are
/// touched. Called inside the cancellation transaction.
pub async fn reserve_cancellation_refund_tx(
    tx: &mut Tx<'_>,
    payment: Uuid,
    item: Uuid,
    business_ref: &str,
) -> Result<Uuid, CheckoutError> {
    let allocs: Vec<(Uuid, String, i64)> = sqlx::query_as(
        "SELECT id,component,allocated_paise FROM payment_allocations WHERE payment_id=$1 AND order_item_id=$2 ORDER BY id",
    )
    .bind(payment)
    .bind(item)
    .fetch_all(&mut **tx)
    .await?;
    let total: i64 = allocs.iter().map(|(_, _, p)| *p).sum();
    let hash = refund_hash(payment, total, Some((item, "CANCEL")));
    let refund: Uuid = sqlx::query_scalar(
        "INSERT INTO refund_requests (business_ref,payment_id,amount_paise,reason,request_hash) VALUES ($1,$2,$3,'CUSTOMER_CANCELLATION',$4) RETURNING id",
    )
    .bind(business_ref)
    .bind(payment)
    .bind(total)
    .bind(&hash)
    .fetch_one(&mut **tx)
    .await?;
    let parts: Vec<(Uuid, i64)> = allocs.iter().map(|(id, _, p)| (*id, *p)).collect();
    if !reserve_balances_tx(tx, payment, total, &parts).await? {
        return Err(CheckoutError::RefundCap);
    }
    for (_, component, paise) in &allocs {
        sqlx::query("INSERT INTO refund_allocations (refund_request_id,order_item_id,component,paise) VALUES ($1,$2,$3,$4)")
            .bind(refund)
            .bind(item)
            .bind(component)
            .bind(paise)
            .execute(&mut **tx)
            .await?;
    }
    refund_command_tx(tx, refund, payment, total, business_ref, &hash).await?;
    Ok(refund)
}

/// Terminal success: reserved -> completed exactly once (state-guarded), on the
/// payment and every allocation, with the payable cleared against gateway cash.
async fn complete_refund_tx(tx: &mut Tx<'_>, refund: Uuid) -> Result<bool, CheckoutError> {
    let row: Option<(Uuid, i64)> = sqlx::query_as(
        "UPDATE refund_requests SET state='COMPLETED',updated_at=now() WHERE id=$1 AND state IN ('RESERVED','EXECUTING','UNKNOWN') RETURNING payment_id,amount_paise",
    )
    .bind(refund)
    .fetch_optional(&mut **tx)
    .await?;
    let Some((payment, amount)) = row else {
        return Ok(false); // already terminal: no second effect
    };
    sqlx::query("UPDATE money_balances SET reserved_paise=reserved_paise-$2,completed_paise=completed_paise+$2,revision=revision+1 WHERE scope_type='PAYMENT' AND scope_id=$1")
        .bind(payment)
        .bind(amount)
        .execute(&mut **tx)
        .await?;
    let parts: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT pa.id,ra.paise FROM refund_allocations ra JOIN payment_allocations pa ON pa.payment_id=$2 AND pa.order_item_id=ra.order_item_id AND pa.component=ra.component WHERE ra.refund_request_id=$1 ORDER BY pa.id",
    )
    .bind(refund)
    .bind(payment)
    .fetch_all(&mut **tx)
    .await?;
    for (alloc, paise) in parts {
        sqlx::query("UPDATE money_balances SET reserved_paise=reserved_paise-$2,completed_paise=completed_paise+$2,revision=revision+1 WHERE scope_type='ALLOCATION' AND scope_id=$1")
            .bind(alloc)
            .bind(paise)
            .execute(&mut **tx)
            .await?;
    }
    sqlx::query("UPDATE provider_commands SET state='SUCCEEDED',updated_at=now() WHERE id=(SELECT provider_command_id FROM refund_requests WHERE id=$1)")
        .bind(refund)
        .execute(&mut **tx)
        .await?;
    post_ledger_tx(
        tx,
        &format!("refund:{refund}"),
        &[
            ("CUSTOMER_REFUND_PAYABLE", amount, 0),
            ("GATEWAY_CLEARING", 0, amount),
        ],
    )
    .await?;
    sqlx::query("UPDATE payments SET state='REFUNDED' WHERE id=$1 AND state='CAPTURED' AND EXISTS(SELECT 1 FROM money_balances WHERE scope_type='PAYMENT' AND scope_id=$1 AND completed_paise=funded_paise)")
        .bind(payment)
        .execute(&mut **tx)
        .await?;
    Ok(true)
}

/// Verified DEFINITIVE provider failure: release the reservation exactly once.
/// The customer's entitlement (ledger obligation) is unchanged; finance
/// re-requests under a NEW business reference via reconciliation.
async fn fail_refund_tx(tx: &mut Tx<'_>, refund: Uuid, code: &str) -> Result<bool, CheckoutError> {
    let row: Option<(Uuid, i64)> = sqlx::query_as(
        "UPDATE refund_requests SET state='FAILED',last_error=$2,updated_at=now() WHERE id=$1 AND state IN ('RESERVED','EXECUTING','UNKNOWN') RETURNING payment_id,amount_paise",
    )
    .bind(refund)
    .bind(code)
    .fetch_optional(&mut **tx)
    .await?;
    let Some((payment, amount)) = row else {
        return Ok(false);
    };
    sqlx::query("UPDATE money_balances SET reserved_paise=reserved_paise-$2,revision=revision+1 WHERE scope_type='PAYMENT' AND scope_id=$1")
        .bind(payment)
        .bind(amount)
        .execute(&mut **tx)
        .await?;
    let parts: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT pa.id,ra.paise FROM refund_allocations ra JOIN payment_allocations pa ON pa.payment_id=$2 AND pa.order_item_id=ra.order_item_id AND pa.component=ra.component WHERE ra.refund_request_id=$1 ORDER BY pa.id",
    )
    .bind(refund)
    .bind(payment)
    .fetch_all(&mut **tx)
    .await?;
    for (alloc, paise) in parts {
        sqlx::query("UPDATE money_balances SET reserved_paise=reserved_paise-$2,revision=revision+1 WHERE scope_type='ALLOCATION' AND scope_id=$1")
            .bind(alloc)
            .bind(paise)
            .execute(&mut **tx)
            .await?;
    }
    sqlx::query("UPDATE provider_commands SET state='FAILED',last_error=$2,updated_at=now() WHERE id=(SELECT provider_command_id FROM refund_requests WHERE id=$1)")
        .bind(refund)
        .bind(code)
        .execute(&mut **tx)
        .await?;
    Ok(true)
}

async fn reschedule_refund(pool: &PgPool, refund: Uuid, secs: i64) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT INTO outbox_events (event_type,payload,next_attempt_at) VALUES ('refund.requested',$1,now()+make_interval(secs=>$2))")
        .bind(serde_json::json!({"refund_id": refund}))
        .bind(secs as f64)
        .execute(pool)
        .await?;
    Ok(())
}

async fn mark_refund(
    pool: &PgPool,
    refund: Uuid,
    state: &str,
    cmd: &str,
    err: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE refund_requests SET state=$2,attempts=attempts+1,last_error=$3,updated_at=now() WHERE id=$1 AND state NOT IN ('COMPLETED','FAILED')")
        .bind(refund)
        .bind(state)
        .bind(err)
        .execute(pool)
        .await?;
    sqlx::query("UPDATE provider_commands SET state=$2,attempts=attempts+1,last_error=$3,updated_at=now() WHERE id=(SELECT provider_command_id FROM refund_requests WHERE id=$1) AND state NOT IN ('SUCCEEDED','FAILED')")
        .bind(refund)
        .bind(cmd)
        .bind(err)
        .execute(pool)
        .await?;
    Ok(())
}

/// Worker-side refund dispatch with provider-outcome safety.
/// - RESERVED: submit with business_ref as the provider idempotency key.
/// - A transport error / unknown outcome is AMBIGUOUS: state UNKNOWN, the
///   reservation stays, nothing is retried blindly.
/// - EXECUTING/UNKNOWN: reconcile by authoritative lookup first. Only when the
///   provider has no record AND advertises idempotency+lookup is a same-key
///   resend safe; otherwise it stays UNKNOWN on the reconciliation queue.
/// - Pending is accepted-not-complete: re-checked later, never resent.
pub async fn dispatch_refund(
    pool: &PgPool,
    gateway: &dyn dr_integrations::PaymentGateway,
    refund: Uuid,
) -> Result<(), CheckoutError> {
    use dr_integrations::Outcome;
    let Some((state, business_ref, amount)): Option<(String, String, i64)> =
        sqlx::query_as("SELECT state,business_ref,amount_paise FROM refund_requests WHERE id=$1")
            .bind(refund)
            .fetch_optional(pool)
            .await?
    else {
        return Err(CheckoutError::NotFound);
    };
    let reference = format!("refund:{business_ref}");
    let outcome = match state.as_str() {
        "COMPLETED" | "FAILED" => return Ok(()),
        "RESERVED" => {
            mark_refund(pool, refund, "EXECUTING", "SUBMITTING", None).await?;
            gateway
                .refund(&business_ref, amount)
                .await
                .map(|r| r.outcome)
        }
        _ => match gateway.lookup(&reference).await {
            Ok(r) => Ok(r.outcome),
            Err(_) if gateway.capabilities().idempotency && gateway.capabilities().lookup => {
                // Provider has no record we can read: a same-key resend is
                // provider-deduplicated, so it cannot create a second refund.
                gateway
                    .refund(&business_ref, amount)
                    .await
                    .map(|r| r.outcome)
            }
            Err(e) => Err(e),
        },
    };
    match outcome {
        Ok(Outcome::Succeeded) => {
            let mut tx = pool.begin().await?;
            complete_refund_tx(&mut tx, refund).await?;
            tx.commit().await?;
        }
        Ok(Outcome::Failed) => {
            let mut tx = pool.begin().await?;
            fail_refund_tx(&mut tx, refund, "PROVIDER_FAILED").await?;
            tx.commit().await?;
        }
        Ok(Outcome::Pending) => {
            mark_refund(pool, refund, "EXECUTING", "SUBMITTING", None).await?;
            reschedule_refund(pool, refund, 60).await?;
        }
        Ok(Outcome::Unknown) | Err(_) => {
            mark_refund(
                pool,
                refund,
                "UNKNOWN",
                "UNKNOWN",
                Some("PROVIDER_OUTCOME_UNKNOWN"),
            )
            .await?;
            reschedule_refund(pool, refund, 120).await?;
        }
    }
    Ok(())
}

/// Authorized finance intervention: queue a reconciliation pass for a refund
/// that is UNKNOWN/EXECUTING. Never changes money state by itself.
pub async fn request_refund_reconcile(pool: &PgPool, refund: Uuid) -> Result<(), CheckoutError> {
    let ok: bool = sqlx::query_scalar(
        "SELECT state IN ('UNKNOWN','EXECUTING') FROM refund_requests WHERE id=$1",
    )
    .bind(refund)
    .fetch_optional(pool)
    .await?
    .ok_or(CheckoutError::NotFound)?;
    if !ok {
        return Err(CheckoutError::InvalidState);
    }
    reschedule_refund(pool, refund, 0).await?;
    Ok(())
}

/// Reconciliation queue rows (kind, id, reference, state, attempts, error, amount).
pub async fn reconciliation_queue(
    pool: &PgPool,
) -> Result<
    Vec<(
        String,
        Uuid,
        String,
        String,
        i32,
        Option<String>,
        Option<i64>,
    )>,
    CheckoutError,
> {
    Ok(sqlx::query_as(
        "SELECT kind,id,reference,state,attempts,last_error,amount_paise FROM finance_reconciliation_queue ORDER BY updated_at",
    )
    .fetch_all(pool)
    .await?)
}

/// Latest agreement version of a kind — the terms a checkout acceptance
/// references (BR-48/63: the accepted revision stays immutable).
pub async fn current_agreement(
    pool: &PgPool,
    kind: &str,
) -> Result<Option<(Uuid, String)>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id,version FROM agreement_versions WHERE kind=$1 ORDER BY effective_at DESC LIMIT 1",
    )
    .bind(kind)
    .fetch_optional(pool)
    .await
}

/// Checkout session status for client polling: owner-only, server-authoritative
/// state + time (C-2 countdown/polling contract).
pub async fn session_status(
    pool: &PgPool,
    session: Uuid,
    user: Uuid,
) -> Result<Option<serde_json::Value>, CheckoutError> {
    let row = sqlx::query(
        "SELECT cs.state,p.order_id,p.state AS payment_state FROM checkout_sessions cs
         LEFT JOIN payments p ON p.checkout_session_id=cs.id
         WHERE cs.id=$1 AND cs.user_id=$2",
    )
    .bind(session)
    .bind(user)
    .fetch_optional(pool)
    .await?;
    let Some(row) = row else { return Ok(None) };
    Ok(Some(serde_json::json!({
        "session_id": session,
        "state": row.get::<String, _>("state"),
        "order_id": row.get::<Option<Uuid>, _>("order_id"),
        "payment_state": row.get::<Option<String>, _>("payment_state"),
    })))
}
