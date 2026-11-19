use crate::{
    ApiError, AppState, RequestId,
    access::{AuthUser, require_permission},
};
use axum::{
    Extension, Json,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Deserialize, ToSchema)]
pub struct DressBookingBody {
    pub dress_id: String,
    pub name: String,
    pub size: String,
    pub qty: i32,
    pub start_date: String,
    pub end_date: String,
}

#[derive(Serialize, ToSchema)]
pub struct DressBookingCreated {
    pub id: Uuid,
}

#[derive(Serialize, ToSchema)]
pub struct DressBookingView {
    pub id: Uuid,
    pub dress_id: String,
    pub name: String,
    pub size: String,
    pub qty: i32,
    pub start_date: String,
    pub end_date: String,
    pub source: String,
}

#[derive(Serialize, ToSchema)]
pub struct DressBookingsResponse {
    pub bookings: Vec<DressBookingView>,
}

#[derive(Deserialize, ToSchema)]
pub struct DeskBookingBody {
    pub name: String,
    pub size: String,
    pub qty: i32,
    pub start_date: String,
    pub end_date: String,
}

fn plain(value: &str, max: usize) -> bool {
    let len = value.chars().count();
    (1..=max).contains(&len) && value.chars().all(|c| !c.is_control())
}

fn window(start_raw: &str, end_raw: &str) -> Option<(NaiveDate, NaiveDate)> {
    let start = NaiveDate::parse_from_str(start_raw, "%Y-%m-%d").ok()?;
    let end = NaiveDate::parse_from_str(end_raw, "%Y-%m-%d").ok()?;
    let span = (end - start).num_days();
    if (1..=60).contains(&span) {
        Some((start, end))
    } else {
        None
    }
}

fn dress_id_ok(id: &str) -> bool {
    let len = id.chars().count();
    (1..=40).contains(&len)
        && !id.starts_with('-')
        && !id.ends_with('-')
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Public enquire window. Not an order and not a payment.
#[utoipa::path(post, path = "/api/v1/public/dress-bookings", request_body = DressBookingBody, responses((status = 201, body = DressBookingCreated), (status = 400)))]
pub async fn create_dress_booking(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    Json(body): Json<DressBookingBody>,
) -> Response {
    let Some((start, end)) = window(&body.start_date, &body.end_date) else {
        return ApiError::response("INVALID_BOOKING", StatusCode::BAD_REQUEST, id);
    };
    if !dress_id_ok(&body.dress_id)
        || !plain(&body.name, 80)
        || !plain(&body.size, 40)
        || !(1..=3).contains(&body.qty)
    {
        return ApiError::response("INVALID_BOOKING", StatusCode::BAD_REQUEST, id);
    }
    match dr_persistence::dress_bookings::insert_dress_booking(
        &state.pool,
        body.dress_id.trim(),
        body.name.trim(),
        body.size.trim(),
        body.qty,
        start,
        end,
        "website",
    )
    .await
    {
        Ok(booking) => (
            StatusCode::CREATED,
            Json(DressBookingCreated { id: booking }),
        )
            .into_response(),
        Err(_) => ApiError::response("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    }
}

/// A booking taken by the team, not from the website Enquire button.
#[utoipa::path(post, path = "/api/v1/admin/dress-bookings", request_body = DeskBookingBody, responses((status = 201, body = DressBookingCreated), (status = 400), (status = 403)))]
pub async fn create_desk_booking(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Json(body): Json<DeskBookingBody>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "order.view", None, None, id).await {
        return r;
    }
    let Some((start, end)) = window(&body.start_date, &body.end_date) else {
        return ApiError::response("INVALID_BOOKING", StatusCode::BAD_REQUEST, id);
    };
    if !plain(&body.name, 80) || !plain(&body.size, 40) || !(1..=3).contains(&body.qty) {
        return ApiError::response("INVALID_BOOKING", StatusCode::BAD_REQUEST, id);
    }
    match dr_persistence::dress_bookings::insert_dress_booking(
        &state.pool,
        "desk",
        body.name.trim(),
        body.size.trim(),
        body.qty,
        start,
        end,
        "desk",
    )
    .await
    {
        Ok(booking) => (
            StatusCode::CREATED,
            Json(DressBookingCreated { id: booking }),
        )
            .into_response(),
        Err(_) => ApiError::response("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    }
}

/// Enquire windows for the ops calendar. Sample cards stay on the page if this fails.
#[utoipa::path(get, path = "/api/v1/admin/dress-bookings", responses((status = 200, body = DressBookingsResponse), (status = 403)))]
pub async fn list_dress_bookings(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    user: AuthUser,
) -> Response {
    if let Err(r) = require_permission(&state, user, "order.view", None, None, request_id).await {
        return r;
    }
    match dr_persistence::dress_bookings::list_dress_bookings(&state.pool).await {
        Ok(rows) => Json(DressBookingsResponse {
            bookings: rows
                .into_iter()
                .map(|row| DressBookingView {
                    id: row.id,
                    dress_id: row.dress_id,
                    name: row.name,
                    size: row.size,
                    qty: row.qty,
                    start_date: row.start_date,
                    end_date: row.end_date,
                    source: row.source,
                })
                .collect(),
        })
        .into_response(),
        Err(_) => ApiError::response(
            "DATABASE_UNAVAILABLE",
            StatusCode::SERVICE_UNAVAILABLE,
            request_id,
        ),
    }
}
