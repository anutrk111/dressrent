use crate::error::{ApiError, ApiResult};
use crate::models::*;
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use axum::{
    extract::{Path, Query, Request, State},
    http::header,
    middleware::{self, Next},
    response::Response,
    Extension, Json,
};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgPool, Row};
use uuid::Uuid;

async fn audit<'a, E>(
    ex: E,
    actor: &str,
    action: &str,
    entity: &str,
    id: &str,
    detail: serde_json::Value,
) -> Result<(), ApiError>
where
    E: sqlx::Executor<'a, Database = sqlx::Postgres>,
{
    sqlx::query(
        "INSERT INTO admin_audit_log (actor,action,entity_type,entity_id,detail) VALUES ($5,$1,$2,$3,$4)",
    )
    .bind(action).bind(entity).bind(id).bind(detail).bind(actor)
    .execute(ex).await?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Claims {
    sub: String,
    exp: usize,
    iat: usize,
}

fn jwt_secret() -> Vec<u8> {
    std::env::var("JWT_SECRET")
        .expect("JWT_SECRET required")
        .into_bytes()
}

fn sign_token(login_id: &str) -> String {
    let now = Utc::now().timestamp() as usize;
    let claims = Claims {
        sub: login_id.into(),
        iat: now,
        exp: now + 12 * 3600,
    };
    encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(&jwt_secret()),
    )
    .unwrap()
}

/// Layered login throttling, DB-backed so counters are shared across
/// instances. Buckets: pair:{ip}:{login} (5/15m), src:{ip} (30/15m),
/// acct:{login} (50/15m global ceiling). Per-pair lockout means an
/// attacker cannot lock a known account for other sources.
const LOGIN_WINDOW_SECS: i64 = 900;

/// Resolve the client IP for throttling. X-Forwarded-For is honored ONLY
/// when the socket peer is in OUTFIX_TRUSTED_PROXIES (comma-separated IPs).
/// The chain is walked right-to-left skipping trusted hops; the first
/// non-trusted valid IP is the client. Malformed/oversized headers and
/// absent config fall back to the peer address. Never trusts arbitrary
/// first/last values.
fn trusted_proxies() -> &'static Vec<std::net::IpAddr> {
    static TP: std::sync::OnceLock<Vec<std::net::IpAddr>> = std::sync::OnceLock::new();
    TP.get_or_init(|| {
        std::env::var("OUTFIX_TRUSTED_PROXIES")
            .unwrap_or_default()
            .split(',')
            .filter_map(|s| s.trim().parse::<std::net::IpAddr>().ok())
            .collect()
    })
}

/// Pure proxy-chain resolver: peer must be trusted for XFF to count;
/// walk right-to-left skipping trusted hops; first non-trusted valid IP
/// wins; any malformed/oversized input falls back to peer.
fn resolve_client_ip(
    peer: std::net::IpAddr,
    xff: Option<&str>,
    trusted: &[std::net::IpAddr],
) -> std::net::IpAddr {
    if !trusted.contains(&peer) {
        return peer;
    }
    let Some(raw) = xff else { return peer };
    if raw.len() > 512 {
        return peer;
    }
    for part in raw.split(',').rev() {
        let Ok(ip) = part.trim().parse::<std::net::IpAddr>() else {
            return peer;
        };
        if !trusted.contains(&ip) {
            return ip;
        }
    }
    peer
}

fn client_ip(peer: std::net::IpAddr, headers: &axum::http::HeaderMap) -> String {
    let xff = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok());
    resolve_client_ip(peer, xff, trusted_proxies()).to_string()
}

async fn throttle_buckets(pool: &PgPool, buckets: &[String], limit: i64) -> ApiResult<()> {
    // opportunistic cleanup of expired windows keeps storage bounded
    let _ = sqlx::query(
        "DELETE FROM admin_login_attempts WHERE window_start < now() - interval '1 hour'",
    )
    .execute(pool)
    .await;
    for b in buckets {
        let row =
            sqlx::query("SELECT fails, window_start FROM admin_login_attempts WHERE bucket=$1")
                .bind(b)
                .fetch_optional(pool)
                .await?;
        let blocked = match row {
            Some(r) => {
                let fails: i32 = r.get("fails");
                let start: chrono::DateTime<Utc> = r.get("window_start");
                if (Utc::now() - start).num_seconds() < LOGIN_WINDOW_SECS {
                    fails >= limit as i32
                } else {
                    false
                }
            }
            None => false,
        };
        if blocked {
            return Err(ApiError::conflict(
                "too many failed attempts — try again later",
            ));
        }
    }
    Ok(())
}

async fn throttle_record(pool: &PgPool, buckets: &[String]) {
    for b in buckets {
        let _ = sqlx::query(
            "INSERT INTO admin_login_attempts (bucket, fails, window_start) VALUES ($1,1,now())
             ON CONFLICT (bucket) DO UPDATE SET
               fails = CASE WHEN admin_login_attempts.window_start < now() - make_interval(secs => $2)
                            THEN 1 ELSE admin_login_attempts.fails + 1 END,
               window_start = CASE WHEN admin_login_attempts.window_start < now() - make_interval(secs => $2)
                                   THEN now() ELSE admin_login_attempts.window_start END",
        )
        .bind(b)
        .bind(LOGIN_WINDOW_SECS as f64)
        .execute(pool)
        .await;
    }
}

async fn throttle_clear(pool: &PgPool, buckets: &[String]) {
    for b in buckets {
        let _ = sqlx::query("DELETE FROM admin_login_attempts WHERE bucket=$1")
            .bind(b)
            .execute(pool)
            .await;
    }
}

pub async fn login(
    State(pool): State<PgPool>,
    headers: axum::http::HeaderMap,
    axum::extract::ConnectInfo(peer): axum::extract::ConnectInfo<std::net::SocketAddr>,
    Json(body): Json<AdminLogin>,
) -> ApiResult<Json<AdminLoginResponse>> {
    let ip = client_ip(peer.ip(), &headers);
    let pair = format!("pair:{}:{}", ip, body.login_id);
    let src = format!("src:{}", ip);
    let acct = format!("acct:{}", body.login_id);
    // check the strictest bucket first (per-source+account), then the
    // broader ceilings; any exceeded bucket yields the same generic error
    throttle_buckets(&pool, std::slice::from_ref(&pair), 5).await?;
    throttle_buckets(&pool, std::slice::from_ref(&src), 30).await?;
    throttle_buckets(&pool, std::slice::from_ref(&acct), 50).await?;
    // DB-backed credential check; env is bootstrap fallback
    let db_hash: Option<String> =
        sqlx::query_scalar("SELECT password_hash FROM admin_users WHERE login_id=$1")
            .bind(&body.login_id)
            .fetch_optional(&pool)
            .await?;
    let active: Option<bool> =
        sqlx::query_scalar("SELECT is_active FROM admin_users WHERE login_id=$1")
            .bind(&body.login_id)
            .fetch_optional(&pool)
            .await?;
    if active == Some(false) {
        return Err(ApiError::forbidden());
    }
    let password_ok = if let Some(hash) = db_hash {
        PasswordHash::new(&hash)
            .ok()
            .and_then(|h| {
                Argon2::default()
                    .verify_password(body.password.as_bytes(), &h)
                    .ok()
            })
            .is_some()
    } else {
        let expected_id = std::env::var("OUTFIX_ADMIN_ID").expect("OUTFIX_ADMIN_ID required");
        let expected_pw = std::env::var("OUTFIX_ADMIN_KEY").expect("OUTFIX_ADMIN_KEY required");
        body.login_id == expected_id && body.password == expected_pw
    };
    if !password_ok {
        throttle_record(&pool, &[pair, src, acct]).await;
        return Err(ApiError::unauthorized());
    }
    throttle_clear(&pool, &[format!("pair:{}:{}", ip, body.login_id)]).await;
    // lazy-seed admin_users on first env login
    if sqlx::query_scalar::<_, i64>("SELECT count(*) FROM admin_users WHERE login_id=$1")
        .bind(&body.login_id)
        .fetch_one(&pool)
        .await
        .unwrap_or(0)
        == 0
    {
        use argon2::password_hash::rand_core::OsRng;
        let salt = argon2::password_hash::SaltString::generate(&mut OsRng);
        if let Ok(hash) = Argon2::default().hash_password(body.password.as_bytes(), &salt) {
            let seed_role = if body.login_id == std::env::var("OUTFIX_ADMIN_ID").unwrap_or_default()
            {
                "SUPER_ADMIN"
            } else {
                "SUPPORT"
            };
            let _ = sqlx::query("INSERT INTO admin_users (login_id,password_hash,role) VALUES ($1,$2,$3) ON CONFLICT (login_id) DO NOTHING")
                    .bind(&body.login_id).bind(hash.to_string()).bind(seed_role).execute(&pool).await;
        }
    }
    let exp = (Utc::now() + Duration::hours(12)).timestamp();
    Ok(Json(AdminLoginResponse {
        token: sign_token(&body.login_id),
        expires_at: exp,
    }))
}

pub async fn auth_middleware(
    State(pool): State<PgPool>,
    mut req: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let header = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(ApiError::unauthorized)?;
    let token = decode::<Claims>(
        header,
        &DecodingKey::from_secret(&jwt_secret()),
        &Validation::default(),
    )
    .map_err(|_| ApiError::unauthorized())?;
    // resolve role + active status from DB per request — revocation and
    // role changes take effect immediately; JWT carries identity only.
    let row: Option<(String, bool)> =
        sqlx::query_as("SELECT role,is_active FROM admin_users WHERE login_id=$1")
            .bind(&token.claims.sub)
            .fetch_optional(&pool)
            .await
            .map_err(|_| ApiError::unauthorized())?;
    let (role, active) = row.ok_or_else(ApiError::unauthorized)?;
    if !active {
        return Err(ApiError::forbidden());
    }
    let perms = role_permissions(&role);
    req.extensions_mut().insert(AdminCtx {
        login_id: token.claims.sub.clone(),
        role,
        permissions: perms,
    });
    Ok(next.run(req).await)
}

#[derive(Clone)]
pub struct AdminCtx {
    pub login_id: String,
    pub role: String,
    pub permissions: Vec<&'static str>,
}

