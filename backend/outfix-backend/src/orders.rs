use crate::error::{ApiError, ApiResult};
use crate::models::{BookingRow, CreateOrder, DepositRow, OrderRow};
use axum::{
    extract::{Path, State},
    Json,
};
use chrono::{Duration, NaiveDate, Utc};
use serde_json::json;
use sha2::Digest;
use sqlx::{PgPool, Row};
use uuid::Uuid;

/// Order number: OUT-YYYYMMDD-<8 hex> (~4.3B suffixes/day).
fn order_number_candidate() -> String {
    format!(
        "OUT-{}-{:08x}",
        Utc::now().format("%Y%m%d"),
        (Uuid::new_v4().as_u128() & 0xffff_ffff) as u32
    )
}

pub async fn create_order(
    State(pool): State<PgPool>,
    Json(body): Json<CreateOrder>,
) -> ApiResult<Json<serde_json::Value>> {
    // validation
    if body.items.is_empty() || body.items.len() > 10 {
        return Err(ApiError::bad_request("order must contain 1-10 items"));
    }
    if body.customer_name.trim().is_empty() || body.phone.trim().len() < 8 {
        return Err(ApiError::bad_request(
            "customer name and phone are required",
        ));
    }
    if ![4, 8].contains(&body.rental_days) {
        return Err(ApiError::bad_request("rental_days must be 4 or 8"));
    }
    if body.event_date < Utc::now().date_naive() + Duration::days(2) {
        return Err(ApiError::bad_request(
            "event date must be at least 2 days ahead",
        ));
    }
    let phone = body.phone.trim().to_string();
    // rate limit: max 5 orders per phone per hour
    let recent: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM orders o JOIN users u ON u.id=o.customer_id
         WHERE u.phone=$1 AND o.created_at > now() - interval '1 hour'",
    )
    .bind(&phone)
    .fetch_one(&pool)
    .await?;
    if recent >= 5 {
        return Err(ApiError::conflict(
            "too many orders from this phone — try again later",
        ));
    }
    let email = body
        .email
        .clone()
        .filter(|e| !e.trim().is_empty())
        .unwrap_or_else(|| format!("{phone}@guest.outfix.local"));

    // Provision/find guest user + address (demo checkout — no real auth)
    let user_id: Uuid = sqlx::query_scalar(
        "INSERT INTO users (email,phone,password_hash,full_name,role)
         VALUES ($1,$2,'GUEST',$3,'CUSTOMER')
         ON CONFLICT (phone) DO UPDATE SET full_name=EXCLUDED.full_name
         RETURNING id",
    )
    .bind(&email)
    .bind(&phone)
    .bind(body.customer_name.trim())
    .fetch_one(&pool)
    .await?;
    let addr_id: Uuid = sqlx::query_scalar(
        "INSERT INTO user_addresses (user_id,recipient_name,phone,street_address,city,state,pincode,is_default)
         VALUES ($1,$2,$3,$4,$5,$6,$7,true) RETURNING id",
    )
    .bind(user_id)
    .bind(body.customer_name.trim())
    .bind(&phone)
    .bind(body.address.trim())
    .bind(body.city.trim())
    .bind(body.state.clone().unwrap_or_default())
    .bind(body.pincode.clone().unwrap_or_default())
    .fetch_one(&pool)
    .await?;

    let mut tx = pool.begin().await?;

    // Validate outfits + pick inventory units
    #[allow(dead_code)]
    struct Line {
        outfit_id: Uuid,
        name: String,
        unit_id: Uuid,
        size: String,
        price_paise: i64,
        deposit_paise: i64,
    }
    let mut lines = Vec::new();
    let mut subtotal = 0i64;
    let mut deposit_total = 0i64;
    for item in &body.items {
        let outfit = sqlx::query(
            "SELECT id,name,status,rental_price_4day_paise,rental_price_8day_paise,security_deposit_paise
             FROM outfits WHERE id=$1",
        )
        .bind(item.outfit_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| ApiError::bad_request(format!("unknown outfit {}", item.outfit_id)))?;
        if outfit.get::<String, _>("status") != "PUBLISHED" {
            return Err(ApiError::conflict("outfit is not available for rent"));
        }
        let price: i64 = if body.rental_days == 4 {
            outfit.get("rental_price_4day_paise")
        } else {
            outfit.get("rental_price_8day_paise")
        };
        let dep: i64 = outfit.get("security_deposit_paise");
        let unit_id: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM inventory_units
             WHERE outfit_id=$1 AND size_label=$2 AND lifecycle_status='AVAILABLE'
             ORDER BY total_rentals_count LIMIT 1 FOR UPDATE SKIP LOCKED",
        )
        .bind(item.outfit_id)
        .bind(item.size.trim())
        .fetch_optional(&mut *tx)
        .await?;
        let unit_id = unit_id.ok_or_else(|| {
            ApiError::conflict(format!(
                "size {} is not available for this outfit",
                item.size
            ))
        })?;
        subtotal += price;
        deposit_total += dep;
        lines.push(Line {
            outfit_id: item.outfit_id,
            name: outfit.get("name"),
            unit_id,
            size: item.size.trim().to_string(),
            price_paise: price,
            deposit_paise: dep,
        });
    }

    // coupon validation (optional) — subtotal now known
    let mut discount_paise = 0i64;
    let mut coupon_code_used: Option<String> = None;
    if let Some(raw) = body
        .coupon_code
        .as_deref()
        .map(|c| c.trim().to_uppercase())
        .filter(|c| !c.is_empty())
    {
        let row = sqlx::query(
            "SELECT id,discount_type,discount_value,min_order_paise,max_discount_paise,current_uses_count,total_usage_limit,is_active,valid_from,valid_until
             FROM coupons WHERE code=$1 FOR UPDATE",
        ).bind(&raw).fetch_optional(&mut *tx).await?
         .ok_or_else(|| ApiError::bad_request("invalid coupon code"))?;
        let today = Utc::now().date_naive();
        if !row.get::<bool, _>("is_active")
            || today < row.get::<NaiveDate, _>("valid_from")
            || today > row.get::<NaiveDate, _>("valid_until")
            || row.get::<i32, _>("current_uses_count") >= row.get::<i32, _>("total_usage_limit")
        {
            return Err(ApiError::bad_request("coupon is not valid"));
        }
        if subtotal < row.get::<i64, _>("min_order_paise") {
            return Err(ApiError::bad_request("order below coupon minimum"));
        }
        discount_paise = match row.get::<String, _>("discount_type").as_str() {
            "PERCENTAGE" => subtotal * i64::from(row.get::<i32, _>("discount_value")) / 100,
            "FLAT_AMOUNT" => i64::from(row.get::<i32, _>("discount_value")),
            "WAIVE_DEPOSIT" => 0,
            _ => 0,
        };
        if let Some(cap) = row.get::<Option<i64>, _>("max_discount_paise") {
            discount_paise = discount_paise.min(cap);
        }
        discount_paise = discount_paise.min(subtotal);
        coupon_code_used = Some(raw);
        sqlx::query("UPDATE coupons SET current_uses_count=current_uses_count+1 WHERE id=$1")
            .bind(row.get::<Uuid, _>("id"))
            .execute(&mut *tx)
            .await?;
    }

    let payment_method = body
        .payment_method
        .clone()
        .unwrap_or_else(|| "DEMO_UPI".to_string());
    // order access token (returned once, stored hashed)
    let access_token = format!("outfix_ot_{}", uuid::Uuid::new_v4().simple());
    let token_hash = format!("{:x}", sha2::Sha256::digest(access_token.as_bytes()));
    // order tokens expire — enforced server-side on every read
    let token_expires = Utc::now() + Duration::days(180);
    // order number: date prefix + 8 hex chars of UUID entropy (~4.3B/day).
    // ON CONFLICT DO NOTHING keeps the tx alive on a unique collision so we
    // can retry with a fresh number; exhaustion returns Err and the whole
    // transaction (unit holds, coupon use) rolls back — no partial order.
    let mut order_id: Option<Uuid> = None;
    let mut order_number = String::new();
    for _ in 0..8 {
        let candidate = order_number_candidate();
        let inserted: Option<Uuid> = sqlx::query_scalar(
            "INSERT INTO orders (order_number,customer_id,shipping_address_id,subtotal_rental_paise,
                security_deposit_total_paise,discount_paise,grand_total_paise,payment_method,payment_status,order_status,access_token_hash,access_token_expires_at)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,'PAID','CONFIRMED',$9,$10)
             ON CONFLICT (order_number) DO NOTHING RETURNING id",
        )
        .bind(&candidate)
        .bind(user_id)
        .bind(addr_id)
        .bind(subtotal)
        .bind(deposit_total)
        .bind(discount_paise)
        .bind(subtotal - discount_paise + deposit_total)
        .bind(&payment_method)
        .bind(&token_hash)
        .bind(token_expires)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(id) = inserted {
            order_id = Some(id);
            order_number = candidate;
            break;
        }
    }
    let order_id = order_id.ok_or_else(|| {
        ApiError::new(
            axum::http::StatusCode::SERVICE_UNAVAILABLE,
            "ORDER_NUMBER_EXHAUSTED",
            "order number allocation failed",
        )
    })?;

    // booking window per policy: dispatch 2d before event, deliver 1d before,
    // pickup 1d after event end; dry-clean release +3d
    let event = body.event_date;
    let end = event + Duration::days(body.rental_days as i64 - 1);
    let dispatch = event - Duration::days(2);
    let delivery = event - Duration::days(1);
    let pickup = end + Duration::days(1);
    let release = pickup + Duration::days(3);
    let range = format!("[{event},{release})");

    let mut booking_ids = Vec::new();
    for l in &lines {
        let bid: Uuid = sqlx::query_scalar(
            "INSERT INTO rental_bookings (inventory_unit_id,order_id,user_id,rental_duration_days,
                event_date,dispatch_date,delivery_date,return_pickup_date,dry_clean_release_date,
                booking_date_range,booking_status)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10::daterange,'CONFIRMED') RETURNING id",
        )
        .bind(l.unit_id)
        .bind(order_id)
        .bind(user_id)
        .bind(body.rental_days)
        .bind(event)
        .bind(dispatch)
        .bind(delivery)
        .bind(pickup)
        .bind(release)
        .bind(&range)
        .fetch_one(&mut *tx)
        .await?;
        booking_ids.push((bid, l));
        sqlx::query(
            "UPDATE inventory_units SET lifecycle_status='RESERVED',total_rentals_count=total_rentals_count+1 WHERE id=$1",
        )
        .bind(l.unit_id)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO security_deposits (order_id,booking_id,user_id,amount_held_paise)
             VALUES ($1,$2,$3,$4)",
        )
        .bind(order_id)
        .bind(bid)
        .bind(user_id)
        .bind(l.deposit_paise)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    Ok(Json(json!({
        "order_id": order_id,
        "order_number": order_number,
        "subtotal_paise": subtotal,
        "deposit_paise": deposit_total,
        "grand_total_paise": subtotal - discount_paise + deposit_total,
        "discount_paise": discount_paise,
        "coupon_code": coupon_code_used,
        "access_token": access_token,
        "payment_status": "PAID",
        "demo": true,
    })))
}

