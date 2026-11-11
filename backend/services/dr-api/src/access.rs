use crate::{ApiError, AppState, RequestId};
use axum::{
    extract::FromRequestParts,
    http::{StatusCode, request::Parts},
    response::Response,
};
use uuid::Uuid;

#[derive(Clone, Copy)]
pub struct AuthUser(pub Uuid);

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = Response;
    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let id = parts
            .extensions
            .get::<RequestId>()
            .copied()
            .unwrap_or(RequestId(Uuid::nil()));
        let token = parts
            .headers
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "));
        let Some(token) = token else {
            return Err(ApiError::response(
                "UNAUTHENTICATED",
                StatusCode::UNAUTHORIZED,
                id,
            ));
        };
        let Some(user) = crate::token::verify_access(&state.signing_key, token) else {
            return Err(ApiError::response(
                "UNAUTHENTICATED",
                StatusCode::UNAUTHORIZED,
                id,
            ));
        };
        // Revocation policy: account eligibility is re-checked on EVERY
        // authenticated request, so a suspended user's already-issued access
        // token is dead immediately (exposure window = 0, not the 15 min TTL).
        match sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM users WHERE id=$1 AND status='ACTIVE')",
        )
        .bind(user)
        .fetch_one(&state.pool)
        .await
        {
            Ok(true) => Ok(AuthUser(user)),
            Ok(false) => Err(ApiError::response(
                "UNAUTHENTICATED",
                StatusCode::UNAUTHORIZED,
                id,
            )),
            Err(_) => Err(ApiError::response(
                "DATABASE_UNAVAILABLE",
                StatusCode::SERVICE_UNAVAILABLE,
                id,
            )),
        }
    }
}

/// Require a role-permission inside a handler; 403 FORBIDDEN on failure.
pub async fn require_permission(
    state: &AppState,
    user: AuthUser,
    permission: &str,
    city: Option<Uuid>,
    boutique: Option<Uuid>,
    request_id: RequestId,
) -> Result<(), Response> {
    match dr_persistence::access::has_permission(&state.pool, user.0, permission, city, boutique)
        .await
    {
        Ok(true) => Ok(()),
        Ok(false) => Err(ApiError::response(
            "FORBIDDEN",
            StatusCode::FORBIDDEN,
            request_id,
        )),
        Err(_) => Err(ApiError::response(
            "DATABASE_UNAVAILABLE",
            StatusCode::SERVICE_UNAVAILABLE,
            request_id,
        )),
    }
}