fn role_permissions(role: &str) -> Vec<&'static str> {
    match role {
        "SUPER_ADMIN" => vec!["*"],
        "OPERATIONS" => vec![
            "admin.access",
            "order.view",
            "ops.assign",
            "ops.execute",
            "inspection.review",
            "calendar.manage",
            "catalog.read",
        ],
        "CATALOG" => vec![
            "admin.access",
            "catalog.read",
            "catalog.manage",
            "publication.approve",
            "valuation.review",
        ],
        "FINANCE" => vec![
            "admin.access",
            "finance.manage",
            "refund.execute",
            "payout.execute",
            "order.view",
        ],
        "SUPPORT" => vec![
            "admin.access",
            "users.manage",
            "identity.review",
            "compliance.review",
            "order.view",
        ],
        "FULFILLMENT" => vec![
            "admin.access",
            "ops.execute",
            "order.view",
            "inspection.review",
        ],
        _ => vec![],
    }
}

pub fn require_perm(ctx: &AdminCtx, perm: &str) -> Result<(), ApiError> {
    if ctx.permissions.iter().any(|p| *p == "*" || *p == perm) {
        Ok(())
    } else {
        Err(ApiError::forbidden())
    }
}

pub fn admin_router(pool: PgPool) -> axum::Router<PgPool> {
    let protected = axum::Router::new()
        .route("/api/v1/admin/dashboard", axum::routing::get(dashboard))
        .route(
            "/api/v1/admin/products",
            axum::routing::get(admin_products).post(create_product),
        )
        .route(
            "/api/v1/admin/products/:id",
            axum::routing::put(update_product),
        )
        .route("/api/v1/admin/orders", axum::routing::get(admin_orders))
        .route("/api/v1/admin/deposits", axum::routing::get(admin_deposits))
        .route(
            "/api/v1/admin/orders/:id/status",
            axum::routing::patch(update_order_status),
        )
        .route(
            "/api/v1/admin/deposits/:id/settle",
            axum::routing::post(settle_deposit),
        )
        .route(
            "/api/v1/admin/inventory",
            axum::routing::get(admin_inventory),
        )
        .route(
            "/api/v1/admin/inventory/:id/status",
            axum::routing::patch(unit_status),
        )
        .route(
            "/api/v1/admin/orders/:id",
            axum::routing::get(admin_order_detail),
        )
        .route(
            "/api/v1/admin/orders/:id/cancel",
            axum::routing::post(cancel_order),
        )
        .route("/api/v1/admin/audit", axum::routing::get(admin_audit))
        .route("/api/v1/admin/reviews", axum::routing::get(admin_reviews))
        .route(
            "/api/v1/admin/reviews/:id",
            axum::routing::patch(moderate_review),
        )
        .route(
            "/api/v1/admin/change-password",
            axum::routing::post(change_password),
        )
        .route("/api/v1/admin/me", axum::routing::get(admin_me))
        .route(
            "/api/v1/admin/users",
            axum::routing::get(admin_users_list).post(admin_user_create),
        )
        .route(
            "/api/v1/admin/users/:id",
            axum::routing::patch(admin_user_update),
        )
        .route(
            "/api/v1/admin/alterations",
            axum::routing::get(admin_alterations).post(create_alteration),
        )
        .route(
            "/api/v1/admin/alterations/:id",
            axum::routing::patch(update_alteration),
        )
        .route_layer(middleware::from_fn_with_state(
            pool.clone(),
            auth_middleware,
        ));
    axum::Router::new()
        .route("/api/v1/admin/login", axum::routing::post(login))
        .merge(protected)
}

pub async fn dashboard(
    State(pool): State<PgPool>,
    ext: Extension<AdminCtx>,
) -> ApiResult<Json<serde_json::Value>> {
    let ctx = ext.0;
    require_perm(&ctx, "admin.access")?;
    let k: DashboardKpis = sqlx::query_as(
        "SELECT
            (SELECT count(*) FROM rental_bookings WHERE booking_status IN ('CONFIRMED','DISPATCHED','DELIVERED')) AS active_rentals,
            (SELECT count(*) FROM orders) AS orders_total,
            (SELECT COALESCE(sum(subtotal_rental_paise),0)::bigint FROM orders) AS revenue_paise,
            (SELECT COALESCE(sum(amount_held_paise - amount_refunded_paise - damage_deductions_paise - late_delay_deductions_paise),0)::bigint
               FROM security_deposits WHERE refund_status='HELD') AS deposits_held_paise,
            (SELECT count(*) FROM rental_bookings WHERE booking_status='DELIVERED') AS pending_pickups,
            (SELECT count(*) FROM outfits WHERE status='PUBLISHED') AS published_products,
            (SELECT count(*) FROM inventory_units) AS inventory_units",
    )
    .fetch_one(&pool)
    .await?;
    let queue = sqlx::query(
        "SELECT rb.dispatch_date,rb.delivery_date,rb.return_pickup_date,o.order_number,u.full_name AS customer,op.name AS outfit
         FROM rental_bookings rb
         JOIN orders o ON o.id=rb.order_id
         JOIN users u ON u.id=rb.user_id
         JOIN inventory_units iu ON iu.id=rb.inventory_unit_id
         JOIN outfits op ON op.id=iu.outfit_id
         WHERE rb.booking_status IN ('CONFIRMED','DISPATCHED','DELIVERED')
           AND (rb.dispatch_date <= current_date + 1 OR rb.delivery_date <= current_date + 1 OR rb.return_pickup_date <= current_date + 1)
         ORDER BY least(rb.dispatch_date,rb.delivery_date,rb.return_pickup_date) LIMIT 20",
    )
    .fetch_all(&pool)
    .await?;
    let ops_queue: Vec<serde_json::Value> = queue.iter().map(|r| json!({
        "order": r.get::<String,_>("order_number"), "customer": r.get::<Option<String>,_>("customer"),
        "outfit": r.get::<String,_>("outfit"),
        "dispatch": r.get::<NaiveDate,_>("dispatch_date"),
        "delivery": r.get::<NaiveDate,_>("delivery_date"),
        "pickup": r.get::<NaiveDate,_>("return_pickup_date"),
    })).collect();
    // revenue/deposit metrics are finance-scoped; other roles get zeros
    let mut kv = serde_json::to_value(&k)?;
    if require_perm(&ctx, "finance.manage").is_err() {
        kv["revenue_paise"] = json!(0);
        kv["deposits_held_paise"] = json!(0);
    }
    Ok(Json(json!({"kpis": kv, "ops_queue": ops_queue})))
}

async fn admin_products(
    State(pool): State<PgPool>,
    ext: Extension<AdminCtx>,
) -> ApiResult<Json<serde_json::Value>> {
    let ctx = ext.0;
    require_perm(&ctx, "catalog.read")?;
    let rows = sqlx::query(
        "SELECT o.id,o.name,o.slug,o.sku_code,o.color_primary,o.rental_price_4day_paise,
            o.rental_price_8day_paise,o.retail_price_paise,o.security_deposit_paise,
            o.is_featured,o.status,c.name AS category_name,
            (SELECT image_url FROM outfit_images i WHERE i.outfit_id=o.id ORDER BY sort_order LIMIT 1) AS thumb
         FROM outfits o JOIN categories c ON c.id=o.category_id ORDER BY o.created_at DESC LIMIT 500",
    )
    .fetch_all(&pool)
    .await?;
    let products: Vec<serde_json::Value> = rows
        .iter()
        .map(|r| {
            json!({
                "id": r.get::<Uuid,_>("id"), "name": r.get::<String,_>("name"),
                "slug": r.get::<String,_>("slug"), "sku_code": r.get::<String,_>("sku_code"),
                "color": r.get::<Option<String>,_>("color_primary"),
                "rental_4day_paise": r.get::<i64,_>("rental_price_4day_paise"),
                "rental_8day_paise": r.get::<i64,_>("rental_price_8day_paise"),
                "retail_paise": r.get::<i64,_>("retail_price_paise"),
                "deposit_paise": r.get::<i64,_>("security_deposit_paise"),
                "featured": r.get::<bool,_>("is_featured"), "status": r.get::<String,_>("status"),
                "category": r.get::<String,_>("category_name"), "thumb": r.get::<Option<String>,_>("thumb"),
            })
        })
        .collect();
    Ok(Json(json!({"products": products})))
}

async fn admin_orders(
    State(pool): State<PgPool>,
    ext: Extension<AdminCtx>,
    Query(q): Query<std::collections::HashMap<String, String>>,
) -> ApiResult<Json<serde_json::Value>> {
    let ctx = ext.0;
    require_perm(&ctx, "order.view")?;
    let page: i64 = q
        .get("page")
        .and_then(|v| v.parse().ok())
        .unwrap_or(1)
        .max(1);
    let limit: i64 = q
        .get("limit")
        .and_then(|v| v.parse().ok())
        .unwrap_or(50)
        .clamp(1, 200);
    let offset = (page - 1) * limit;
    let rows = sqlx::query(
        "SELECT o.id,o.order_number,u.full_name AS customer_name,u.phone,
            o.subtotal_rental_paise,o.security_deposit_total_paise,o.grand_total_paise,
            o.payment_status,o.order_status,o.created_at,
            (SELECT count(*) FROM rental_bookings rb WHERE rb.order_id=o.id) AS item_count
         FROM orders o JOIN users u ON u.id=o.customer_id
         ORDER BY o.created_at DESC LIMIT $1 OFFSET $2",
    )
    .bind(limit)
    .bind(offset)
    .fetch_all(&pool)
    .await?;
    let total: i64 = sqlx::query_scalar("SELECT count(*) FROM orders")
        .fetch_one(&pool)
        .await?;
    let orders: Vec<serde_json::Value> = rows
        .iter()
        .map(|r| {
            json!({
                "id": r.get::<Uuid,_>("id"), "order_number": r.get::<String,_>("order_number"),
                "customer": r.get::<Option<String>,_>("customer_name"),
                "phone": r.get::<Option<String>,_>("phone"),
                "rental_paise": r.get::<i64,_>("subtotal_rental_paise"),
                "deposit_paise": r.get::<i64,_>("security_deposit_total_paise"),
                "total_paise": r.get::<i64,_>("grand_total_paise"),
                "payment_status": r.get::<String,_>("payment_status"),
                "status": r.get::<String,_>("order_status"),
                "items": r.get::<i64,_>("item_count"),
                "created_at": r.get::<chrono::DateTime<Utc>,_>("created_at"),
            })
        })
        .collect();
    Ok(Json(
        json!({"orders": orders, "total": total, "page": page, "limit": limit}),
    ))
}