fn token_hash(t: &str) -> String {
    format!("{:x}", sha2::Sha256::digest(t.as_bytes()))
}

fn order_token_from(req: &axum::http::Request<axum::body::Body>) -> String {
    req.headers()
        .get("x-order-token")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string()
}

pub async fn order_detail(
    State(pool): State<PgPool>,
    Path(id): Path<Uuid>,
    req: axum::http::Request<axum::body::Body>,
) -> ApiResult<Json<serde_json::Value>> {
    let token = order_token_from(&req);
    let row = sqlx::query(
        "SELECT o.id,o.order_number,u.full_name AS customer_name,u.phone,
            o.subtotal_rental_paise,o.security_deposit_total_paise,o.discount_paise,o.delivery_fee_paise,
            o.grand_total_paise,o.payment_method,o.payment_status,o.order_status,
            a.street_address AS address,a.city,o.created_at,o.access_token_hash,o.access_token_expires_at
         FROM orders o
         JOIN users u ON u.id=o.customer_id
         JOIN user_addresses a ON a.id=o.shipping_address_id
         WHERE o.id=$1",
    )
    .bind(id)
    .fetch_optional(&pool)
    .await?
    .ok_or_else(ApiError::not_found)?;
    // PII gate: valid hash AND unexpired token required. NULL hash or
    // expired token denies detail with a generic 404.
    let stored: Option<String> = row.get("access_token_hash");
    let expires: Option<chrono::DateTime<Utc>> =
        row.try_get("access_token_expires_at").ok().flatten();
    let valid = matches!(stored.as_deref(), Some(h) if h == token_hash(&token))
        && expires.is_some_and(|e| e > Utc::now());
    if !valid {
        return Err(ApiError::not_found());
    }

    let order = OrderRow {
        id: row.get("id"),
        order_number: row.get("order_number"),
        customer_name: row.get("customer_name"),
        phone: row.get("phone"),
        subtotal_rental_paise: row.get("subtotal_rental_paise"),
        security_deposit_total_paise: row.get("security_deposit_total_paise"),
        discount_paise: row.get("discount_paise"),
        delivery_fee_paise: row.get("delivery_fee_paise"),
        grand_total_paise: row.get("grand_total_paise"),
        payment_method: row.get("payment_method"),
        payment_status: row.get("payment_status"),
        order_status: row.get("order_status"),
        address: row.get("address"),
        city: row.get::<Option<String>, _>("city"),
        created_at: row.get("created_at"),
    };

    let items: Vec<BookingRow> = sqlx::query_as(
        "SELECT rb.id,rb.inventory_unit_id AS outfit_id,op.name AS outfit_name,
            iu.size_label,rb.event_date,rb.dispatch_date,rb.delivery_date,rb.return_pickup_date,
            rb.booking_status,rb.created_at
         FROM rental_bookings rb
         JOIN inventory_units iu ON iu.id=rb.inventory_unit_id
         JOIN outfits op ON op.id=iu.outfit_id
         WHERE rb.order_id=$1 ORDER BY rb.created_at",
    )
    .bind(id)
    .fetch_all(&pool)
    .await?;

    let deposits: Vec<DepositRow> = sqlx::query_as(
        "SELECT id,order_id,booking_id,amount_held_paise,damage_deductions_paise,
            late_delay_deductions_paise,amount_refunded_paise,deduction_reason,refund_status,
            refund_mode,refunded_at,created_at
         FROM security_deposits WHERE order_id=$1",
    )
    .bind(id)
    .fetch_all(&pool)
    .await?;

    let shipments: Vec<serde_json::Value> = sqlx::query(
        "SELECT direction,courier_partner,waybill_number,current_status,scheduled_date,actual_delivered_at
         FROM logistics_shipments WHERE order_id=$1 ORDER BY created_at",
    )
    .bind(id).fetch_all(&pool).await?
    .iter().map(|r| json!({
        "direction": r.get::<String,_>("direction"), "courier": r.get::<String,_>("courier_partner"),
        "waybill": r.get::<Option<String>,_>("waybill_number"), "status": r.get::<String,_>("current_status"),
        "scheduled": r.get::<NaiveDate,_>("scheduled_date"),
        "delivered_at": r.get::<Option<chrono::DateTime<Utc>>,_>("actual_delivered_at"),
    })).collect();
    let mut v = serde_json::to_value(&order)?;
    v["items"] = serde_json::to_value(&items)?;
    v["deposits"] = serde_json::to_value(&deposits)?;
    v["shipments"] = serde_json::to_value(&shipments)?;
    Ok(Json(v))
}

