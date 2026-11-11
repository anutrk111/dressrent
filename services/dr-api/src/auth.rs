use crate::{ApiError, AppState, RequestId, access::AuthUser, token};
use axum::{
    Extension, Json,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use dr_persistence::identity::{self, IdentityError};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Deserialize, ToSchema)]
pub struct OtpRequest {
    pub mobile: String,
}
#[derive(Deserialize, ToSchema)]
pub struct OtpVerify {
    pub challenge_id: Uuid,
    pub code: String,
}
#[derive(Deserialize, ToSchema)]
pub struct RefreshRequest {
    pub refresh_token: String,
}
#[derive(Deserialize, ToSchema)]
pub struct PasswordLoginRequest {
    pub login_id: String,
    pub password: String,
}

#[derive(Deserialize, ToSchema)]
pub struct AdminFactorRequest {
    pub factor_token: String,
    pub pin: String,
}
#[derive(Deserialize, ToSchema)]
pub struct PasswordChangeRequest {
    pub change_token: String,
    pub new_password: String,
}
#[derive(Deserialize, ToSchema)]
pub struct MyPasswordRequest {
    pub current_password: String,
    pub new_password: String,
}
#[derive(Serialize, ToSchema)]
pub struct ChallengeResponse {
    pub challenge_id: Uuid,
    pub expires_at: chrono::DateTime<chrono::Utc>,
    pub request_id: Uuid,
}
#[derive(Serialize, ToSchema)]
pub struct TokenResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub user_id: Uuid,
    pub admin_factor_required: bool,
    pub factor_token: Option<String>,
    pub password_change_required: bool,
    pub change_token: Option<String>,
    pub request_id: Uuid,
}
#[derive(Serialize, ToSchema)]
pub struct MeResponse {
    pub user_id: Uuid,
    pub mobile: String,
    pub display_name: Option<String>,
    pub is_admin: bool,
    pub permissions: Vec<String>,
    pub request_id: Uuid,
}

fn err(code: &str, status: StatusCode, id: RequestId) -> Response {
    ApiError::response(code, status, id)
}

async fn issue_tokens(state: &AppState, user: Uuid, id: RequestId) -> Result<Response, Response> {
    let session = identity::create_session(&state.pool, user, None)
        .await
        .map_err(|_| err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id))?;
    Ok(Json(TokenResponse {
        access_token: token::sign_access(&state.signing_key, user),
        refresh_token: session.refresh_token,
        user_id: user,
        admin_factor_required: false,
        factor_token: None,
        password_change_required: false,
        change_token: None,
        request_id: id.0,
    })
    .into_response())
}

#[utoipa::path(post, path = "/api/v1/auth/otp/request", request_body = OtpRequest,
    responses((status = 200, body = ChallengeResponse), (status = 429, body = ApiError)))]
pub async fn otp_request(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    Json(body): Json<OtpRequest>,
) -> Response {
    let mobile = body.mobile.trim();
    if !(mobile.len() >= 8
        && mobile.len() <= 16
        && mobile.bytes().all(|b| b.is_ascii_digit() || b == b'+'))
    {
        return err("VALIDATION_FAILED", StatusCode::UNPROCESSABLE_ENTITY, id);
    }
    let code = state
        .otp_fixed_code
        .clone()
        .unwrap_or_else(dr_persistence::crypto::random_otp);
    let challenge = match identity::request_otp(&state.pool, mobile, &code).await {
        Ok(c) => c,
        Err(IdentityError::RateLimited) => {
            return err("OTP_RATE_LIMITED", StatusCode::TOO_MANY_REQUESTS, id);
        }
        Err(_) => return err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    };
    // Codes never appear in responses or logs.
    if state.otp.send(mobile, &code).await.is_err() {
        return err("OTP_DELIVERY_FAILED", StatusCode::SERVICE_UNAVAILABLE, id);
    }
    Json(ChallengeResponse {
        challenge_id: challenge.id,
        expires_at: challenge.expires_at,
        request_id: id.0,
    })
    .into_response()
}

#[utoipa::path(post, path = "/api/v1/auth/otp/verify", request_body = OtpVerify,
    responses((status = 200, body = TokenResponse), (status = 401, body = ApiError)))]
