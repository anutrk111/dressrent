use crate::{
    ApiError, AppState, RequestId,
    access::{AuthUser, require_permission},
};
use axum::{
    Extension, Json,
    extract::{Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use dr_persistence::analytics::{self, AnalyticsError, CityFilter, OverviewKpis};
use serde::Deserialize;
use utoipa::IntoParams;
use uuid::Uuid;

#[derive(Deserialize, IntoParams)]
pub struct AnalyticsQuery {
    /// IST date YYYY-MM-DD (inclusive start).
    pub from: String,
    /// IST date YYYY-MM-DD (inclusive end).
    pub to: String,
    /// City UUID, "unassigned", or omitted for all cities.
    pub city: Option<String>,
    /// Include the immediately preceding equal-length window.
    pub compare: Option<bool>,
    /// INDIVIDUAL | BOUTIQUE | COMPANY (partners report only).
    pub partner_type: Option<String>,
}

fn err(code: &str, status: StatusCode, id: RequestId) -> Response {
    ApiError::response(code, status, id)
}

struct Ctx {
    window: analytics::Window,
    city: CityFilter,
    city_arg: Option<Uuid>,
    compare: bool,
    money_visible: bool,
}

async fn ctx(
    state: &AppState,
    user: &AuthUser,
    q: &AnalyticsQuery,
    id: RequestId,
) -> Result<Ctx, Response> {
    let window = analytics::parse_window(&q.from, &q.to)
        .map_err(|_| err("INVALID_RANGE", StatusCode::UNPROCESSABLE_ENTITY, id))?;
    let (city, city_arg) = match q.city.as_deref() {
        None | Some("") | Some("all") => (CityFilter::All, None),
        Some("unassigned") => (CityFilter::Unassigned, None),
        Some(s) => match Uuid::parse_str(s) {
            Ok(u) => (CityFilter::City(u), Some(u)),
            Err(_) => return Err(err("INVALID_CITY", StatusCode::UNPROCESSABLE_ENTITY, id)),
        },
    };
    require_permission(state, user.clone(), "analytics.view", city_arg, None, id).await?;
    let money_visible = dr_persistence::access::has_permission(
        &state.pool,
        user.0,
        "finance.manage",
        city_arg,
        None,
    )
    .await
    .unwrap_or(false);
    Ok(Ctx {
        window,
        city,
        city_arg,
        compare: q.compare.unwrap_or(false),
        money_visible,
    })
}

fn map(e: AnalyticsError, id: RequestId) -> Response {
    match e {
        AnalyticsError::InvalidRange => err("INVALID_RANGE", StatusCode::UNPROCESSABLE_ENTITY, id),
        AnalyticsError::Database(_) => {
            err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id)
        }
    }
}

async fn respond<F, Fut>(c: &Ctx, id: RequestId, f: F) -> Response
where
    F: Fn(analytics::Window) -> Fut,
    Fut: std::future::Future<Output = Result<serde_json::Value, AnalyticsError>>,
{
    let cur = match f(c.window).await {
        Ok(v) => v,
        Err(e) => return map(e, id),
    };
    let prev = if c.compare {
        match f(c.window.previous()).await {
            Ok(v) => Some(v),
            Err(e) => return map(e, id),
        }
    } else {
        None
    };
    envelope(cur, prev, c.money_visible, &c.window, id)
}

fn window_meta(w: &analytics::Window) -> serde_json::Value {
    serde_json::json!({
        "from": w.start,
        "to": w.end,
        "bucket": w.bucket.key(),
    })
}

fn envelope(
    current: serde_json::Value,
    previous: Option<serde_json::Value>,
    money_visible: bool,
    w: &analytics::Window,
    id: RequestId,
) -> Response {
    Json(serde_json::json!({
        "current": current,
        "previous": previous,
        "money_visible": money_visible,
        "window": window_meta(w),
        "request_id": id.0,
    }))
    .into_response()
}

fn mask_overview(k: &mut OverviewKpis) {
    for f in [
        &mut k.captured,
        &mut k.refunded,
        &mut k.refunds_pending,
        &mut k.net,
        &mut k.company_revenue,
        &mut k.aov,
    ] {
        *f = None;
    }
}
fn mask_inventory(r: &mut analytics::InventoryReport) {
    r.top_listings.iter_mut().for_each(|l| l.rent = None);
}
fn mask_partners(rows: &mut [analytics::PartnerRow]) {
    for r in rows {
        r.rent_gmv = None;
        r.owner_share = None;
        r.payouts_completed = None;
        r.open_payable = None;
    }
}

#[utoipa::path(get, path = "/api/v1/admin/analytics/overview", params(AnalyticsQuery),
    responses((status=200,body=serde_json::Value),(status=401,body=ApiError),(status=403,body=ApiError),(status=422,body=ApiError)))]