#[derive(serde::Deserialize)]
pub struct OrderLookupRequest {
    pub number: String,
    pub phone: String,
}

/// Order recovery. Ownership proof (verified OTP or authenticated customer
/// session) is REQUIRED before an access token may be issued — neither
/// provider exists in this backend yet, so recovery fails closed for every
/// caller. The response is constant regardless of whether the order exists,
/// so the endpoint cannot be used for order-number/phone enumeration.
pub async fn order_lookup(
    State(_pool): State<PgPool>,
    Json(body): Json<OrderLookupRequest>,
) -> ApiResult<Json<serde_json::Value>> {
    // normalize + validate inputs (values are never used for lookup — the
    // response is constant — but malformed requests are still rejected)
    let number = body.number.trim();
    let phone = body.phone.trim();
    if number.is_empty() || number.len() > 64 || phone.len() < 8 || phone.len() > 20 {
        return Err(ApiError::bad_request("invalid lookup request"));
    }
    // bounded per-key limiter: at most 10k tracked keys, 1h window per key
    static LOOKUP_ATTEMPTS: std::sync::OnceLock<
        tokio::sync::Mutex<std::collections::HashMap<String, (u32, std::time::Instant)>>,
    > = std::sync::OnceLock::new();
    let attempts =
        LOOKUP_ATTEMPTS.get_or_init(|| tokio::sync::Mutex::new(std::collections::HashMap::new()));
    {
        let mut m = attempts.lock().await;
        if m.len() > 10_000 {
            m.retain(|_, (_, t)| t.elapsed().as_secs() < 3600);
            if m.len() > 10_000 {
                m.clear();
            }
        }
        let e = m
            .entry("lookup".to_string())
            .or_insert((0, std::time::Instant::now()));
        if e.1.elapsed().as_secs() > 3600 {
            *e = (0, std::time::Instant::now());
        }
        e.0 += 1;
        if e.0 > 10 {
            return Err(ApiError::conflict("too many lookups — try again later"));
        }
    }
    Err(ApiError::new(
        axum::http::StatusCode::SERVICE_UNAVAILABLE,
        "ORDER_RECOVERY_UNAVAILABLE",
        "order recovery is not available — use your order access link or contact support",
    ))
}

