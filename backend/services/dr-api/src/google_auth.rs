use crate::{
    ApiError, AppState, RequestId,
    auth::{self, issue_tokens},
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

#[derive(Serialize, ToSchema)]
pub struct GoogleClientResponse {
    pub client_id: Option<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct GoogleLoginBody {
    pub id_token: String,
}

#[derive(Deserialize, ToSchema)]
pub struct OwnerRegisterBody {
    pub challenge_id: Uuid,
    pub code: String,
    pub name: String,
    pub email: String,
    pub id_token: Option<String>,
}

#[derive(Serialize, ToSchema)]
struct NeedPhone {
    code: &'static str,
    email: String,
    name: String,
}

struct GoogleProfile {
    sub: String,
    email: String,
    name: String,
}

fn err(code: &str, status: StatusCode, id: RequestId) -> Response {
    ApiError::response(code, status, id)
}

fn plain(value: &str, max: usize) -> bool {
    let len = value.chars().count();
    (1..=max).contains(&len) && value.chars().all(|c| !c.is_control())
}

fn email_ok(value: &str) -> bool {
    let len = value.chars().count();
    (3..=120).contains(&len)
        && value.chars().all(|c| !c.is_control() && !c.is_whitespace())
        && value.matches('@').count() == 1
        && !value.starts_with('@')
        && !value.ends_with('@')
}

/// Public client id for the Login with Google button. Empty when unset.
#[utoipa::path(get, path = "/api/v1/public/google-client", responses((status = 200, body = GoogleClientResponse)))]
pub async fn google_client(State(state): State<AppState>) -> Json<GoogleClientResponse> {
    Json(GoogleClientResponse {
        client_id: state.google_client_id.clone(),
    })
}

/// Sign in an owner who already linked Google. A new Google user still needs a phone.
#[utoipa::path(post, path = "/api/v1/auth/google", request_body = GoogleLoginBody, responses((status = 200, body = auth::TokenResponse), (status = 404), (status = 401), (status = 503)))]
pub async fn google_login(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    Json(body): Json<GoogleLoginBody>,
) -> Response {
    let Some(client_id) = state.google_client_id.clone() else {
        return err("GOOGLE_NOT_CONFIGURED", StatusCode::SERVICE_UNAVAILABLE, id);
    };
    let profile = match verify_google(&client_id, &body.id_token).await {
        Ok(profile) => profile,
        Err(()) => return err("GOOGLE_INVALID", StatusCode::UNAUTHORIZED, id),
    };
    let row = match sqlx::query("SELECT id, is_admin, status FROM users WHERE google_sub=$1")
        .bind(&profile.sub)
        .fetch_optional(&state.pool)
        .await
    {
        Ok(row) => row,
        Err(_) => return err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    };
    let Some(row) = row else {
        return (
            StatusCode::NOT_FOUND,
            Json(NeedPhone {
                code: "NEED_PHONE",
                email: profile.email,
                name: profile.name,
            }),
        )
            .into_response();
    };
    if row.get::<bool, _>("is_admin") || row.get::<String, _>("status") != "ACTIVE" {
        return err("PASSWORD_LOGIN_REQUIRED", StatusCode::FORBIDDEN, id);
    }
    match issue_tokens(&state, row.get("id"), id).await {
        Ok(response) => response,
        Err(response) => response,
    }
}

/// Phone OTP creates the cloth-owner account. Google is attached only for a new phone.
#[utoipa::path(post, path = "/api/v1/auth/owner-register", request_body = OwnerRegisterBody, responses((status = 200, body = auth::TokenResponse), (status = 400), (status = 401), (status = 403), (status = 409), (status = 503)))]
pub async fn owner_register(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    Json(body): Json<OwnerRegisterBody>,
) -> Response {
    let name = body.name.trim();
    let email = body.email.trim().to_lowercase();
    if !plain(name, 80) || !email_ok(&email) {
        return err("INVALID_REQUEST", StatusCode::BAD_REQUEST, id);
    }
    let google = if let Some(token) = body.id_token.as_deref().filter(|t| !t.is_empty()) {
        let Some(client_id) = state.google_client_id.clone() else {
            return err("GOOGLE_NOT_CONFIGURED", StatusCode::SERVICE_UNAVAILABLE, id);
        };
        match verify_google(&client_id, token).await {
            Ok(profile) => Some(profile),
            Err(()) => return err("GOOGLE_INVALID", StatusCode::UNAUTHORIZED, id),
        }
    } else {
        None
    };
    let mobile: String = match sqlx::query_scalar(
        "SELECT subject_mobile FROM otp_challenges WHERE id=$1 AND consumed_at IS NULL AND expires_at>now()",
    )
    .bind(body.challenge_id)
    .fetch_optional(&state.pool)
    .await
    {
        Ok(Some(mobile)) => mobile,
        Ok(None) => return err("OTP_INVALID", StatusCode::UNAUTHORIZED, id),
        Err(_) => return err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    };
    let existing =
        match sqlx::query("SELECT id, is_admin, status, google_sub FROM users WHERE mobile=$1")
            .bind(&mobile)
            .fetch_optional(&state.pool)
            .await
        {
            Ok(row) => row,
            Err(_) => return err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
        };
    if let Some(row) = &existing {
        if row.get::<bool, _>("is_admin") || row.get::<String, _>("status") != "ACTIVE" {
            return err("PASSWORD_LOGIN_REQUIRED", StatusCode::FORBIDDEN, id);
        }
        if let Some(profile) = &google {
            let current: Option<String> = row.get("google_sub");
            if current.as_deref() != Some(profile.sub.as_str()) {
                return err("PHONE_IN_USE", StatusCode::CONFLICT, id);
            }
        }
    }
    if let Err(e) =
        dr_persistence::identity::verify_otp(&state.pool, body.challenge_id, &body.code).await
    {
        return match e {
            dr_persistence::identity::IdentityError::OtpConsumed => {
                err("OTP_ALREADY_CONSUMED", StatusCode::CONFLICT, id)
            }
            dr_persistence::identity::IdentityError::OtpInvalid => {
                err("OTP_INVALID", StatusCode::UNAUTHORIZED, id)
            }
            _ => err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
        };
    }
    let user_id = if let Some(row) = existing {
        let user_id: Uuid = row.get("id");
        if sqlx::query(
            "UPDATE users SET display_name=COALESCE(NULLIF(btrim(display_name), ''), $2),
             email=COALESCE(email, $3) WHERE id=$1",
        )
        .bind(user_id)
        .bind(name)
        .bind(&email)
        .execute(&state.pool)
        .await
        .is_err()
        {
            return err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id);
        }
        user_id
    } else {
        let sub = google.as_ref().map(|profile| profile.sub.as_str());
        match sqlx::query_scalar(
            "INSERT INTO users (mobile, display_name, email, google_sub) VALUES ($1, $2, $3, $4) RETURNING id",
        )
        .bind(&mobile)
        .bind(name)
        .bind(&email)
        .bind(sub)
        .fetch_one(&state.pool)
        .await
        {
            Ok(user_id) => user_id,
            Err(_) => return err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
        }
    };
    match issue_tokens(&state, user_id, id).await {
        Ok(response) => response,
        Err(response) => response,
    }
}

async fn verify_google(client_id: &str, id_token: &str) -> Result<GoogleProfile, ()> {
    if id_token.len() > 4096
        || id_token
            .chars()
            .any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(());
    }
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .map_err(|_| ())?;
    let response = client
        .get("https://oauth2.googleapis.com/tokeninfo")
        .query(&[("id_token", id_token)])
        .send()
        .await
        .map_err(|_| ())?;
    if !response.status().is_success() {
        return Err(());
    }
    let value: serde_json::Value = response.json().await.map_err(|_| ())?;
    let aud = value.get("aud").and_then(|v| v.as_str()).unwrap_or("");
    let iss = value.get("iss").and_then(|v| v.as_str()).unwrap_or("");
    let sub = value.get("sub").and_then(|v| v.as_str()).unwrap_or("");
    let email = value.get("email").and_then(|v| v.as_str()).unwrap_or("");
    let verified = match value.get("email_verified") {
        Some(serde_json::Value::Bool(ok)) => *ok,
        Some(serde_json::Value::String(ok)) => ok == "true",
        _ => false,
    };
    let name = value
        .get("name")
        .and_then(|v| v.as_str())
        .filter(|name| plain(name, 80))
        .unwrap_or("Owner");
    if aud != client_id
        || !matches!(iss, "accounts.google.com" | "https://accounts.google.com")
        || !verified
        || !plain(sub, 255)
        || !email_ok(email)
    {
        return Err(());
    }
    Ok(GoogleProfile {
        sub: sub.to_owned(),
        email: email.to_lowercase(),
        name: name.to_owned(),
    })
}
