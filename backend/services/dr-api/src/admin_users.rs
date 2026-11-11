//! Staff account management endpoints. All are gated by the `users.manage`
//! permission; deeper privilege checks (escalation, dominance, last-manager)
//! live in dr_persistence::user_admin.
use crate::{
    ApiError, AppState, RequestId,
    access::{AuthUser, require_permission},
    idem,
};
use axum::{
    Extension, Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use dr_persistence::user_admin::{self, Grant, NewUser, StatusAction, UserAdminError};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Deserialize, ToSchema)]
pub struct GrantBody {
    pub role_key: String,
    pub city_id: Option<Uuid>,
}
#[derive(Deserialize, ToSchema)]
pub struct CreateUserRequest {
    pub mobile: String,
    pub display_name: Option<String>,
    pub login_id: String,
    pub temp_password: String,
    pub grants: Vec<GrantBody>,
    pub confirm_existing: Option<bool>,
}
#[derive(Deserialize, ToSchema)]
pub struct UpdateUserRequest {
    pub display_name: Option<String>,
    pub login_id: Option<String>,
}
#[derive(Deserialize, ToSchema)]
pub struct PasswordResetRequest {
    pub temp_password: String,
}
#[derive(Deserialize, ToSchema)]
pub struct SuspendRequest {
    pub reason: Option<String>,
}
#[derive(Deserialize, ToSchema)]
pub struct RevokeBindingRequest {
    /// Audit reason; trimmed, empty becomes absent, max 500 Unicode scalar values.
    #[schema(max_length = 500)]
    pub reason: Option<String>,
}
#[derive(Deserialize, ToSchema)]
pub struct GrantRoleRequest {
    pub role_key: String,
    pub city_id: Option<Uuid>,
    /// Audit reason; trimmed, empty becomes absent, max 500 Unicode scalar values.
    #[schema(max_length = 500)]
    pub reason: Option<String>,
}
#[derive(Serialize, ToSchema)]
pub struct CreatedUserResponse {
    pub user_id: Uuid,
    pub promoted: bool,
    pub request_id: Uuid,
}
#[derive(Serialize, ToSchema)]
pub struct BindingResponse {
    pub binding_id: Uuid,
    pub request_id: Uuid,
}

/// Audit-reason limit, counted in Unicode scalar values (`chars().count()`),
/// not bytes — so multi-byte characters count once each.
const MAX_REASON_CHARS: usize = 500;

/// Trim a caller-supplied reason; empty-after-trim becomes `None`.
fn normalize_reason(reason: Option<&str>) -> Option<String> {
    reason
        .map(str::trim)
        .filter(|r| !r.is_empty())
        .map(String::from)
}

fn check_reason_len(reason: &Option<String>, id: RequestId) -> Option<Response> {
    reason
        .as_ref()
        .is_some_and(|r| r.chars().count() > MAX_REASON_CHARS)
        .then(|| err("REASON_TOO_LONG", StatusCode::UNPROCESSABLE_ENTITY, id))
}

fn err(code: &str, status: StatusCode, id: RequestId) -> Response {
    ApiError::response(code, status, id)
}

fn map(e: UserAdminError, id: RequestId) -> Response {
    let (code, status) = match &e {
        UserAdminError::Forbidden => ("FORBIDDEN", StatusCode::FORBIDDEN),
        UserAdminError::Escalation => ("ROLE_ESCALATION", StatusCode::FORBIDDEN),
        UserAdminError::NotFound => ("NOT_FOUND", StatusCode::NOT_FOUND),
        UserAdminError::MobileExistsConfirmRequired { display_name } => {
            return (
                StatusCode::CONFLICT,
                Json(ApiError {
                    code: "MOBILE_EXISTS_CONFIRM_REQUIRED".into(),
                    message: "MOBILE_EXISTS_CONFIRM_REQUIRED".into(),
                    fields: json!({"existing_display_name":display_name}),
                    request_id: id.0,
                }),
            )
                .into_response();
        }
        UserAdminError::AlreadyStaff => ("USER_ALREADY_STAFF", StatusCode::CONFLICT),
        UserAdminError::LoginIdTaken => ("LOGIN_ID_TAKEN", StatusCode::CONFLICT),
        UserAdminError::SelfAction => ("SELF_ACTION", StatusCode::CONFLICT),
        UserAdminError::LastUserManager => ("LAST_USER_MANAGER", StatusCode::CONFLICT),
        UserAdminError::InvalidMobile => ("INVALID_MOBILE", StatusCode::UNPROCESSABLE_ENTITY),
        UserAdminError::InvalidLoginId => ("INVALID_LOGIN_ID", StatusCode::UNPROCESSABLE_ENTITY),
        UserAdminError::WeakPassword => ("WEAK_PASSWORD", StatusCode::UNPROCESSABLE_ENTITY),
        UserAdminError::UnknownRole => ("UNKNOWN_ROLE", StatusCode::UNPROCESSABLE_ENTITY),
        UserAdminError::UnknownCity => ("UNKNOWN_CITY", StatusCode::UNPROCESSABLE_ENTITY),
        UserAdminError::Database(_) => ("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE),
    };
    err(code, status, id)
}

async fn gate(state: &AppState, user: AuthUser, id: RequestId) -> Result<(), Response> {
    require_permission(state, user, "users.manage", None, None, id).await
}

#[utoipa::path(post, path = "/api/v1/admin/users", request_body = CreateUserRequest,
    responses((status = 201, body = CreatedUserResponse), (status = 401, body = ApiError), (status = 403, body = ApiError), (status = 409, body = ApiError), (status = 422, body = ApiError)))]