pub async fn cancel_own_order(
    State(pool): State<PgPool>,
    Path(id): Path<Uuid>,
    req: axum::http::Request<axum::body::Body>,
) -> ApiResult<Json<serde_json::Value>> {
    let token = req
        .headers()
        .get("x-order-token")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    if token.is_empty() {
        return Err(ApiError::not_found());
    }
    let mut tx = pool.begin().await?;
    let row = sqlx::query(
        "SELECT o.order_status,o.access_token_hash FROM orders o WHERE o.id=$1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(ApiError::not_found)?;
    let stored: Option<String> = row.get("access_token_hash");
    let expires: Option<chrono::DateTime<Utc>> =
        row.try_get("access_token_expires_at").ok().flatten();
    let valid = matches!(stored.as_deref(), Some(h) if h == token_hash(&token))
        && expires.is_some_and(|e| e > Utc::now());
    if !valid {
        return Err(ApiError::not_found());
    }
    match stored {
        Some(h) if h == token_hash(&token) => {}
        _ => return Err(ApiError::not_found()),
    }
    let status: String = row.get("order_status");
    if status != "CONFIRMED" {
        return Err(ApiError::conflict(format!(
            "cannot cancel order in {status} state"
        )));
    }
    sqlx::query("UPDATE orders SET order_status='CANCELLED' WHERE id=$1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE rental_bookings SET booking_status='CANCELLED' WHERE order_id=$1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE security_deposits SET refund_status='REFUND_QUEUED' WHERE order_id=$1 AND refund_status='HELD'").bind(id).execute(&mut *tx).await?;
    sqlx::query(
        "UPDATE inventory_units iu SET lifecycle_status='AVAILABLE'
         FROM rental_bookings rb WHERE rb.order_id=$1 AND iu.id=rb.inventory_unit_id AND iu.lifecycle_status='RESERVED'",
    ).bind(id).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(Json(json!({"id": id, "status": "CANCELLED"})))
}

pub async fn validate_coupon(
    State(pool): State<PgPool>,
    Json(body): Json<serde_json::Value>,
) -> ApiResult<Json<serde_json::Value>> {
    let code = body
        .get("code")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_uppercase();
    let subtotal: i64 = body
        .get("subtotal_paise")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    if code.is_empty() {
        return Err(ApiError::bad_request("code required"));
    }
    let row = sqlx::query(
        "SELECT discount_type,discount_value,min_order_paise,max_discount_paise,current_uses_count,total_usage_limit,is_active,valid_from,valid_until
         FROM coupons WHERE code=$1",
    ).bind(&code).fetch_optional(&pool).await?
     .ok_or_else(|| ApiError::bad_request("invalid coupon code"))?;
    let today = Utc::now().date_naive();
    if !row.get::<bool, _>("is_active")
        || today < row.get::<NaiveDate, _>("valid_from")
        || today > row.get::<NaiveDate, _>("valid_until")
        || row.get::<i32, _>("current_uses_count") >= row.get::<i32, _>("total_usage_limit")
    {
        return Err(ApiError::bad_request("coupon is not valid"));
    }
    if subtotal < row.get::<i64, _>("min_order_paise") {
        return Err(ApiError::bad_request("order below coupon minimum"));
    }
    let mut disc = match row.get::<String, _>("discount_type").as_str() {
        "PERCENTAGE" => subtotal * i64::from(row.get::<i32, _>("discount_value")) / 100,
        "FLAT_AMOUNT" => i64::from(row.get::<i32, _>("discount_value")),
        _ => 0,
    };
    if let Some(cap) = row.get::<Option<i64>, _>("max_discount_paise") {
        disc = disc.min(cap);
    }
    disc = disc.min(subtotal);
    Ok(Json(
        json!({"code": code, "discount_paise": disc, "discount_type": row.get::<String,_>("discount_type")}),
    ))
}

pub async fn submit_review(
    State(pool): State<PgPool>,
    Json(body): Json<serde_json::Value>,
) -> ApiResult<Json<serde_json::Value>> {
    let order_id = body
        .get("order_id")
        .and_then(|v| v.as_str())
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or_else(|| ApiError::bad_request("order_id required"))?;
    let phone = body
        .get("phone")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let rating = body.get("rating").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
    if phone.len() < 8 || !(1..=5).contains(&rating) {
        return Err(ApiError::bad_request("phone and rating 1-5 required"));
    }
    let row = sqlx::query(
        "SELECT o.order_status,u.id AS user_id,u.phone,rb.id AS booking_id,iu.outfit_id
         FROM orders o JOIN users u ON u.id=o.customer_id
         JOIN rental_bookings rb ON rb.order_id=o.id
         JOIN inventory_units iu ON iu.id=rb.inventory_unit_id
         WHERE o.id=$1 LIMIT 1",
    )
    .bind(order_id)
    .fetch_optional(&pool)
    .await?
    .ok_or_else(ApiError::not_found)?;
    if row.get::<String, _>("phone") != phone {
        return Err(ApiError::unauthorized());
    }
    if row.get::<String, _>("order_status") != "COMPLETED" {
        return Err(ApiError::conflict("reviews open after order completion"));
    }
    let rid: Uuid = sqlx::query_scalar(
        "INSERT INTO reviews (outfit_id,user_id,booking_id,rating,review_title,review_body,occasion_type,fit_feedback,is_published)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,false) RETURNING id",
    ).bind(row.get::<Uuid,_>("outfit_id")).bind(row.get::<Uuid,_>("user_id"))
     .bind(row.get::<Uuid,_>("booking_id")).bind(rating)
     .bind(body.get("title").and_then(|v| v.as_str()))
     .bind(body.get("body").and_then(|v| v.as_str()))
     .bind(body.get("occasion").and_then(|v| v.as_str()))
     .bind(body.get("fit").and_then(|v| v.as_str()))
     .fetch_one(&pool).await?;
    Ok(Json(json!({"id": rid, "status": "pending moderation"})))
}

#[cfg(test)]
mod access_tests {
    #[test]
    fn order_number_entropy() {
        let a = super::order_number_candidate();
        let b = super::order_number_candidate();
        assert_ne!(a, b);
        assert!(a.starts_with("OUT-"));
        let suffix = a.rsplit('-').next().unwrap();
        assert_eq!(suffix.len(), 8);
        assert!(suffix.chars().all(|c| c.is_ascii_hexdigit()));
    }

    use super::*;
    use axum::body::Body;
    use axum::http::Request;

    async fn test_pool() -> Option<PgPool> {
        let url = std::env::var("DATABASE_URL_TEST").ok()?;
        let p = sqlx::postgres::PgPoolOptions::new()
            .max_connections(2)
            .connect(&url)
            .await
            .ok()?;
        sqlx::migrate!("../../db/outfix-migrations")
            .run(&p)
            .await
            .ok()?;
        Some(p)
    }

    fn req_with_token(token: Option<&str>) -> Request<Body> {
        let mut b = Request::builder().method("GET").uri("/x");
        if let Some(t) = token {
            b = b.header("x-order-token", t);
        }
        b.body(Body::empty()).unwrap()
    }

    fn th(t: &str) -> String {
        token_hash(t)
    }

    struct Fx {
        order_id: Uuid,
        legacy_id: Uuid,
        token: String,
    }

    async fn fixture(pool: &PgPool) -> Fx {
        let n = Uuid::new_v4().simple().to_string();
        let uid: Uuid = sqlx::query_scalar(
            "INSERT INTO users (email,phone,password_hash,full_name) VALUES ($1,$2,'x','T') RETURNING id",
        ).bind(format!("t{n}@x.com")).bind(format!("9{}", &n[..9])).fetch_one(pool).await.unwrap();
        let aid: Uuid = sqlx::query_scalar(
            "INSERT INTO user_addresses (user_id,recipient_name,phone,street_address,city,state,pincode,is_default) VALUES ($1,'T','9','1 St','Delhi','DL','110001',true) RETURNING id",
        ).bind(uid).fetch_one(pool).await.unwrap();
        let cid: Uuid =
            sqlx::query_scalar("INSERT INTO categories (name,slug) VALUES ($1,$2) RETURNING id")
                .bind(format!("Cat{n}"))
                .bind(format!("cat-{n}"))
                .fetch_one(pool)
                .await
                .unwrap();
        let _oid: Uuid = sqlx::query_scalar(
            "INSERT INTO outfits (category_id,name,slug,sku_code,gender,rental_price_4day_paise,rental_price_8day_paise,retail_price_paise,security_deposit_paise,status) VALUES ($1,'TO',$2,$3,'Womens',10000,15000,50000,5000,'PUBLISHED') RETURNING id",
        ).bind(cid).bind(format!("to-{n}")).bind(format!("sku-{n}")).fetch_one(pool).await.unwrap();
        let mk = |hash: Option<String>, suffix: String| {
            let pool = pool.clone();
            let (uid, aid, n) = (uid, aid, n.clone());
            async move {
                sqlx::query_scalar::<_, Uuid>(
                    "INSERT INTO orders (order_number,customer_id,shipping_address_id,subtotal_rental_paise,security_deposit_total_paise,grand_total_paise,payment_method,payment_status,order_status,access_token_hash,access_token_expires_at) VALUES ($1,$2,$3,10000,5000,15000,'DEMO','PAID','CONFIRMED',$4,now()+interval '180 days') RETURNING id",
                ).bind(format!("TST-{n}-{suffix}")).bind(uid).bind(aid).bind(hash).fetch_one(&pool).await.unwrap()
            }
        };
        let token = format!("outfix_ot_{}", Uuid::new_v4().simple());
        let order_id = mk(Some(th(&token)), "a".to_string()).await;
        let legacy_id = mk(None, "b".to_string()).await;
        Fx {
            order_id,
            legacy_id,
            token,
        }
    }

    #[tokio::test]
    async fn detail_requires_token_and_denies_legacy() {
        let Some(pool) = test_pool().await else {
            eprintln!("skip: DATABASE_URL_TEST");
            return;
        };
        let fx = fixture(&pool).await;
        let st = State(pool.clone());
        assert!(
            order_detail(st.clone(), Path(fx.order_id), req_with_token(None))
                .await
                .is_err()
        );
        assert!(order_detail(
            st.clone(),
            Path(fx.order_id),
            req_with_token(Some("outfix_ot_wrong"))
        )
        .await
        .is_err());
        assert!(order_detail(
            st.clone(),
            Path(fx.order_id),
            req_with_token(Some(&fx.token))
        )
        .await
        .is_ok());
        // legacy NULL-hash order: denied even with a valid-format token
        assert!(order_detail(
            st.clone(),
            Path(fx.legacy_id),
            req_with_token(Some(&fx.token))
        )
        .await
        .is_err());
        // query param must not authenticate — header only
        let r = order_detail(
            st.clone(),
            Path(fx.order_id),
            Request::builder()
                .method("GET")
                .uri(format!("/x?access_token={}", fx.token))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert!(r.is_err());
    }

    #[tokio::test]
    async fn cancel_requires_valid_token() {
        let Some(pool) = test_pool().await else {
            eprintln!("skip: DATABASE_URL_TEST");
            return;
        };
        let fx = fixture(&pool).await;
        let st = State(pool.clone());
        assert!(
            cancel_own_order(st.clone(), Path(fx.order_id), req_with_token(None))
                .await
                .is_err()
        );
        assert!(
            cancel_own_order(st.clone(), Path(fx.order_id), req_with_token(Some("bad")))
                .await
                .is_err()
        );
        assert!(cancel_own_order(
            st.clone(),
            Path(fx.legacy_id),
            req_with_token(Some(&fx.token))
        )
        .await
        .is_err());
    }
}