async fn admin_deposits(
    State(pool): State<PgPool>,
    ext: Extension<AdminCtx>,
    Query(q): Query<std::collections::HashMap<String, String>>,
) -> ApiResult<Json<serde_json::Value>> {
    let ctx = ext.0;
    require_perm(&ctx, "order.view")?;
    let page: i64 = q
        .get("page")
        .and_then(|v| v.parse().ok())
        .unwrap_or(1)
        .max(1);
    let limit: i64 = q
        .get("limit")
        .and_then(|v| v.parse().ok())
        .unwrap_or(50)
        .clamp(1, 200);
    let offset = (page - 1) * limit;
    let rows = sqlx::query(
        "SELECT d.id,d.order_id,o.order_number,u.full_name AS customer_name,
            d.amount_held_paise,d.damage_deductions_paise,d.late_delay_deductions_paise,
            d.amount_refunded_paise,d.deduction_reason,d.refund_status,d.refund_mode,d.refunded_at,d.created_at
         FROM security_deposits d
         JOIN orders o ON o.id=d.order_id
         JOIN users u ON u.id=d.user_id
         ORDER BY d.created_at DESC LIMIT $1 OFFSET $2",
    )
    .bind(limit).bind(offset)
    .fetch_all(&pool)
    .await?;
    let dtotal: i64 = sqlx::query_scalar("SELECT count(*) FROM security_deposits")
        .fetch_one(&pool)
        .await?;
    let deposits: Vec<serde_json::Value> = rows
        .iter()
        .map(|r| {
            json!({
                "id": r.get::<Uuid,_>("id"), "order_id": r.get::<Uuid,_>("order_id"),
                "order_number": r.get::<String,_>("order_number"),
                "customer": r.get::<Option<String>,_>("customer_name"),
                "held_paise": r.get::<i64,_>("amount_held_paise"),
                "damage_paise": r.get::<i64,_>("damage_deductions_paise"),
                "late_paise": r.get::<i64,_>("late_delay_deductions_paise"),
                "refunded_paise": r.get::<i64,_>("amount_refunded_paise"),
                "reason": r.get::<Option<String>,_>("deduction_reason"),
                "status": r.get::<String,_>("refund_status"),
                "mode": r.get::<Option<String>,_>("refund_mode"),
                "refunded_at": r.get::<Option<chrono::DateTime<Utc>>,_>("refunded_at"),
                "created_at": r.get::<chrono::DateTime<Utc>,_>("created_at"),
            })
        })
        .collect();
    Ok(Json(
        json!({"deposits": deposits, "total": dtotal, "page": page, "limit": limit}),
    ))
}

const ORDER_FLOW: &[&str] = &[
    "CONFIRMED",
    "ALTERATION",
    "DISPATCHED",
    "DELIVERED",
    "RETURN_DUE",
    "QC",
    "COMPLETED",
];

async fn update_order_status(
    State(pool): State<PgPool>,
    ext: Extension<AdminCtx>,
    Path(id): Path<Uuid>,
    Json(body): Json<StatusUpdate>,
) -> ApiResult<Json<serde_json::Value>> {
    let ctx = ext.0;
    require_perm(&ctx, "ops.execute")?;
    let cur: String = sqlx::query_scalar("SELECT order_status FROM orders WHERE id=$1")
        .bind(id)
        .fetch_optional(&pool)
        .await?
        .ok_or_else(ApiError::not_found)?;
    let next = body.status.to_uppercase();
    let cur_idx = ORDER_FLOW.iter().position(|s| *s == cur);
    let allowed = cur_idx
        .and_then(|i| ORDER_FLOW.get(i + 1).copied())
        .unwrap_or("CANCELLED");
    if next != allowed && !(next == "CANCELLED" && cur != "COMPLETED" && cur != "CANCELLED") {
        return Err(ApiError::conflict(format!(
            "cannot transition {cur} -> {next}; allowed: {allowed}"
        )));
    }
    sqlx::query("UPDATE orders SET order_status=$2,updated_at=now() WHERE id=$1")
        .bind(id)
        .bind(&next)
        .execute(&pool)
        .await?;
    // Mirror status onto bookings for the tracking timeline
    let booking_status = match next.as_str() {
        "ALTERATION" => "CONFIRMED",
        "DISPATCHED" => "DISPATCHED",
        "DELIVERED" => "DELIVERED",
        "RETURN_DUE" => "RETURNED",
        "QC" | "COMPLETED" => "COMPLETED",
        "CANCELLED" => "CANCELLED",
        _ => "CONFIRMED",
    };
    sqlx::query("UPDATE rental_bookings SET booking_status=$2 WHERE order_id=$1")
        .bind(id)
        .bind(booking_status)
        .execute(&pool)
        .await?;
    // logistics: outbound shipment on dispatch, reverse pickup scheduled on return-due
    match next.as_str() {
        "DISPATCHED" => {
            let _ = sqlx::query(
                "INSERT INTO logistics_shipments (order_id,direction,courier_partner,waybill_number,current_status,scheduled_date)
                 SELECT $1,'OUTBOUND','INTERNAL_RUNNER',$2,'PICKED_UP',current_date FROM orders WHERE id=$1
                 ON CONFLICT DO NOTHING",
            ).bind(id).bind(format!("WB-{}", &id.simple().to_string()[..10])).execute(&pool).await;
        }
        "RETURN_DUE" => {
            let _ = sqlx::query(
                "INSERT INTO logistics_shipments (order_id,direction,courier_partner,waybill_number,current_status,scheduled_date)
                 SELECT $1,'REVERSE_PICKUP','INTERNAL_RUNNER',$2,'MANIFEST_CREATED',current_date FROM orders WHERE id=$1
                 ON CONFLICT DO NOTHING",
            ).bind(id).bind(format!("WB-R{}", &id.simple().to_string()[..10])).execute(&pool).await;
        }
        "ALTERATION" => {
            // queue alteration work orders for each booking's unit
            let _ = sqlx::query(
                "INSERT INTO alteration_work_orders (booking_id,inventory_unit_id,target_bust_inches,target_waist_inches,target_hip_inches,target_length_inches,deadline_date)
                 SELECT rb.id,rb.inventory_unit_id,COALESCE(iu.garment_bust_inches,34),COALESCE(iu.garment_waist_inches,28),COALESCE(iu.garment_hip_inches,38),COALESCE(iu.garment_length_inches,55),rb.dispatch_date - 1
                 FROM rental_bookings rb JOIN inventory_units iu ON iu.id=rb.inventory_unit_id
                 WHERE rb.order_id=$1 AND rb.booking_status='ALTERATION'
                 ON CONFLICT DO NOTHING",
            ).bind(id).execute(&pool).await;
        }
        _ => {}
    }
    audit(
        &pool,
        &ctx.login_id,
        "order.status",
        "order",
        &id.to_string(),
        json!({"to": next}),
    )
    .await?;
    Ok(Json(json!({"id": id, "status": next})))
}

async fn settle_deposit(
    State(pool): State<PgPool>,
    ext: Extension<AdminCtx>,
    Path(id): Path<Uuid>,
    Json(body): Json<DepositSettle>,
) -> ApiResult<Json<serde_json::Value>> {
    let ctx = ext.0;
    require_perm(&ctx, "refund.execute")?;
    let status = body.refund_status.to_uppercase();
    if !["FULL_REFUND", "PARTIAL_REFUND", "FORFEITED"].contains(&status.as_str()) {
        return Err(ApiError::bad_request(
            "refund_status must be FULL_REFUND|PARTIAL_REFUND|FORFEITED",
        ));
    }
    let held: i64 =
        sqlx::query_scalar("SELECT amount_held_paise FROM security_deposits WHERE id=$1")
            .bind(id)
            .fetch_optional(&pool)
            .await?
            .ok_or_else(ApiError::not_found)?;
    let mut damage = body.damage_deductions_paise.unwrap_or(0);
    let mut late = body.late_delay_deductions_paise.unwrap_or(0);
    let mut labels: Vec<String> = Vec::new();
    if let Some(lines) = &body.deductions {
        for d in lines {
            if d.amount_paise <= 0 {
                continue;
            }
            match d.kind.as_str() {
                "late" => late += d.amount_paise,
                _ => damage += d.amount_paise,
            }
            if let Some(l) = &d.label {
                labels.push(format!("{}: {}", d.kind, l));
            }
        }
    }
    let reason = if labels.is_empty() {
        body.deduction_reason.clone()
    } else {
        Some(labels.join("; "))
    };
    if damage < 0 || late < 0 || damage + late > held {
        return Err(ApiError::bad_request("deductions exceed amount held"));
    }
    let refunded = match status.as_str() {
        "FULL_REFUND" => held,
        "FORFEITED" => 0,
        _ => held - damage - late,
    };
    let n = sqlx::query(
        "UPDATE security_deposits SET refund_status=$2,damage_deductions_paise=$3,
            late_delay_deductions_paise=$4,amount_refunded_paise=$5,deduction_reason=$6,
            refund_mode=$7,refunded_at=now()
         WHERE id=$1 AND refund_status='HELD'",
    )
    .bind(id)
    .bind(&status)
    .bind(damage)
    .bind(late)
    .bind(refunded)
    .bind(reason)
    .bind(body.refund_mode)
    .execute(&pool)
    .await?
    .rows_affected();
    if n == 0 {
        return Err(ApiError::conflict("deposit already settled"));
    }
    Ok(Json(
        json!({"id": id, "refund_status": status, "amount_refunded_paise": refunded}),
    ))
}

