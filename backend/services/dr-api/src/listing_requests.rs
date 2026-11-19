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
use serde::{Deserialize, Serialize};
use sqlx::Row;
use utoipa::ToSchema;
use uuid::Uuid;

const OUTFITS: [&str; 5] = ["Lehenga", "Saree", "Fusion wear", "Sherwani", "Bandhgala"];

#[derive(Deserialize, ToSchema)]
pub struct ListingRequestBody {
    pub name: String,
    pub phone: String,
    pub city: String,
    pub outfit: String,
    pub size: String,
    pub note: String,
    pub email: String,
    #[serde(default)]
    pub photo_media_id: Option<Uuid>,
}

#[derive(Serialize, ToSchema)]
pub struct ListingRequestCreated {
    pub id: Uuid,
}

#[derive(Serialize, ToSchema)]
pub struct ListingRequestView {
    pub id: Uuid,
    pub user_id: Option<Uuid>,
    pub name: String,
    pub phone: String,
    pub city: String,
    pub outfit: String,
    pub size: String,
    pub note: String,
    pub email: Option<String>,
    pub photo_url: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct ListingRequestsResponse {
    pub requests: Vec<ListingRequestView>,
}

fn plain(value: &str, max: usize) -> bool {
    let len = value.chars().count();
    (1..=max).contains(&len) && value.chars().all(|c| !c.is_control())
}

fn phone_ok(value: &str) -> bool {
    value.len() == 10 && value.chars().all(|c| c.is_ascii_digit())
}

fn email_ok(value: &str) -> bool {
    let len = value.chars().count();
    (3..=120).contains(&len)
        && value.chars().all(|c| !c.is_control() && !c.is_whitespace())
        && value.matches('@').count() == 1
        && !value.starts_with('@')
        && !value.ends_with('@')
}

/// Customer account required. The piece is not published and no payment is taken.
#[utoipa::path(post, path = "/api/v1/public/listing-requests", request_body = ListingRequestBody, responses((status = 201, body = ListingRequestCreated), (status = 400), (status = 401), (status = 403)))]
pub async fn create_listing_request(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Json(body): Json<ListingRequestBody>,
) -> Response {
    let note = body.note.trim();
    let phone = body.phone.trim();
    let email = body.email.trim().to_lowercase();
    if !plain(&body.name, 80)
        || !phone_ok(phone)
        || !plain(&body.city, 40)
        || !OUTFITS.contains(&body.outfit.as_str())
        || !plain(&body.size, 40)
        || !email_ok(&email)
        || note.chars().count() > 400
        || note.chars().any(|c| c.is_control())
    {
        return ApiError::response("INVALID_REQUEST", StatusCode::BAD_REQUEST, id);
    }
    if let Some(photo) = body.photo_media_id {
        let owned = match sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM media_assets WHERE id=$1 AND owner_user_id=$2 AND state='FINALIZED' AND purpose='LISTING_EVIDENCE')",
        )
        .bind(photo)
        .bind(user.0)
        .fetch_one(&state.pool)
        .await
        {
            Ok(owned) => owned,
            Err(_) => {
                return ApiError::response(
                    "DATABASE_UNAVAILABLE",
                    StatusCode::SERVICE_UNAVAILABLE,
                    id,
                );
            }
        };
        if !owned {
            return ApiError::response("INVALID_REQUEST", StatusCode::BAD_REQUEST, id);
        }
    }
    let account =
        match sqlx::query("SELECT mobile, is_admin FROM users WHERE id=$1 AND status='ACTIVE'")
            .bind(user.0)
            .fetch_optional(&state.pool)
            .await
        {
            Ok(Some(row)) => row,
            Ok(None) => {
                return ApiError::response("UNAUTHENTICATED", StatusCode::UNAUTHORIZED, id);
            }
            Err(_) => {
                return ApiError::response(
                    "DATABASE_UNAVAILABLE",
                    StatusCode::SERVICE_UNAVAILABLE,
                    id,
                );
            }
        };
    if account.get::<bool, _>("is_admin") {
        return ApiError::response("PASSWORD_LOGIN_REQUIRED", StatusCode::FORBIDDEN, id);
    }
    let mobile: String = account.get("mobile");
    let digits: String = mobile.chars().filter(|c| c.is_ascii_digit()).collect();
    let tail = digits.get(digits.len().saturating_sub(10)..).unwrap_or("");
    if tail != phone {
        return ApiError::response("INVALID_REQUEST", StatusCode::BAD_REQUEST, id);
    }
    match dr_persistence::listing_requests::insert_listing_request(
        &state.pool,
        dr_persistence::listing_requests::NewListingRequest {
            user_id: user.0,
            name: body.name.trim(),
            phone,
            city: body.city.trim(),
            outfit: body.outfit.trim(),
            size: body.size.trim(),
            note,
            email: &email,
            photo_media_id: body.photo_media_id,
        },
    )
    .await
    {
        Ok(request) => (
            StatusCode::CREATED,
            Json(ListingRequestCreated { id: request }),
        )
            .into_response(),
        Err(_) => ApiError::response("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    }
}

/// Owner listing requests for the ops Products screen.
#[utoipa::path(get, path = "/api/v1/admin/listing-requests", responses((status = 200, body = ListingRequestsResponse), (status = 403)))]
pub async fn list_listing_requests(
    State(state): State<AppState>,
    Extension(request_id): Extension<RequestId>,
    user: AuthUser,
) -> Response {
    if let Err(r) = require_permission(&state, user, "order.view", None, None, request_id).await {
        return r;
    }
    match dr_persistence::listing_requests::list_listing_requests(&state.pool).await {
        Ok(rows) => Json(ListingRequestsResponse {
            requests: rows
                .into_iter()
                .map(|row| ListingRequestView {
                    id: row.id,
                    user_id: row.user_id,
                    name: row.name,
                    phone: row.phone,
                    city: row.city,
                    outfit: row.outfit,
                    size: row.size,
                    note: row.note,
                    email: row.email,
                    photo_url: if row.photo_ready {
                        row.photo_media_id.map(|media| {
                            crate::media::public_download_path(media, &state.signing_key)
                        })
                    } else {
                        None
                    },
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
