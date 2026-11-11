use crate::{
    ApiError, AppState, RequestId,
    access::{AuthUser, require_permission},
};
use axum::{
    Extension, Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Deserialize, ToSchema)]
pub struct MemberGrant {
    pub user_id: Uuid,
    /// Empty scopes revoke membership while preserving attribution.
    pub scopes: Vec<String>,
}
#[derive(Serialize, ToSchema)]
pub struct MemberResponse {
    pub membership_id: Option<Uuid>,
    pub revoked: bool,
    pub request_id: Uuid,
}

fn err(code: &str, status: StatusCode, id: RequestId) -> Response {
    ApiError::response(code, status, id)
}

#[utoipa::path(post, path = "/api/v1/boutiques/{id}/members", request_body = MemberGrant,
    responses((status = 200, body = MemberResponse), (status = 403, body = ApiError)))]
pub async fn grant_member(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(boutique): Path<Uuid>,
    Json(body): Json<MemberGrant>,
) -> Response {
    // Boutique owners manage their own members; otherwise an internal
    // boutique.members.manage permission is required.
    let allowed =
        match dr_persistence::access::is_boutique_owner(&state.pool, user.0, boutique).await {
            Ok(true) => true,
            Ok(false) => require_permission(
                &state,
                user,
                "boutique.members.manage",
                None,
                Some(boutique),
                id,
            )
            .await
            .is_ok(),
            Err(_) => return err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
        };
    if !allowed {
        return err("FORBIDDEN", StatusCode::FORBIDDEN, id);
    }
    let member: Option<Uuid> =
        match sqlx::query_scalar("SELECT id FROM users WHERE id=$1 AND status='ACTIVE'")
            .bind(body.user_id)
            .fetch_optional(&state.pool)
            .await
        {
            Ok(v) => v,
            Err(_) => return err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
        };
    let Some(member_id) = member else {
        return err("USER_NOT_FOUND", StatusCode::NOT_FOUND, id);
    };
    match dr_persistence::access::assign_membership(
        &state.pool,
        boutique,
        member_id,
        &body.scopes,
        user.0,
    )
    .await
    {
        Ok(mid) => Json(MemberResponse {
            membership_id: (!mid.is_nil()).then_some(mid),
            revoked: body.scopes.is_empty(),
            request_id: id.0,
        })
        .into_response(),
        Err(_) => err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    }
}