async fn create_product(
    State(pool): State<PgPool>,
    ext: Extension<AdminCtx>,
    Json(body): Json<AdminProductIn>,
) -> ApiResult<Json<serde_json::Value>> {
    let ctx = ext.0;
    require_perm(&ctx, "catalog.manage")?;
    let cat: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM categories WHERE slug=$1 AND is_active")
            .bind(&body.category_slug)
            .fetch_optional(&pool)
            .await?;
    let cat = cat.ok_or_else(|| ApiError::bad_request("unknown category_slug"))?;
    let slug = body
        .name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let sku = body.sku_code.clone().unwrap_or_else(|| {
        format!(
            "OUT-{}",
            &Uuid::new_v4().simple().to_string()[..8].to_uppercase()
        )
    });
    let deposit = body.security_deposit_paise;
    let mut tx = pool.begin().await?;
    let oid: Uuid = sqlx::query_scalar(
        "INSERT INTO outfits (category_id,name,slug,sku_code,description,fabric,color_primary,gender,
            rental_price_4day_paise,rental_price_8day_paise,retail_price_paise,security_deposit_paise,
            is_featured,status)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,'PUBLISHED') RETURNING id",
    )
    .bind(cat)
    .bind(&body.name)
    .bind(&slug)
    .bind(&sku)
    .bind(&body.description)
    .bind(&body.fabric)
    .bind(&body.color_primary)
    .bind(body.gender.clone().unwrap_or_else(|| "WOMEN".into()))
    .bind(body.rental_price_4day_paise)
    .bind(body.rental_price_8day_paise.unwrap_or(body.rental_price_4day_paise * 3 / 2))
    .bind(body.retail_price_paise)
    .bind(deposit)
    .bind(body.is_featured.unwrap_or(false))
    .fetch_one(&mut *tx)
    .await?;
    for (i, url) in body.image_urls.iter().enumerate() {
        sqlx::query(
            "INSERT INTO outfit_images (outfit_id,image_url,sort_order,is_thumbnail) VALUES ($1,$2,$3,$4)",
        )
        .bind(oid)
        .bind(url)
        .bind(i as i32)
        .bind(i == 0)
        .execute(&mut *tx)
        .await?;
    }
    for s in &body.sizes {
        for n in 0..s.inventory.unwrap_or(1).max(1) {
            sqlx::query(
                "INSERT INTO inventory_units (outfit_id,barcode_sku,size_label,lifecycle_status)
                 VALUES ($1,$2,$3,'AVAILABLE')",
            )
            .bind(oid)
            .bind(format!("{}-{}", sku, n + 1))
            .bind(&s.size_label)
            .execute(&mut *tx)
            .await?;
        }
    }
    tx.commit().await?;
    Ok(Json(json!({"id": oid, "slug": slug})))
}

async fn update_product(
    State(pool): State<PgPool>,
    ext: Extension<AdminCtx>,
    Path(id): Path<Uuid>,
    Json(body): Json<AdminProductIn>,
) -> ApiResult<Json<serde_json::Value>> {
    let ctx = ext.0;
    require_perm(&ctx, "catalog.manage")?;
    let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM outfits WHERE id=$1)")
        .bind(id)
        .fetch_one(&pool)
        .await?;
    if !exists {
        return Err(ApiError::not_found());
    }
    sqlx::query(
        "UPDATE outfits SET name=$2,description=$3,fabric=$4,color_primary=$5,
            rental_price_4day_paise=$6,rental_price_8day_paise=$7,retail_price_paise=$8,
            security_deposit_paise=$9,is_featured=$10,updated_at=now() WHERE id=$1",
    )
    .bind(id)
    .bind(&body.name)
    .bind(&body.description)
    .bind(&body.fabric)
    .bind(&body.color_primary)
    .bind(body.rental_price_4day_paise)
    .bind(
        body.rental_price_8day_paise
            .unwrap_or(body.rental_price_4day_paise * 3 / 2),
    )
    .bind(body.retail_price_paise)
    .bind(body.security_deposit_paise)
    .bind(body.is_featured.unwrap_or(false))
    .execute(&pool)
    .await?;
    if !body.image_urls.is_empty() {
        let mut tx = pool.begin().await?;
        sqlx::query("DELETE FROM outfit_images WHERE outfit_id=$1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        for (i, url) in body.image_urls.iter().enumerate() {
            sqlx::query(
                "INSERT INTO outfit_images (outfit_id,image_url,sort_order,is_thumbnail) VALUES ($1,$2,$3,$4)",
            )
            .bind(id)
            .bind(url)
            .bind(i as i32)
            .bind(i == 0)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
    }
    Ok(Json(json!({"id": id, "updated": true})))
}

pub async fn admin_inventory(
    State(pool): State<PgPool>,
    ext: Extension<AdminCtx>,
) -> ApiResult<Json<serde_json::Value>> {
    let ctx = ext.0;
    require_perm(&ctx, "catalog.read")?;
    let rows = sqlx::query(
        "SELECT iu.id,iu.barcode_sku AS barcode,iu.size_label,iu.warehouse_stack_id AS rack_location,iu.warehouse_bin AS bin_location,iu.current_condition_score AS condition_grade,
            iu.lifecycle_status,iu.total_rentals_count,o.name AS outfit_name,o.id AS outfit_id
         FROM inventory_units iu JOIN outfits o ON o.id=iu.outfit_id
         ORDER BY o.name,iu.size_label LIMIT 500",
    )
    .fetch_all(&pool)
    .await?;
    let items: Vec<serde_json::Value> = rows.iter().map(|r| json!({
        "id": r.get::<Uuid,_>("id"), "barcode": r.get::<Option<String>,_>("barcode"),
        "size": r.get::<String,_>("size_label"), "rack": r.get::<Option<String>,_>("rack_location"),
        "bin": r.get::<Option<String>,_>("bin_location"), "condition": r.get::<i32,_>("condition_grade"),
        "status": r.get::<String,_>("lifecycle_status"), "rentals": r.get::<i32,_>("total_rentals_count"),
        "outfit_id": r.get::<Uuid,_>("outfit_id"), "outfit": r.get::<String,_>("outfit_name"),
    })).collect();
    Ok(Json(json!({"units": items})))
}

pub async fn unit_status(
    State(pool): State<PgPool>,
    ext: Extension<AdminCtx>,
    Path(id): Path<Uuid>,
    Json(body): Json<serde_json::Value>,
) -> ApiResult<Json<serde_json::Value>> {
    let ctx = ext.0;
    require_perm(&ctx, "ops.execute")?;
    let status = body.get("status").and_then(|v| v.as_str()).unwrap_or("");
    if !["AVAILABLE", "RETIRED"].contains(&status) {
        return Err(ApiError::bad_request("status must be AVAILABLE or RETIRED"));
    }
    let res = sqlx::query(
        "UPDATE inventory_units SET lifecycle_status=$2 WHERE id=$1 AND lifecycle_status IN ('AVAILABLE','RETIRED')",
    )
    .bind(id).bind(status).execute(&pool).await?;
    if res.rows_affected() == 0 {
        return Err(ApiError::conflict("unit not in a transitionable state"));
    }
    audit(
        &pool,
        &ctx.login_id,
        "inventory.unit_status",
        "inventory_unit",
        &id.to_string(),
        json!({"status": status}),
    )
    .await?;
    Ok(Json(json!({"id": id, "status": status})))
}