pub async fn otp_verify(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    Json(body): Json<OtpVerify>,
) -> Response {
    if let Err(e) = identity::verify_otp(&state.pool, body.challenge_id, &body.code).await {
        return match e {
            IdentityError::OtpConsumed => err("OTP_ALREADY_CONSUMED", StatusCode::CONFLICT, id),
            IdentityError::OtpInvalid => err("OTP_INVALID", StatusCode::UNAUTHORIZED, id),
            _ => err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
        };
    }
    // Challenge consumed; resolve the subject mobile.
    let mobile: String = match sqlx::query_scalar(
        "SELECT subject_mobile FROM otp_challenges WHERE id=$1 AND consumed_at IS NOT NULL",
    )
    .bind(body.challenge_id)
    .fetch_one(&state.pool)
    .await
    {
        Ok(m) => m,
        Err(_) => return err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    };
    let (user_id, is_admin) = match identity::upsert_user(&state.pool, &mobile).await {
        Ok(u) => u,
        Err(IdentityError::UserSuspended) => {
            return err("USER_SUSPENDED", StatusCode::FORBIDDEN, id);
        }
        Err(_) => return err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    };
    if is_admin {
        // Stronger admin login: OTP first factor, provisioned PIN second factor.
        return Json(TokenResponse {
            access_token: String::new(),
            refresh_token: String::new(),
            user_id,
            admin_factor_required: true,
            factor_token: Some(token::sign_factor(
                &state.signing_key,
                user_id,
                body.challenge_id,
            )),
            password_change_required: false,
            change_token: None,
            request_id: id.0,
        })
        .into_response();
    }
    match issue_tokens(&state, user_id, id).await {
        Ok(r) => r,
        Err(r) => r,
    }
}

#[utoipa::path(post, path = "/api/v1/auth/admin-factor", request_body = AdminFactorRequest,
    responses((status = 200, body = TokenResponse), (status = 401, body = ApiError)))]
pub async fn admin_factor(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    Json(body): Json<AdminFactorRequest>,
) -> Response {
    let Some((user_id, challenge)) = token::verify_factor(&state.signing_key, &body.factor_token)
    else {
        return err("FACTOR_INVALID", StatusCode::UNAUTHORIZED, id);
    };
    match identity::admin_factor_begin_attempt(&state.pool, user_id, challenge).await {
        Ok(identity::FactorGate::Proceed) => {}
        Ok(identity::FactorGate::Locked) => {
            let _ = sqlx::query("INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,'auth.admin_factor_locked',$2,'{}')")
                .bind(user_id)
                .bind(challenge)
                .execute(&state.pool)
                .await;
            return err("FACTOR_LOCKED", StatusCode::TOO_MANY_REQUESTS, id);
        }
        Err(_) => return err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    }
    let stored: Option<Vec<u8>> = match sqlx::query_scalar(
        "SELECT admin_pin_hash FROM users WHERE id=$1 AND is_admin AND status='ACTIVE'",
    )
    .bind(user_id)
    .fetch_optional(&state.pool)
    .await
    {
        Ok(v) => v.flatten(),
        Err(_) => return err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    };
    let Some(hash) = stored else {
        return err("ADMIN_NOT_PROVISIONED", StatusCode::FORBIDDEN, id);
    };
    if !dr_persistence::crypto::ct_eq(
        &hash,
        &identity::admin_pin_hash(&state.signing_key, &body.pin).await,
    ) {
        return err("FACTOR_INVALID", StatusCode::UNAUTHORIZED, id);
    }
    // One session per factor challenge: concurrent/replayed correct PINs lose.
    match identity::admin_factor_consume(&state.pool, challenge).await {
        Ok(true) => {}
        Ok(false) => return err("FACTOR_INVALID", StatusCode::UNAUTHORIZED, id),
        Err(_) => return err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    }
    match issue_tokens(&state, user_id, id).await {
        Ok(r) => r,
        Err(r) => r,
    }
}

#[utoipa::path(post, path = "/api/v1/auth/refresh", request_body = RefreshRequest,
    responses((status = 200, body = TokenResponse), (status = 401, body = ApiError)))]
pub async fn refresh(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    Json(body): Json<RefreshRequest>,
) -> Response {
    match identity::rotate_refresh(&state.pool, &body.refresh_token).await {
        Ok(session) => Json(TokenResponse {
            access_token: token::sign_access(&state.signing_key, session.user_id),
            refresh_token: session.refresh_token,
            user_id: session.user_id,
            admin_factor_required: false,
            factor_token: None,
            password_change_required: false,
            change_token: None,
            request_id: id.0,
        })
        .into_response(),
        Err(IdentityError::RefreshReused) => err("REFRESH_REUSED", StatusCode::UNAUTHORIZED, id),
        Err(IdentityError::RefreshInvalid) => err("REFRESH_INVALID", StatusCode::UNAUTHORIZED, id),
        Err(_) => err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    }
}

#[utoipa::path(get, path = "/api/v1/me", responses((status = 200, body = MeResponse), (status = 401, body = ApiError)))]
pub async fn me(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
) -> Response {
    let row = match sqlx::query(
        "SELECT mobile,display_name,is_admin FROM users WHERE id=$1 AND status='ACTIVE'",
    )
    .bind(user.0)
    .fetch_optional(&state.pool)
    .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return err("UNAUTHENTICATED", StatusCode::UNAUTHORIZED, id),
        Err(_) => return err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    };
    use sqlx::Row;
    let permissions = dr_persistence::access::effective_permissions(&state.pool, user.0)
        .await
        .unwrap_or_default();
    Json(MeResponse {
        user_id: user.0,
        mobile: row.get("mobile"),
        display_name: row.get("display_name"),
        is_admin: row.get("is_admin"),
        permissions,
        request_id: id.0,
    })
    .into_response()
}

#[utoipa::path(post, path = "/api/v1/auth/logout", request_body = RefreshRequest,
    responses((status = 200), (status = 400, body = ApiError)))]