pub async fn overview(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Query(q): Query<AnalyticsQuery>,
) -> Response {
    let c = match ctx(&state, &user, &q, id).await {
        Ok(c) => c,
        Err(r) => return r,
    };
    let pool = &state.pool;
    respond(&c, id, |w: analytics::Window| async move {
        let mut k = analytics::overview(pool, &w, &c.city).await?;
        if !c.money_visible {
            mask_overview(&mut k);
        }
        Ok::<_, AnalyticsError>(serde_json::to_value(k).unwrap_or_default())
    })
    .await
}

#[utoipa::path(get, path = "/api/v1/admin/analytics/revenue", params(AnalyticsQuery),
    responses((status=200,body=serde_json::Value),(status=401,body=ApiError),(status=403,body=ApiError),(status=422,body=ApiError)))]
pub async fn revenue(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Query(q): Query<AnalyticsQuery>,
) -> Response {
    let c = match ctx(&state, &user, &q, id).await {
        Ok(c) => c,
        Err(r) => return r,
    };
    // Revenue figures are never nullable: the report requires finance.manage.
    if let Err(r) = require_permission(&state, user, "finance.manage", c.city_arg, None, id).await {
        return r;
    }
    let pool = &state.pool;
    respond(&c, id, |w: analytics::Window| async move {
        let r = analytics::revenue_series(pool, &w, &c.city).await?;
        Ok::<_, AnalyticsError>(serde_json::to_value(r).unwrap_or_default())
    })
    .await
}

#[utoipa::path(get, path = "/api/v1/admin/analytics/bookings", params(AnalyticsQuery),
    responses((status=200,body=serde_json::Value),(status=401,body=ApiError),(status=403,body=ApiError),(status=422,body=ApiError)))]
pub async fn bookings(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Query(q): Query<AnalyticsQuery>,
) -> Response {
    let c = match ctx(&state, &user, &q, id).await {
        Ok(c) => c,
        Err(r) => return r,
    };
    let pool = &state.pool;
    respond(&c, id, |w: analytics::Window| async move {
        let r = analytics::bookings_report(pool, &w, &c.city).await?;
        Ok::<_, AnalyticsError>(serde_json::to_value(r).unwrap_or_default())
    })
    .await
}

#[utoipa::path(get, path = "/api/v1/admin/analytics/inventory", params(AnalyticsQuery),
    responses((status=200,body=serde_json::Value),(status=401,body=ApiError),(status=403,body=ApiError),(status=422,body=ApiError)))]
pub async fn inventory(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Query(q): Query<AnalyticsQuery>,
) -> Response {
    let c = match ctx(&state, &user, &q, id).await {
        Ok(c) => c,
        Err(r) => return r,
    };
    let pool = &state.pool;
    respond(&c, id, |w: analytics::Window| async move {
        let mut r = analytics::inventory_report(pool, &w, &c.city).await?;
        if !c.money_visible {
            mask_inventory(&mut r);
        }
        Ok::<_, AnalyticsError>(serde_json::to_value(r).unwrap_or_default())
    })
    .await
}

#[utoipa::path(get, path = "/api/v1/admin/analytics/funnel", params(AnalyticsQuery),
    responses((status=200,body=serde_json::Value),(status=401,body=ApiError),(status=403,body=ApiError),(status=422,body=ApiError)))]
pub async fn funnel(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Query(q): Query<AnalyticsQuery>,
) -> Response {
    let c = match ctx(&state, &user, &q, id).await {
        Ok(c) => c,
        Err(r) => return r,
    };
    let pool = &state.pool;
    respond(&c, id, |w: analytics::Window| async move {
        let r = analytics::funnel_report(pool, &w, &c.city).await?;
        Ok::<_, AnalyticsError>(serde_json::to_value(r).unwrap_or_default())
    })
    .await
}

#[utoipa::path(get, path = "/api/v1/admin/analytics/partners", params(AnalyticsQuery),
    responses((status=200,body=serde_json::Value),(status=401,body=ApiError),(status=403,body=ApiError),(status=422,body=ApiError)))]
pub async fn partners(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Query(q): Query<AnalyticsQuery>,
) -> Response {
    let c = match ctx(&state, &user, &q, id).await {
        Ok(c) => c,
        Err(r) => return r,
    };
    let ptype = match q.partner_type.as_deref() {
        None | Some("") | Some("ALL") => None,
        Some(t @ ("INDIVIDUAL" | "BOUTIQUE" | "COMPANY")) => Some(t),
        Some(_) => return err("INVALID_PARTNER_TYPE", StatusCode::UNPROCESSABLE_ENTITY, id),
    };
    let pool = &state.pool;
    respond(&c, id, |w: analytics::Window| async move {
        let mut r = analytics::partner_report(pool, &w, &c.city, ptype).await?;
        if !c.money_visible {
            mask_partners(&mut r);
        }
        Ok::<_, AnalyticsError>(serde_json::to_value(r).unwrap_or_default())
    })
    .await
}