pub async fn admin_order_detail(
    State(pool): State<PgPool>,
    ext: Extension<AdminCtx>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<serde_json::Value>> {
    let ctx = ext.0;
    require_perm(&ctx, "order.view")?;
    let row = sqlx::query(
        "SELECT o.id,o.order_number,u.full_name AS customer,u.phone,o.subtotal_rental_paise,
            o.security_deposit_total_paise,o.grand_total_paise,o.payment_method,o.payment_status,
            o.order_status,a.street_address,a.city,a.pincode,o.created_at
         FROM orders o JOIN users u ON u.id=o.customer_id
         JOIN user_addresses a ON a.id=o.shipping_address_id WHERE o.id=$1",
    )
    .bind(id)
    .fetch_optional(&pool)
    .await?
    .ok_or_else(ApiError::not_found)?;
    let items = sqlx::query(
        "SELECT op.name,iu.size_label,rb.event_date,rb.dispatch_date,rb.delivery_date,rb.return_pickup_date,rb.booking_status
         FROM rental_bookings rb JOIN inventory_units iu ON iu.id=rb.inventory_unit_id
         JOIN outfits op ON op.id=iu.outfit_id WHERE rb.order_id=$1 ORDER BY rb.created_at",
    )
    .bind(id).fetch_all(&pool).await?;
    let items: Vec<serde_json::Value> = items
        .iter()
        .map(|r| {
            json!({
                "name": r.get::<String,_>("name"), "size": r.get::<String,_>("size_label"),
                "event_date": r.get::<NaiveDate,_>("event_date").to_string(),
                "dispatch_date": r.get::<NaiveDate,_>("dispatch_date").to_string(),
                "delivery_date": r.get::<NaiveDate,_>("delivery_date").to_string(),
                "pickup_date": r.get::<NaiveDate,_>("return_pickup_date").to_string(),
                "status": r.get::<String,_>("booking_status"),
            })
        })
        .collect();
    Ok(Json(json!({
        "id": row.get::<Uuid,_>("id"), "order_number": row.get::<String,_>("order_number"),
        "customer": row.get::<String,_>("customer"), "phone": row.get::<String,_>("phone"),
        "address": row.get::<String,_>("street_address"), "city": row.get::<String,_>("city"),
        "pincode": row.get::<Option<String>,_>("pincode"),
        "subtotal_paise": row.get::<i64,_>("subtotal_rental_paise"),
        "deposit_paise": row.get::<i64,_>("security_deposit_total_paise"),
        "total_paise": row.get::<i64,_>("grand_total_paise"),
        "payment_method": row.get::<String,_>("payment_method"),
        "payment_status": row.get::<String,_>("payment_status"),
        "status": row.get::<String,_>("order_status"),
        "created_at": row.get::<DateTime<Utc>,_>("created_at"),
        "items": items,
    })))
}

pub async fn cancel_order(
    State(pool): State<PgPool>,
    ext: Extension<AdminCtx>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<serde_json::Value>> {
    let ctx = ext.0;
    require_perm(&ctx, "ops.execute")?;
    let mut tx = pool.begin().await?;
    let status: Option<String> =
        sqlx::query_scalar("SELECT order_status FROM orders WHERE id=$1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
    let status = status.ok_or_else(ApiError::not_found)?;
    if !["CONFIRMED", "ALTERATION"].contains(&status.as_str()) {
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
    sqlx::query(
        "UPDATE security_deposits SET refund_status='REFUND_QUEUED' WHERE order_id=$1 AND refund_status='HELD'",
    ).bind(id).execute(&mut *tx).await?;
    // release reserved units back to available
    sqlx::query(
        "UPDATE inventory_units iu SET lifecycle_status='AVAILABLE'
         FROM rental_bookings rb WHERE rb.order_id=$1 AND iu.id=rb.inventory_unit_id AND iu.lifecycle_status='RESERVED'",
    ).bind(id).execute(&mut *tx).await?;
    tx.commit().await?;
    audit(
        &pool,
        &ctx.login_id,
        "order.cancel",
        "order",
        &id.to_string(),
        json!({}),
    )
    .await?;
    Ok(Json(json!({"id": id, "status": "CANCELLED"})))
}

pub async fn admin_audit(
    State(pool): State<PgPool>,
    ext: Extension<AdminCtx>,
) -> ApiResult<Json<serde_json::Value>> {
    let ctx = ext.0;
    require_perm(&ctx, "audit.view")?;
    let rows = sqlx::query(
        "SELECT actor,action,entity_type,entity_id,detail,created_at FROM admin_audit_log
         ORDER BY created_at DESC LIMIT 200",
    )
    .fetch_all(&pool)
    .await?;
    let items: Vec<serde_json::Value> = rows.iter().map(|r| json!({
        "actor": r.get::<String,_>("actor"), "action": r.get::<String,_>("action"),
        "entity": r.get::<String,_>("entity_type"), "entity_id": r.get::<String,_>("entity_id"),
        "detail": r.get::<serde_json::Value,_>("detail"),
        "at": r.get::<DateTime<Utc>,_>("created_at"),
    })).collect();
    Ok(Json(json!({"events": items})))
}

pub async fn admin_reviews(
    State(pool): State<PgPool>,
    ext: Extension<AdminCtx>,
) -> ApiResult<Json<serde_json::Value>> {
    let ctx = ext.0;
    require_perm(&ctx, "order.view")?;
    let rows = sqlx::query(
        "SELECT r.id,r.rating,r.review_title,r.review_body,r.occasion_type,r.fit_feedback,
            r.is_published,r.admin_response,r.created_at,o.name AS outfit_name,o.slug AS outfit_slug
         FROM reviews r JOIN outfits o ON o.id=r.outfit_id
         ORDER BY r.created_at DESC LIMIT 200",
    )
    .fetch_all(&pool)
    .await?;
    let items: Vec<serde_json::Value> = rows.iter().map(|r| json!({
        "id": r.get::<Uuid,_>("id"), "rating": r.get::<i32,_>("rating"),
        "title": r.get::<Option<String>,_>("review_title"), "body": r.get::<Option<String>,_>("review_body"),
        "occasion": r.get::<Option<String>,_>("occasion_type"), "fit": r.get::<Option<String>,_>("fit_feedback"),
        "published": r.get::<bool,_>("is_published"), "response": r.get::<Option<String>,_>("admin_response"),
        "outfit": r.get::<String,_>("outfit_name"), "slug": r.get::<String,_>("outfit_slug"),
        "at": r.get::<DateTime<Utc>,_>("created_at"),
    })).collect();
    Ok(Json(json!({"reviews": items})))
}

pub async fn moderate_review(
    State(pool): State<PgPool>,
    ext: Extension<AdminCtx>,
    Path(id): Path<Uuid>,
    Json(body): Json<serde_json::Value>,
) -> ApiResult<Json<serde_json::Value>> {
    let ctx = ext.0;
    require_perm(&ctx, "publication.approve")?;
    let publish = body.get("publish").and_then(|v| v.as_bool());
    let response = body.get("response").and_then(|v| v.as_str());
    if let Some(p) = publish {
        sqlx::query("UPDATE reviews SET is_published=$2 WHERE id=$1")
            .bind(id)
            .bind(p)
            .execute(&pool)
            .await?;
    }
    if let Some(r) = response {
        sqlx::query("UPDATE reviews SET admin_response=$2 WHERE id=$1")
            .bind(id)
            .bind(r)
            .execute(&pool)
            .await?;
    }
    audit(
        &pool,
        &ctx.login_id,
        "review.moderate",
        "review",
        &id.to_string(),
        json!({"publish": publish}),
    )
    .await?;
    Ok(Json(json!({"id": id})))
}

pub async fn admin_alterations(
    State(pool): State<PgPool>,
    ext: Extension<AdminCtx>,
) -> ApiResult<Json<serde_json::Value>> {
    let ctx = ext.0;
    require_perm(&ctx, "order.view")?;
    let rows = sqlx::query(
        "SELECT a.id,a.status,a.deadline_date,a.customer_notes,a.tailor_work_notes,a.completed_at,
            o.order_number,op.name AS outfit,iu.size_label,a.target_bust_inches::float8 AS bust,a.target_waist_inches::float8 AS waist,a.target_hip_inches::float8 AS hip,a.target_length_inches::float8 AS length
         FROM alteration_work_orders a
         JOIN rental_bookings rb ON rb.id=a.booking_id
         JOIN orders o ON o.id=rb.order_id
         JOIN inventory_units iu ON iu.id=a.inventory_unit_id
         JOIN outfits op ON op.id=iu.outfit_id
         ORDER BY a.deadline_date LIMIT 200",
    ).fetch_all(&pool).await?;
    let items: Vec<serde_json::Value> = rows.iter().map(|r| json!({
        "id": r.get::<Uuid,_>("id"), "status": r.get::<String,_>("status"),
        "deadline": r.get::<NaiveDate,_>("deadline_date"), "notes": r.get::<Option<String>,_>("customer_notes"),
        "tailor_notes": r.get::<Option<String>,_>("tailor_work_notes"),
        "order": r.get::<String,_>("order_number"), "outfit": r.get::<String,_>("outfit"),
        "size": r.get::<String,_>("size_label"),
        "measurements": {
            "bust": r.get::<Option<f64>,_>("bust"),
            "waist": r.get::<Option<f64>,_>("waist"),
            "hip": r.get::<Option<f64>,_>("hip"),
            "length": r.get::<Option<f64>,_>("length"),
        },
    })).collect();
    Ok(Json(json!({"alterations": items})))
}

pub async fn create_alteration(
    State(pool): State<PgPool>,
    ext: Extension<AdminCtx>,
    Json(body): Json<serde_json::Value>,
) -> ApiResult<Json<serde_json::Value>> {
    let ctx = ext.0;
    require_perm(&ctx, "ops.execute")?;
    let booking_id = body
        .get("booking_id")
        .and_then(|v| v.as_str())
        .and_then(|s| Uuid::parse_str(s).ok())
        .ok_or_else(|| ApiError::bad_request("booking_id required"))?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO alteration_work_orders (booking_id,inventory_unit_id,target_bust_inches,target_waist_inches,target_hip_inches,target_length_inches,customer_notes,deadline_date)
         SELECT rb.id,rb.inventory_unit_id,$2,$3,$4,$5,$6,current_date+3 FROM rental_bookings rb WHERE rb.id=$1 RETURNING id",
    ).bind(booking_id)
     .bind(body.get("bust").and_then(|v| v.as_f64()).unwrap_or(34.0))
     .bind(body.get("waist").and_then(|v| v.as_f64()).unwrap_or(28.0))
     .bind(body.get("hip").and_then(|v| v.as_f64()).unwrap_or(38.0))
     .bind(body.get("length").and_then(|v| v.as_f64()).unwrap_or(55.0))
     .bind(body.get("notes").and_then(|v| v.as_str()))
     .fetch_one(&pool).await?;
    audit(
        &pool,
        &ctx.login_id,
        "alteration.create",
        "alteration",
        &id.to_string(),
        json!({}),
    )
    .await?;
    Ok(Json(json!({"id": id})))
}

pub async fn update_alteration(
    State(pool): State<PgPool>,
    ext: Extension<AdminCtx>,
    Path(id): Path<Uuid>,
    Json(body): Json<serde_json::Value>,
) -> ApiResult<Json<serde_json::Value>> {
    let ctx = ext.0;
    require_perm(&ctx, "ops.execute")?;
    let status = body.get("status").and_then(|v| v.as_str()).unwrap_or("");
    if ![
        "QUEUED",
        "IN_PROGRESS",
        "QC_VERIFICATION",
        "COMPLETED",
        "RESET_TO_BASE",
    ]
    .contains(&status)
    {
        return Err(ApiError::bad_request("invalid status"));
    }
    let notes = body.get("tailor_notes").and_then(|v| v.as_str());
    sqlx::query(
        "UPDATE alteration_work_orders SET status=$2,
            tailor_work_notes=COALESCE($3,tailor_work_notes),
            completed_at=CASE WHEN $2='COMPLETED' THEN now() ELSE completed_at END
         WHERE id=$1",
    )
    .bind(id)
    .bind(status)
    .bind(notes)
    .execute(&pool)
    .await?;
    audit(
        &pool,
        &ctx.login_id,
        "alteration.status",
        "alteration",
        &id.to_string(),
        json!({"status": status}),
    )
    .await?;
    Ok(Json(json!({"id": id, "status": status})))
}

pub async fn change_password(
    State(pool): State<PgPool>,
    ext: Extension<AdminCtx>,
    headers: axum::http::HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> ApiResult<Json<serde_json::Value>> {
    let ctx = ext.0;
    // authenticate via bearer token
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .unwrap_or("");
    let claims = decode::<Claims>(
        token,
        &DecodingKey::from_secret(&jwt_secret()),
        &Validation::new(jsonwebtoken::Algorithm::HS256),
    )
    .map_err(|_| ApiError::unauthorized())?
    .claims;
    let login_id = claims.sub;
    let current = body
        .get("current_password")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let new_pw = body
        .get("new_password")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if new_pw.len() < 8 {
        return Err(ApiError::bad_request("new password must be 8+ chars"));
    }
    let hash: Option<String> =
        sqlx::query_scalar("SELECT password_hash FROM admin_users WHERE login_id=$1")
            .bind(&login_id)
            .fetch_optional(&pool)
            .await?;
    let ok = match hash {
        Some(h) => PasswordHash::new(&h)
            .ok()
            .and_then(|ph| {
                Argon2::default()
                    .verify_password(current.as_bytes(), &ph)
                    .ok()
            })
            .is_some(),
        None => {
            let expected_pw = std::env::var("OUTFIX_ADMIN_KEY").expect("OUTFIX_ADMIN_KEY required");
            current == expected_pw
        }
    };
    if !ok {
        return Err(ApiError::unauthorized());
    }
    use argon2::password_hash::rand_core::OsRng;
    let salt = argon2::password_hash::SaltString::generate(&mut OsRng);
    let new_hash = Argon2::default()
        .hash_password(new_pw.as_bytes(), &salt)
        .map_err(|_| ApiError::bad_request("password hashing failed"))?
        .to_string();
    sqlx::query(
        "INSERT INTO admin_users (login_id,password_hash) VALUES ($1,$2)
        ON CONFLICT (login_id) DO UPDATE SET password_hash=$2,updated_at=now()",
    )
    .bind(&login_id)
    .bind(new_hash)
    .execute(&pool)
    .await?;
    audit(
        &pool,
        &ctx.login_id,
        "admin.change_password",
        "admin_user",
        &login_id,
        json!({}),
    )
    .await?;
    Ok(Json(json!({"ok": true})))
}

pub async fn admin_users_list(
    State(pool): State<PgPool>,
    ext: Extension<AdminCtx>,
) -> ApiResult<Json<serde_json::Value>> {
    let ctx = ext.0;
    require_perm(&ctx, "users.manage")?;
    let rows = sqlx::query("SELECT id,login_id,display_name,role,is_active,created_at FROM admin_users ORDER BY created_at")
        .fetch_all(&pool).await?;
    let items: Vec<serde_json::Value> = rows.iter().map(|r| json!({
        "id": r.get::<Uuid,_>("id"), "login_id": r.get::<String,_>("login_id"),
        "display_name": r.get::<Option<String>,_>("display_name"), "role": r.get::<String,_>("role"),
        "is_active": r.get::<bool,_>("is_active"), "created_at": r.get::<DateTime<Utc>,_>("created_at"),
    })).collect();
    Ok(Json(json!({"users": items})))
}

fn valid_role(r: &str) -> bool {
    [
        "SUPER_ADMIN",
        "OPERATIONS",
        "CATALOG",
        "FINANCE",
        "SUPPORT",
        "FULFILLMENT",
    ]
    .contains(&r)
}

pub async fn admin_user_create(
    State(pool): State<PgPool>,
    ext: Extension<AdminCtx>,
    Json(body): Json<serde_json::Value>,
) -> ApiResult<Json<serde_json::Value>> {
    let ctx = ext.0;
    require_perm(&ctx, "users.manage")?;
    let login_id = body
        .get("login_id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let password = body.get("password").and_then(|v| v.as_str()).unwrap_or("");
    let role = body.get("role").and_then(|v| v.as_str()).unwrap_or("");
    let display = body.get("display_name").and_then(|v| v.as_str());
    if login_id.len() < 3 || password.len() < 8 {
        return Err(ApiError::bad_request(
            "login_id 3+ chars, password 8+ chars required",
        ));
    }
    if !valid_role(role) {
        return Err(ApiError::bad_request("invalid role"));
    }
    // user creation always assigns a role — role assignment is
    // SUPER_ADMIN-only regardless of users.manage
    if ctx.role != "SUPER_ADMIN" {
        return Err(ApiError::forbidden());
    }
    // only the configured bootstrap account may hold SUPER_ADMIN
    let bootstrap_id = std::env::var("OUTFIX_ADMIN_ID").unwrap_or_default();
    if role == "SUPER_ADMIN" && login_id != bootstrap_id {
        return Err(ApiError::forbidden());
    }
    use argon2::password_hash::rand_core::OsRng;
    let salt = argon2::password_hash::SaltString::generate(&mut OsRng);
    let hash = Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map_err(|_| ApiError::bad_request("hash failed"))?
        .to_string();
    // user write + audit insert are atomic: audit failure rolls back
    let mut tx = pool.begin().await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO admin_users (login_id,password_hash,role,display_name) VALUES ($1,$2,$3,$4) RETURNING id",
    ).bind(&login_id).bind(hash).bind(role).bind(display).fetch_one(&mut *tx).await
     .map_err(|_| ApiError::conflict("login_id already exists"))?;
    audit(
        &mut *tx,
        &ctx.login_id,
        "admin.user_create",
        "admin_user",
        &id.to_string(),
        json!({"login_id": login_id, "role": role, "by": ctx.login_id}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"id": id})))
}

pub async fn admin_user_update(
    State(pool): State<PgPool>,
    ext: Extension<AdminCtx>,
    Path(id): Path<Uuid>,
    Json(body): Json<serde_json::Value>,
) -> ApiResult<Json<serde_json::Value>> {
    let ctx = ext.0;
    require_perm(&ctx, "users.manage")?;
    let target: Option<(String, bool)> =
        sqlx::query_as("SELECT login_id,is_active FROM admin_users WHERE id=$1")
            .bind(id)
            .fetch_optional(&pool)
            .await?;
    let (tlogin, _tactive) = target.ok_or_else(ApiError::not_found)?;
    // self-escalation guard: cannot change own role or active flag
    if tlogin == ctx.login_id && (body.get("role").is_some() || body.get("is_active").is_some()) {
        return Err(ApiError::forbidden());
    }
    let target_role: Option<String> =
        sqlx::query_scalar("SELECT role FROM admin_users WHERE id=$1")
            .bind(id)
            .fetch_one(&pool)
            .await?;
    let bootstrap_id = std::env::var("OUTFIX_ADMIN_ID").unwrap_or_default();
    // the bootstrap account's role is immutable via this API —
    // prevents downgrade and any role rewrite of the root account
    if tlogin == bootstrap_id && body.get("role").is_some() {
        return Err(ApiError::forbidden());
    }
    // only the bootstrap account may hold SUPER_ADMIN — nobody else
    // can be promoted to it
    if body.get("role").and_then(|v| v.as_str()) == Some("SUPER_ADMIN") && tlogin != bootstrap_id {
        return Err(ApiError::forbidden());
    }
    // role assignment is SUPER_ADMIN-only; non-super actors with
    // users.manage may still suspend/reactivate ordinary accounts
    if body.get("role").is_some() && ctx.role != "SUPER_ADMIN" {
        return Err(ApiError::forbidden());
    }
    // privileged-target guard: only Super Admin may modify a Super Admin
    let touches_privileged = target_role.as_deref() == Some("SUPER_ADMIN");
    if touches_privileged && ctx.role != "SUPER_ADMIN" {
        return Err(ApiError::forbidden());
    }
    let mut tx = pool.begin().await?;
    if let Some(role) = body.get("role").and_then(|v| v.as_str()) {
        if !valid_role(role) {
            return Err(ApiError::bad_request("invalid role"));
        }
        sqlx::query("UPDATE admin_users SET role=$2,updated_at=now() WHERE id=$1")
            .bind(id)
            .bind(role)
            .execute(&mut *tx)
            .await?;
    }
    if let Some(act) = body.get("is_active").and_then(|v| v.as_bool()) {
        sqlx::query("UPDATE admin_users SET is_active=$2,updated_at=now() WHERE id=$1")
            .bind(id)
            .bind(act)
            .execute(&mut *tx)
            .await?;
    }
    if let Some(dn) = body.get("display_name").and_then(|v| v.as_str()) {
        sqlx::query("UPDATE admin_users SET display_name=$2,updated_at=now() WHERE id=$1")
            .bind(id)
            .bind(dn)
            .execute(&mut *tx)
            .await?;
    }
    audit(
        &mut *tx,
        &ctx.login_id,
        "admin.user_update",
        "admin_user",
        &id.to_string(),
        json!({"target": tlogin, "by": ctx.login_id, "changes": body}),
    )
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"id": id})))
}