/// Revoke the refresh session for the presented token (logout).
/// Stateless access JWTs already issued stay valid until expiry — revocation
/// stops future refresh rotations only.
pub async fn logout(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    Json(body): Json<RefreshRequest>,
) -> Response {
    match identity::revoke_refresh(&state.pool, &body.refresh_token).await {
        Ok(revoked) => {
            Json(serde_json::json!({"revoked":revoked,"request_id":id.0})).into_response()
        }
        Err(_) => err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    }
}

/// ID + password login for operations accounts (admin/staff). Uniform
/// INVALID_CREDENTIALS; 5 misses lock the id for 15 minutes (durable).
#[utoipa::path(post, path = "/api/v1/auth/password-login", request_body = PasswordLoginRequest,
    responses((status = 200, body = TokenResponse), (status = 401, body = ApiError), (status = 429, body = ApiError)))]
pub async fn password_login(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    Json(body): Json<PasswordLoginRequest>,
) -> Response {
    match identity::password_login(&state.pool, &body.login_id, &body.password).await {
        Ok(identity::PasswordLoginOutcome::Session(user_id)) => {
            let _ = sqlx::query("INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,'auth.password_login',$1,'{}')")
                .bind(user_id)
                .execute(&state.pool)
                .await;
            match issue_tokens(&state, user_id, id).await {
                Ok(r) => r,
                Err(r) => r,
            }
        }
        // Forced first-login change: no session until the password moves.
        Ok(identity::PasswordLoginOutcome::ChangeRequired { user, pwv }) => Json(TokenResponse {
            access_token: String::new(),
            refresh_token: String::new(),
            user_id: user,
            admin_factor_required: false,
            factor_token: None,
            password_change_required: true,
            change_token: Some(token::sign_pw_change(&state.signing_key, user, pwv)),
            request_id: id.0,
        })
        .into_response(),
        Err(IdentityError::LoginLocked) => err("LOGIN_LOCKED", StatusCode::TOO_MANY_REQUESTS, id),
        Err(IdentityError::InvalidCredentials) => {
            err("INVALID_CREDENTIALS", StatusCode::UNAUTHORIZED, id)
        }
        Err(_) => err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    }
}

/// Completes a forced change: the pw_change token carries the password
/// version it was issued against, so it is invalid after one use.
#[utoipa::path(post, path = "/api/v1/auth/password-change", request_body = PasswordChangeRequest,
    responses((status = 200, body = TokenResponse), (status = 401, body = ApiError), (status = 422, body = ApiError)))]
pub async fn password_change(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    Json(body): Json<PasswordChangeRequest>,
) -> Response {
    let Some((user, pwv)) = token::verify_pw_change(&state.signing_key, &body.change_token) else {
        return err("CHANGE_TOKEN_INVALID", StatusCode::UNAUTHORIZED, id);
    };
    match identity::complete_password_change(&state.pool, user, pwv, &body.new_password).await {
        Ok(()) => match issue_tokens(&state, user, id).await {
            Ok(r) => r,
            Err(r) => r,
        },
        Err(IdentityError::ChangeTokenInvalid) => {
            err("CHANGE_TOKEN_INVALID", StatusCode::UNAUTHORIZED, id)
        }
        Err(IdentityError::WeakPassword) => {
            err("WEAK_PASSWORD", StatusCode::UNPROCESSABLE_ENTITY, id)
        }
        Err(IdentityError::PasswordReused) => {
            err("PASSWORD_REUSED", StatusCode::UNPROCESSABLE_ENTITY, id)
        }
        Err(_) => err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    }
}

/// Self-service change for a signed-in user: verifies the current password
/// (feeding the same lockout as login), rotates the password and revokes all
/// existing refresh sessions before returning fresh tokens.
#[utoipa::path(post, path = "/api/v1/me/password", request_body = MyPasswordRequest,
    responses((status = 200, body = TokenResponse), (status = 401, body = ApiError), (status = 422, body = ApiError), (status = 429, body = ApiError)))]
pub async fn change_my_password(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Json(body): Json<MyPasswordRequest>,
) -> Response {
    match identity::change_my_password(
        &state.pool,
        user.0,
        &body.current_password,
        &body.new_password,
    )
    .await
    {
        Ok(()) => match issue_tokens(&state, user.0, id).await {
            Ok(r) => r,
            Err(r) => r,
        },
        Err(IdentityError::InvalidCredentials) => {
            err("INVALID_CREDENTIALS", StatusCode::UNAUTHORIZED, id)
        }
        Err(IdentityError::LoginLocked) => err("LOGIN_LOCKED", StatusCode::TOO_MANY_REQUESTS, id),
        Err(IdentityError::WeakPassword) => {
            err("WEAK_PASSWORD", StatusCode::UNPROCESSABLE_ENTITY, id)
        }
        Err(IdentityError::PasswordReused) => {
            err("PASSWORD_REUSED", StatusCode::UNPROCESSABLE_ENTITY, id)
        }
        Err(_) => err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    }
}