pub async fn create_user(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if let Err(r) = gate(&state, user, id).await {
        return r;
    }
    let req: CreateUserRequest = match serde_json::from_value(body.clone()) {
        Ok(r) => r,
        Err(_) => return err("VALIDATION_FAILED", StatusCode::UNPROCESSABLE_ENTITY, id),
    };
    if req.grants.is_empty() {
        return err("VALIDATION_FAILED", StatusCode::UNPROCESSABLE_ENTITY, id);
    }
    idem::wrap(
        &state,
        user.0,
        "user.create",
        &headers,
        &body,
        id,
        || async {
            match user_admin::create_user(
                &state.pool,
                user.0,
                NewUser {
                    mobile: req.mobile,
                    display_name: req.display_name,
                    login_id: req.login_id,
                    temp_password: req.temp_password,
                    grants: req
                        .grants
                        .into_iter()
                        .map(|g| Grant {
                            role_key: g.role_key,
                            city_id: g.city_id,
                        })
                        .collect(),
                    confirm_existing: req.confirm_existing.unwrap_or(false),
                },
            )
            .await
            {
                Ok(c) => Ok((
                    StatusCode::CREATED,
                    json!({"user_id":c.user_id,"promoted":c.promoted}),
                )),
                Err(e) => Err(map(e, id)),
            }
        },
    )
    .await
}

#[utoipa::path(patch, path = "/api/v1/admin/users/{id}", request_body = UpdateUserRequest,
    responses((status = 200), (status = 401, body = ApiError), (status = 403, body = ApiError), (status = 404, body = ApiError), (status = 409, body = ApiError), (status = 422, body = ApiError)))]
pub async fn update_user(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(target): Path<Uuid>,
    Json(body): Json<UpdateUserRequest>,
) -> Response {
    if let Err(r) = gate(&state, user, id).await {
        return r;
    }
    match user_admin::update_user(
        &state.pool,
        user.0,
        target,
        body.display_name,
        body.login_id,
    )
    .await
    {
        Ok(()) => Json(json!({"ok":true,"request_id":id.0})).into_response(),
        Err(e) => map(e, id),
    }
}

#[utoipa::path(post, path = "/api/v1/admin/users/{id}/password-reset", request_body = PasswordResetRequest,
    responses((status = 200), (status = 401, body = ApiError), (status = 403, body = ApiError), (status = 404, body = ApiError), (status = 409, body = ApiError), (status = 422, body = ApiError)))]
pub async fn reset_password(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(target): Path<Uuid>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if let Err(r) = gate(&state, user, id).await {
        return r;
    }
    let req: PasswordResetRequest = match serde_json::from_value(body.clone()) {
        Ok(r) => r,
        Err(_) => return err("VALIDATION_FAILED", StatusCode::UNPROCESSABLE_ENTITY, id),
    };
    idem::wrap(
        &state,
        user.0,
        "user.password_reset",
        &headers,
        &body,
        id,
        || async {
            match user_admin::reset_password(&state.pool, user.0, target, &req.temp_password).await
            {
                Ok(()) => Ok((StatusCode::OK, json!({"ok":true}))),
                Err(e) => Err(map(e, id)),
            }
        },
    )
    .await
}

#[utoipa::path(post, path = "/api/v1/admin/users/{id}/suspend", request_body = SuspendRequest,
    responses((status = 200), (status = 401, body = ApiError), (status = 403, body = ApiError), (status = 404, body = ApiError), (status = 409, body = ApiError)))]