/// Fail-closed RBAC bootstrap. The env-configured OUTFIX_ADMIN_ID is the
/// only account allowed SUPER_ADMIN; every other account is downgraded to
/// least-privilege SUPPORT. Errors are propagated — never silently ignored.
pub async fn ensure_bootstrap_admin(pool: &PgPool) -> Result<(), String> {
    let bid = std::env::var("OUTFIX_ADMIN_ID")
        .map_err(|_| "OUTFIX_ADMIN_ID is required for RBAC bootstrap".to_string())?;
    if bid.trim().is_empty() {
        return Err("OUTFIX_ADMIN_ID is empty".into());
    }
    sqlx::query("UPDATE admin_users SET role='SUPER_ADMIN' WHERE login_id=$1")
        .bind(&bid)
        .execute(pool)
        .await
        .map_err(|e| format!("bootstrap promote failed: {e}"))?;
    sqlx::query("UPDATE admin_users SET role='SUPPORT' WHERE role='SUPER_ADMIN' AND login_id<>$1")
        .bind(&bid)
        .execute(pool)
        .await
        .map_err(|e| format!("bootstrap downgrade failed: {e}"))?;
    // if any admin rows exist, the configured bootstrap must be SUPER_ADMIN
    let total: i64 = sqlx::query_scalar("SELECT count(*) FROM admin_users")
        .fetch_one(pool)
        .await
        .map_err(|e| format!("bootstrap verify failed: {e}"))?;
    if total > 0 {
        let ok: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM admin_users WHERE login_id=$1 AND role='SUPER_ADMIN'",
        )
        .bind(&bid)
        .fetch_one(pool)
        .await
        .map_err(|e| format!("bootstrap verify failed: {e}"))?;
        if ok == 0 {
            return Err(format!(
                "configured bootstrap admin '{bid}' is not SUPER_ADMIN — refusing unsafe state"
            ));
        }
    }
    Ok(())
}

pub async fn admin_me(ext: Extension<AdminCtx>) -> ApiResult<Json<serde_json::Value>> {
    let ctx = ext.0;
    Ok(Json(json!({
        "login_id": ctx.login_id,
        "role": ctx.role,
        "permissions": ctx.permissions,
    })))
}

#[cfg(test)]
mod rbac_tests {
    use super::*;
    use axum::extract::Path;
    use axum::Extension;

    static DB_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    fn ctx(role: &str, login: &str) -> Extension<AdminCtx> {
        Extension(AdminCtx {
            login_id: login.into(),
            role: role.into(),
            permissions: role_permissions(role),
        })
    }

    async fn tpool() -> Option<PgPool> {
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

    #[test]
    fn role_matrix() {
        assert_eq!(role_permissions("SUPER_ADMIN"), vec!["*"]);
        assert!(role_permissions("FULFILLMENT").contains(&"ops.execute"));
        assert!(!role_permissions("FULFILLMENT").contains(&"users.manage"));
        assert!(role_permissions("SUPPORT").contains(&"users.manage"));
        assert!(!role_permissions("CATALOG").contains(&"finance.manage"));
        assert!(role_permissions("FINANCE").contains(&"refund.execute"));
        assert!(role_permissions("OPERATIONS").contains(&"order.view"));
        assert!(role_permissions("UNKNOWN").is_empty());
        let c = AdminCtx {
            login_id: "x".into(),
            role: "FULFILLMENT".into(),
            permissions: role_permissions("FULFILLMENT"),
        };
        assert!(require_perm(&c, "ops.execute").is_ok());
        assert!(require_perm(&c, "users.manage").is_err());
        assert!(require_perm(&c, "*").is_err());
    }

    #[tokio::test]
    async fn users_mgmt_denied_and_allowed() {
        let _g = DB_LOCK.lock().await;
        let Some(pool) = tpool().await else {
            eprintln!("skip: DATABASE_URL_TEST");
            return;
        };
        let st = State(pool.clone());
        // FULFILLMENT cannot list/create users
        assert!(admin_users_list(st.clone(), ctx("FULFILLMENT", "f1"))
            .await
            .is_err());
        let bad = Json(json!({"login_id":"newguy1","password":"password123","role":"FULFILLMENT"}));
        assert!(admin_user_create(st.clone(), ctx("FULFILLMENT", "f1"), bad)
            .await
            .is_err());
        // SUPPORT cannot create — role assignment is SUPER_ADMIN-only
        let lid = format!("u{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
        let ok = Json(json!({"login_id":lid,"password":"password123","role":"FULFILLMENT"}));
        assert!(admin_user_create(st.clone(), ctx("SUPPORT", "sup1"), ok)
            .await
            .is_err());
        // SUPER_ADMIN can create
        let lid2 = format!("v{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
        let ok2 = Json(json!({"login_id":lid2,"password":"password123","role":"FULFILLMENT"}));
        assert!(
            admin_user_create(st.clone(), ctx("SUPER_ADMIN", "root"), ok2)
                .await
                .is_ok()
        );
        // invalid role rejected even for SUPPORT
        let badrole = Json(
            json!({"login_id":format!("z{}",&uuid::Uuid::new_v4().simple().to_string()[..8]),"password":"password123","role":"SUPERUSER"}),
        );
        assert!(
            admin_user_create(st.clone(), ctx("SUPPORT", "sup1"), badrole)
                .await
                .is_err()
        );
        // list works for SUPPORT
        assert!(admin_users_list(st.clone(), ctx("SUPPORT", "sup1"))
            .await
            .is_ok());
    }

    #[tokio::test]
    async fn self_escalation_blocked() {
        let _g = DB_LOCK.lock().await;
        let Some(pool) = tpool().await else {
            eprintln!("skip: DATABASE_URL_TEST");
            return;
        };
        let st = State(pool.clone());
        let lid = format!("se{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
        let r = admin_user_create(
            st.clone(),
            ctx("SUPER_ADMIN", "root2"),
            Json(json!({"login_id":lid,"password":"password123","role":"FULFILLMENT"})),
        )
        .await
        .unwrap();
        let id = r.0["id"].as_str().unwrap().to_string();
        let uid = uuid::Uuid::parse_str(&id).unwrap();
        // actor with same login_id cannot change own role
        let body = Json(json!({"role":"SUPER_ADMIN"}));
        let r = admin_user_update(st.clone(), ctx("SUPPORT", &lid), Path(uid), body).await;
        assert!(r.is_err(), "self role-change allowed!");
        // different actor CAN change role
        let body2 = Json(json!({"role":"OPERATIONS"}));
        assert!(
            admin_user_update(st.clone(), ctx("SUPER_ADMIN", "root3"), Path(uid), body2)
                .await
                .is_ok()
        );
        // deactivation takes effect: role now OPERATIONS
        let row: (String,) = sqlx::query_as("SELECT role FROM admin_users WHERE id=$1")
            .bind(uid)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(row.0, "OPERATIONS");
    }

    #[tokio::test]
    async fn super_admin_assignment_restricted() {
        let _g = DB_LOCK.lock().await;
        let Some(pool) = tpool().await else {
            eprintln!("skip: DATABASE_URL_TEST");
            return;
        };
        let st = State(pool.clone());
        let lid = format!("sa{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
        let r = admin_user_create(
            st.clone(),
            ctx("SUPPORT", "sup9"),
            Json(json!({"login_id":lid,"password":"password123","role":"SUPER_ADMIN"})),
        )
        .await;
        assert!(r.is_err(), "SUPPORT created SUPER_ADMIN!");
        let lid2 = format!("sb{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
        let r = admin_user_create(
            st.clone(),
            ctx("SUPER_ADMIN", "root4"),
            Json(json!({"login_id":lid2,"password":"password123","role":"FULFILLMENT"})),
        )
        .await
        .unwrap();
        let uid = uuid::Uuid::parse_str(r.0["id"].as_str().unwrap()).unwrap();
        let r = admin_user_update(
            st.clone(),
            ctx("SUPPORT", "sup9"),
            Path(uid),
            Json(json!({"role":"SUPER_ADMIN"})),
        )
        .await;
        assert!(r.is_err(), "SUPPORT promoted to SUPER_ADMIN!");
        // SUPER_ADMIN also cannot create another SUPER_ADMIN — only the
        // configured bootstrap login_id may hold that role
        let lid3 = format!("sc{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
        let r = admin_user_create(
            st.clone(),
            ctx("SUPER_ADMIN", "root"),
            Json(json!({"login_id":lid3,"password":"password123","role":"SUPER_ADMIN"})),
        )
        .await;
        assert!(r.is_err(), "non-bootstrap SUPER_ADMIN created!");
        // SUPER_ADMIN can still create ordinary roles
        let lid4 = format!("sd{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
        let r = admin_user_create(
            st.clone(),
            ctx("SUPER_ADMIN", "root"),
            Json(json!({"login_id":lid4,"password":"password123","role":"FULFILLMENT"})),
        )
        .await;
        assert!(
            r.is_ok(),
            "SUPER_ADMIN ordinary create failed: {:?}",
            r.err()
        );
    }

    #[tokio::test]
    async fn default_role_is_not_super_admin() {
        let _g = DB_LOCK.lock().await;
        let Some(pool) = tpool().await else {
            eprintln!("skip: DATABASE_URL_TEST");
            return;
        };
        let role: String = sqlx::query_scalar(
            "INSERT INTO admin_users (login_id,password_hash) VALUES ($1,'x') RETURNING role",
        )
        .bind(format!(
            "df{}",
            &uuid::Uuid::new_v4().simple().to_string()[..8]
        ))
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(role, "SUPPORT");
    }

    #[tokio::test]
    async fn catalog_read_and_sensitive_views() {
        let _g = DB_LOCK.lock().await;
        let Some(pool) = tpool().await else {
            eprintln!("skip: DATABASE_URL_TEST");
            return;
        };
        let st = State(pool.clone());
        assert!(admin_products(st.clone(), ctx("CATALOG", "cat1"))
            .await
            .is_ok());
        assert!(admin_inventory(st.clone(), ctx("CATALOG", "cat1"))
            .await
            .is_ok());
        assert!(admin_products(st.clone(), ctx("FULFILLMENT", "ful1"))
            .await
            .is_err());
        assert!(admin_inventory(st.clone(), ctx("FULFILLMENT", "ful1"))
            .await
            .is_err());
        assert!(admin_audit(st.clone(), ctx("SUPPORT", "sup8"))
            .await
            .is_err());
        assert!(admin_audit(st.clone(), ctx("SUPER_ADMIN", "root"))
            .await
            .is_ok());
        let r_sup = dashboard(st.clone(), ctx("SUPPORT", "sup8")).await.unwrap();
        let r_fin = dashboard(st.clone(), ctx("FINANCE", "fin1")).await.unwrap();
        assert_eq!(r_sup.0["kpis"]["revenue_paise"].as_i64().unwrap(), 0);
        assert!(r_fin.0["kpis"]["revenue_paise"].as_i64().unwrap() >= 0);
    }

    #[tokio::test]
    async fn audit_failure_rolls_back_user_create() {
        let _g = DB_LOCK.lock().await;
        let Some(pool) = tpool().await else {
            eprintln!("skip: DATABASE_URL_TEST");
            return;
        };
        let st = State(pool.clone());
        let lid = format!("ar{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
        // force audit insert to fail
        sqlx::query(
            "ALTER TABLE admin_audit_log ADD CONSTRAINT audit_fail_test CHECK (false) NOT VALID",
        )
        .execute(&pool)
        .await
        .unwrap();
        let r = admin_user_create(
            st.clone(),
            ctx("SUPER_ADMIN", "root5"),
            Json(json!({"login_id":lid,"password":"password123","role":"FULFILLMENT"})),
        )
        .await;
        assert!(r.is_err(), "create succeeded despite audit failure");
        sqlx::query("ALTER TABLE admin_audit_log DROP CONSTRAINT audit_fail_test")
            .execute(&pool)
            .await
            .unwrap();
        // mutation must NOT have persisted
        let n: i64 = sqlx::query_scalar("SELECT count(*) FROM admin_users WHERE login_id=$1")
            .bind(&lid)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(n, 0, "user persisted despite audit failure");
    }

    #[tokio::test]
    async fn bootstrap_admin_ensure() {
        let _g = DB_LOCK.lock().await;
        let Some(pool) = tpool().await else {
            eprintln!("skip: DATABASE_URL_TEST");
            return;
        };
        let bid = format!("boot{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
        let other = format!("oth{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
        std::env::set_var("OUTFIX_ADMIN_ID", &bid);
        // bootstrap row exists as SUPPORT; another SUPER_ADMIN exists
        sqlx::query("INSERT INTO admin_users (login_id,password_hash,role) VALUES ($1,'x','SUPPORT'),($2,'x','SUPER_ADMIN')")
            .bind(&bid).bind(&other).execute(&pool).await.unwrap();
        ensure_bootstrap_admin(&pool).await.unwrap();
        let roles: Vec<(String, String)> =
            sqlx::query_as("SELECT login_id,role FROM admin_users WHERE login_id=ANY($1)")
                .bind(vec![bid.clone(), other.clone()])
                .fetch_all(&pool)
                .await
                .unwrap();
        let get = |l: &str| {
            roles
                .iter()
                .find(|(k, _)| k == l)
                .map(|(_, r)| r.clone())
                .unwrap()
        };
        assert_eq!(get(&bid), "SUPER_ADMIN");
        assert_eq!(get(&other), "SUPPORT");
        // missing env -> error
        std::env::remove_var("OUTFIX_ADMIN_ID");
        assert!(ensure_bootstrap_admin(&pool).await.is_err());
    }

    #[tokio::test]
    async fn only_bootstrap_can_be_super_admin() {
        let _g = DB_LOCK.lock().await;
        let Some(pool) = tpool().await else {
            eprintln!("skip: DATABASE_URL_TEST");
            return;
        };
        let st = State(pool.clone());
        let bid = format!("root{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
        std::env::set_var("OUTFIX_ADMIN_ID", &bid);
        // create bootstrap as SUPER_ADMIN (allowed: login_id == OUTFIX_ADMIN_ID)
        let r = admin_user_create(
            st.clone(),
            ctx("SUPER_ADMIN", "existing-root"),
            Json(json!({"login_id":bid,"password":"password123","role":"SUPER_ADMIN"})),
        )
        .await;
        assert!(
            r.is_ok(),
            "bootstrap SUPER_ADMIN create failed: {:?}",
            r.err()
        );
        let boot_id = uuid::Uuid::parse_str(r.unwrap().0["id"].as_str().unwrap()).unwrap();
        // another account cannot be promoted to SUPER_ADMIN
        let lid = format!("np{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
        let r = admin_user_create(
            st.clone(),
            ctx("SUPER_ADMIN", "existing-root"),
            Json(json!({"login_id":lid,"password":"password123","role":"FULFILLMENT"})),
        )
        .await
        .unwrap();
        let uid = uuid::Uuid::parse_str(r.0["id"].as_str().unwrap()).unwrap();
        assert!(admin_user_update(
            st.clone(),
            ctx("SUPER_ADMIN", "existing-root"),
            Path(uid),
            Json(json!({"role":"SUPER_ADMIN"}))
        )
        .await
        .is_err());
        // bootstrap account role is immutable via update API
        assert!(admin_user_update(
            st.clone(),
            ctx("SUPER_ADMIN", "existing-root"),
            Path(boot_id),
            Json(json!({"role":"SUPPORT"}))
        )
        .await
        .is_err());
        // ordinary role change on non-bootstrap still works for SUPER_ADMIN
        assert!(admin_user_update(
            st.clone(),
            ctx("SUPER_ADMIN", "existing-root"),
            Path(uid),
            Json(json!({"role":"OPERATIONS"}))
        )
        .await
        .is_ok());
        std::env::remove_var("OUTFIX_ADMIN_ID");
    }

    #[tokio::test]
    async fn users_manage_suspend_rules() {
        let _g = DB_LOCK.lock().await;
        let Some(pool) = tpool().await else {
            eprintln!("skip: DATABASE_URL_TEST");
            return;
        };
        let st = State(pool.clone());
        let tid = uuid::Uuid::new_v4();
        let tlogin = format!("t{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
        sqlx::query("INSERT INTO admin_users (id,login_id,password_hash,role,is_active) VALUES ($1,$2,'x','FULFILLMENT',true)")
            .bind(tid).bind(&tlogin).execute(&pool).await.unwrap();
        let sus = Json(json!({"is_active": false}));
        assert!(
            admin_user_update(st.clone(), ctx("SUPPORT", "sup2"), Path(tid), sus.clone())
                .await
                .is_ok()
        );
        let act = Json(json!({"is_active": true}));
        assert!(
            admin_user_update(st.clone(), ctx("SUPPORT", "sup2"), Path(tid), act)
                .await
                .is_ok()
        );
        let role = Json(json!({"role":"OPS_MANAGER"}));
        assert!(
            admin_user_update(st.clone(), ctx("SUPPORT", "sup2"), Path(tid), role)
                .await
                .is_err()
        );
        let bid = uuid::Uuid::new_v4();
        let blogin = format!("sa{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
        sqlx::query("INSERT INTO admin_users (id,login_id,password_hash,role,is_active) VALUES ($1,$2,'x','SUPER_ADMIN',true)")
            .bind(bid).bind(&blogin).execute(&pool).await.unwrap();
        let sus2 = Json(json!({"is_active": false}));
        assert!(
            admin_user_update(st.clone(), ctx("SUPPORT", "sup2"), Path(bid), sus2)
                .await
                .is_err()
        );
        let me = sqlx::query_scalar::<_, Uuid>("SELECT id FROM admin_users WHERE login_id='sup2'")
            .fetch_optional(&pool)
            .await
            .unwrap();
        if let Some(mid) = me {
            let self_sus = Json(json!({"is_active": false}));
            assert!(
                admin_user_update(st.clone(), ctx("SUPPORT", "sup2"), Path(mid), self_sus)
                    .await
                    .is_err()
            );
        }
        let _ = sqlx::query("DELETE FROM admin_users WHERE id=$1")
            .bind(tid)
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM admin_users WHERE id=$1")
            .bind(bid)
            .execute(&pool)
            .await;
    }

    #[tokio::test]
    async fn login_throttle_layered_buckets() {
        let _g = DB_LOCK.lock().await;
        let Some(pool) = tpool().await else {
            eprintln!("skip: DATABASE_URL_TEST");
            return;
        };
        let b = format!("test:{}", uuid::Uuid::new_v4());
        let _ = sqlx::query("DELETE FROM admin_login_attempts WHERE bucket LIKE $1")
            .bind(format!("{}%", b))
            .execute(&pool)
            .await;
        for _ in 0..4 {
            throttle_record(&pool, &[format!("{}:pair", b)]).await;
        }
        assert!(throttle_buckets(&pool, &[format!("{}:pair", b)], 5)
            .await
            .is_ok());
        throttle_record(&pool, &[format!("{}:pair", b)]).await;
        assert!(throttle_buckets(&pool, &[format!("{}:pair", b)], 5)
            .await
            .is_err());
        assert!(throttle_buckets(&pool, &[format!("{}:other", b)], 5)
            .await
            .is_ok());
        let _ = sqlx::query("UPDATE admin_login_attempts SET window_start = now() - interval '2 hours' WHERE bucket=$1")
            .bind(format!("{}:pair", b))
            .execute(&pool)
            .await;
        assert!(throttle_buckets(&pool, &[format!("{}:pair", b)], 5)
            .await
            .is_ok());
        let _ = sqlx::query("DELETE FROM admin_login_attempts WHERE bucket LIKE $1")
            .bind(format!("{}%", b))
            .execute(&pool)
            .await;
    }

    #[tokio::test]
    async fn login_throttle_shared_across_instances() {
        let _g = DB_LOCK.lock().await;
        let Some(pool_a) = tpool().await else {
            eprintln!("skip: DATABASE_URL_TEST");
            return;
        };
        // second pool simulates a second app instance — same DB, no shared memory
        let url = std::env::var("DATABASE_URL_TEST").unwrap();
        let pool_b = sqlx::postgres::PgPoolOptions::new()
            .max_connections(2)
            .connect(&url)
            .await
            .unwrap();
        let b = format!("inst:{}", uuid::Uuid::new_v4());
        let bucket = format!("{}:pair", b);
        let _ = sqlx::query("DELETE FROM admin_login_attempts WHERE bucket=$1")
            .bind(&bucket)
            .execute(&pool_a)
            .await;
        // instance A records failures...
        for _ in 0..5 {
            throttle_record(&pool_a, std::slice::from_ref(&bucket)).await;
        }
        // ...instance B observes the same bucket state and blocks
        assert!(throttle_buckets(&pool_b, std::slice::from_ref(&bucket), 5)
            .await
            .is_err());
        // a different pair bucket on instance B is unaffected — no global lockout
        assert!(throttle_buckets(&pool_b, &[format!("{}:other", b)], 5)
            .await
            .is_ok());
        let _ = sqlx::query("DELETE FROM admin_login_attempts WHERE bucket=$1")
            .bind(&bucket)
            .execute(&pool_a)
            .await;
    }

    #[test]
    fn client_ip_trusted_proxy_rules() {
        use std::net::IpAddr;
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        let lb = ip("10.0.0.1"); // trusted proxy (peer)
        let cdn = ip("10.0.0.2"); // second trusted hop
        let client = ip("203.0.113.7");
        let attacker = ip("198.51.100.66");
        let trusted = &[lb, cdn];

        // 1. trusted peer + one trusted hop -> first non-trusted is client
        assert_eq!(
            resolve_client_ip(lb, Some("203.0.113.7, 10.0.0.2"), trusted),
            client
        );
        // 2. multiple trusted hops walked right-to-left to real client
        assert_eq!(
            resolve_client_ip(lb, Some("203.0.113.7, 10.0.0.2, 10.0.0.1"), trusted),
            client
        );
        // 3. attacker-supplied leftmost IP is NOT trusted when an
        //    untrusted hop sits between it and the proxies
        assert_eq!(
            resolve_client_ip(lb, Some("1.1.1.1, 198.51.100.66, 10.0.0.2"), trusted),
            attacker // rightmost non-trusted wins, not leftmost spoof
        );
        // 4. untrusted immediate peer -> peer IP, header ignored
        assert_eq!(
            resolve_client_ip(attacker, Some("203.0.113.7"), trusted),
            attacker
        );
        // 5. invalid / oversized chain -> peer fallback
        assert_eq!(resolve_client_ip(lb, Some("not-an-ip"), trusted), lb);
        assert_eq!(
            resolve_client_ip(lb, Some(&"1.1.1.1,".repeat(200)), trusted),
            lb
        );
        // 6. IPv6 client through trusted proxy
        let v6 = ip("2001:db8::1");
        assert_eq!(
            resolve_client_ip(lb, Some("2001:db8::1, 10.0.0.2"), trusted),
            v6
        );
        // absent config -> empty trusted set -> peer always
        assert_eq!(resolve_client_ip(client, Some("1.2.3.4"), &[]), client);
    }
}