pub async fn suspend_user(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(target): Path<Uuid>,
    Json(body): Json<SuspendRequest>,
) -> Response {
    if let Err(r) = gate(&state, user, id).await {
        return r;
    }
    match user_admin::set_status(
        &state.pool,
        user.0,
        target,
        StatusAction::Suspend,
        body.reason,
    )
    .await
    {
        Ok(()) => Json(json!({"ok":true,"request_id":id.0})).into_response(),
        Err(e) => map(e, id),
    }
}

#[utoipa::path(post, path = "/api/v1/admin/users/{id}/reactivate",
    responses((status = 200), (status = 401, body = ApiError), (status = 403, body = ApiError), (status = 404, body = ApiError)))]
pub async fn reactivate_user(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(target): Path<Uuid>,
) -> Response {
    if let Err(r) = gate(&state, user, id).await {
        return r;
    }
    match user_admin::set_status(&state.pool, user.0, target, StatusAction::Reactivate, None).await
    {
        Ok(()) => Json(json!({"ok":true,"request_id":id.0})).into_response(),
        Err(e) => map(e, id),
    }
}

#[utoipa::path(post, path = "/api/v1/admin/users/{id}/roles", request_body = GrantRoleRequest,
    responses((status = 201, body = BindingResponse), (status = 401, body = ApiError), (status = 403, body = ApiError), (status = 404, body = ApiError), (status = 422, body = ApiError)))]
pub async fn grant_role(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(target): Path<Uuid>,
    Json(body): Json<GrantRoleRequest>,
) -> Response {
    if let Err(r) = gate(&state, user, id).await {
        return r;
    }
    let reason = normalize_reason(body.reason.as_deref());
    if let Some(r) = check_reason_len(&reason, id) {
        return r;
    }
    match user_admin::grant_role(
        &state.pool,
        user.0,
        target,
        &body.role_key,
        body.city_id,
        reason.as_deref(),
    )
    .await
    {
        Ok(binding_id) => (
            StatusCode::CREATED,
            Json(BindingResponse {
                binding_id,
                request_id: id.0,
            }),
        )
            .into_response(),
        Err(e) => map(e, id),
    }
}

#[utoipa::path(delete, path = "/api/v1/admin/role-bindings/{binding_id}", request_body = Option<RevokeBindingRequest>,
    responses((status = 200), (status = 401, body = ApiError), (status = 403, body = ApiError), (status = 404, body = ApiError), (status = 409, body = ApiError)))]
pub async fn revoke_binding(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(binding_id): Path<Uuid>,
    body: Option<Json<RevokeBindingRequest>>,
) -> Response {
    let reason = normalize_reason(body.and_then(|b| b.0.reason).as_deref());
    if let Some(r) = check_reason_len(&reason, id) {
        return r;
    }
    if let Err(r) = gate(&state, user, id).await {
        return r;
    }
    match user_admin::revoke_binding(&state.pool, user.0, binding_id, reason.as_deref()).await {
        Ok(()) => Json(json!({"ok":true,"request_id":id.0})).into_response(),
        Err(e) => map(e, id),
    }
}

#[cfg(test)]
mod reason_tests {
    use super::*;

    #[test]
    fn empty_and_whitespace_normalize_to_none() {
        assert_eq!(normalize_reason(None), None);
        assert_eq!(normalize_reason(Some("")), None);
        assert_eq!(normalize_reason(Some("   \t\n  ")), None);
    }

    #[test]
    fn trims_and_keeps_reason() {
        assert_eq!(
            normalize_reason(Some("  staffing coverage  ")),
            Some("staffing coverage".to_string())
        );
    }

    #[test]
    fn limit_counts_unicode_scalars() {
        // 500 ASCII chars accepted
        let exact = "x".repeat(500);
        assert!(check_reason_len(&Some(exact), RequestId(Uuid::nil())).is_none());
        // 501 rejected
        let over = "x".repeat(501);
        assert!(check_reason_len(&Some(over), RequestId(Uuid::nil())).is_some());
        // 500 multi-byte chars still accepted — counted as chars, not bytes
        let unicode = "é".repeat(500);
        assert!(check_reason_len(&Some(unicode), RequestId(Uuid::nil())).is_none());
        let unicode_over = "é".repeat(501);
        assert!(check_reason_len(&Some(unicode_over), RequestId(Uuid::nil())).is_some());
    }
}
