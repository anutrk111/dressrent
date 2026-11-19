use crate::{ApiError, AppState, RequestId, access::AuthUser, token};
use axum::{
    Extension, Json,
    body::Bytes,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use dr_persistence::media::{self, MediaError};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

const URL_TTL_SECS: i64 = 300;

#[derive(Deserialize, ToSchema)]
pub struct UploadIntent {
    pub purpose: String,
    pub declared_mime: String,
    pub size_bytes: i64,
}
#[derive(Serialize, ToSchema)]
pub struct UrlResponse {
    pub media_id: Uuid,
    pub url: String,
    pub expires_at: chrono::DateTime<chrono::Utc>,
    pub request_id: Uuid,
}
#[derive(Serialize, ToSchema)]
pub struct FinalizeResponse {
    pub media_id: Uuid,
    pub state: String,
    pub revision: i32,
    pub request_id: Uuid,
}
#[derive(Deserialize)]
pub struct SignedQuery {
    pub exp: i64,
    pub sig: String,
}

fn err(code: &str, status: StatusCode, id: RequestId) -> Response {
    ApiError::response(code, status, id)
}

pub(crate) fn public_download_path(id: Uuid, key: &[u8]) -> String {
    signed_url("download", id, key).0
}

fn signed_url(action: &str, id: Uuid, key: &[u8]) -> (String, i64) {
    let exp = chrono::Utc::now().timestamp() + URL_TTL_SECS;
    let sig = token::media_signature(key, action, id, exp);
    (
        format!("/api/v1/media/{id}/content?exp={exp}&sig={sig}"),
        exp,
    )
}

#[utoipa::path(post, path = "/api/v1/media/upload-intents", request_body = UploadIntent,
    responses((status = 200, body = UrlResponse)))]
pub async fn upload_intent(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Json(body): Json<UploadIntent>,
) -> Response {
    let Some(classification) = media::purpose_classification(&body.purpose) else {
        return err("VALIDATION_FAILED", StatusCode::UNPROCESSABLE_ENTITY, id);
    };
    if !media::mime_allowed(&body.declared_mime)
        || body.size_bytes <= 0
        || body.size_bytes as usize > media::MAX_UPLOAD_BYTES
    {
        return err("VALIDATION_FAILED", StatusCode::UNPROCESSABLE_ENTITY, id);
    }
    let asset = match media::create_asset(
        &state.pool,
        user.0,
        &body.purpose,
        classification,
        &body.declared_mime,
    )
    .await
    {
        Ok(a) => a,
        Err(_) => return err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    };
    let (url, exp) = signed_url("upload", asset.id, &state.signing_key);
    Json(UrlResponse {
        media_id: asset.id,
        url,
        expires_at: chrono::DateTime::from_timestamp(exp, 0).unwrap_or_default(),
        request_id: id.0,
    })
    .into_response()
}

pub async fn upload_content(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    Path(media_id): Path<Uuid>,
    Query(query): Query<SignedQuery>,
    body: Bytes,
) -> Response {
    if !token::media_url_valid(
        &state.signing_key,
        "upload",
        media_id,
        query.exp,
        &query.sig,
    ) {
        return err("FORBIDDEN", StatusCode::FORBIDDEN, id);
    }
    if body.is_empty() || body.len() > media::MAX_UPLOAD_BYTES {
        return err("PAYLOAD_TOO_LARGE", StatusCode::PAYLOAD_TOO_LARGE, id);
    }
    // Existence check preserves 404 semantics; the claim below is the
    // authoritative gate for who may write bytes.
    if let Err(e) = media::get_asset(&state.pool, media_id).await {
        return match e {
            MediaError::NotFound => err("NOT_FOUND", StatusCode::NOT_FOUND, id),
            _ => err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
        };
    }
    let Some(mime) = media::sniff_mime(&body) else {
        return err("MEDIA_TYPE_REJECTED", StatusCode::UNPROCESSABLE_ENTITY, id);
    };
    // Claim the upload slot BEFORE writing bytes — a finalized/claimed
    // asset can no longer be overwritten by a replayed signed URL. The
    // attempt key is immutable per claim: a superseded claimant's late
    // write lands on an orphan key, never on the committed object.
    let claim = match media::claim_upload(&state.pool, media_id).await {
        Ok(Some(c)) => c,
        Ok(None) => return err("MEDIA_STATE_INVALID", StatusCode::CONFLICT, id),
        Err(_) => return err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    };
    if state
        .storage
        .put(&claim.attempt_key, body.to_vec())
        .await
        .is_err()
    {
        let _ = media::release_upload_claim(&state.pool, media_id, claim.token).await;
        return err("STORAGE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id);
    }
    match media::mark_uploaded(
        &state.pool,
        media_id,
        claim.token,
        &claim.attempt_key,
        mime,
        body.len() as i64,
    )
    .await
    {
        Ok(()) => {
            Json(serde_json::json!({"media_id":media_id,"state":"UPLOADED","request_id":id.0}))
                .into_response()
        }
        Err(_) => {
            // Do NOT release on commit failure — another claimant may hold
            // the slot; releasing with our token is a no-op anyway.
            err("MEDIA_STATE_INVALID", StatusCode::CONFLICT, id)
        }
    }
}

#[utoipa::path(post, path = "/api/v1/media/{id}/finalize",
    responses((status = 200, body = FinalizeResponse), (status = 409, body = ApiError)))]
pub async fn finalize(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(media_id): Path<Uuid>,
) -> Response {
    let asset = match media::get_asset(&state.pool, media_id).await {
        Ok(a) => a,
        Err(MediaError::NotFound) => return err("NOT_FOUND", StatusCode::NOT_FOUND, id),
        Err(_) => return err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    };
    if asset.owner != user.0 {
        return err("NOT_FOUND", StatusCode::NOT_FOUND, id);
    }
    match media::finalize(&state.pool, media_id).await {
        Ok(()) => Json(FinalizeResponse {
            media_id,
            state: "FINALIZED".into(),
            revision: 1,
            request_id: id.0,
        })
        .into_response(),
        Err(_) => err("MEDIA_STATE_INVALID", StatusCode::CONFLICT, id),
    }
}

/// Read authorization: owner, PUBLIC for any user, IDENTITY requires
/// identity.review, EVIDENCE/PRIVATE require media.private.read.
async fn download_allowed(state: &AppState, user: AuthUser, asset: &media::MediaAsset) -> bool {
    if asset.owner == user.0 || asset.classification == "PUBLIC" {
        return true;
    }
    let permission = match asset.classification.as_str() {
        "IDENTITY" => "identity.review",
        _ => "media.private.read",
    };
    dr_persistence::access::has_permission(&state.pool, user.0, permission, None, None)
        .await
        .unwrap_or(false)
}

#[utoipa::path(post, path = "/api/v1/media/{id}/download-intent",
    responses((status = 200, body = UrlResponse), (status = 403, body = ApiError)))]
pub async fn download_intent(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(media_id): Path<Uuid>,
) -> Response {
    let asset = match media::get_asset(&state.pool, media_id).await {
        Ok(a) => a,
        Err(MediaError::NotFound) => return err("NOT_FOUND", StatusCode::NOT_FOUND, id),
        Err(_) => return err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    };
    if asset.state != "FINALIZED" {
        return err("MEDIA_STATE_INVALID", StatusCode::CONFLICT, id);
    }
    if !download_allowed(&state, user, &asset).await {
        return err("FORBIDDEN", StatusCode::FORBIDDEN, id);
    }
    let (url, exp) = signed_url("download", asset.id, &state.signing_key);
    Json(UrlResponse {
        media_id: asset.id,
        url,
        expires_at: chrono::DateTime::from_timestamp(exp, 0).unwrap_or_default(),
        request_id: id.0,
    })
    .into_response()
}

pub async fn download_content(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    Path(media_id): Path<Uuid>,
    Query(query): Query<SignedQuery>,
) -> Response {
    if !token::media_url_valid(
        &state.signing_key,
        "download",
        media_id,
        query.exp,
        &query.sig,
    ) {
        return err("FORBIDDEN", StatusCode::FORBIDDEN, id);
    }
    let asset = match media::get_asset(&state.pool, media_id).await {
        Ok(a) => a,
        Err(MediaError::NotFound) => return err("NOT_FOUND", StatusCode::NOT_FOUND, id),
        Err(_) => return err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    };
    if asset.state != "FINALIZED" {
        return err("MEDIA_STATE_INVALID", StatusCode::CONFLICT, id);
    }
    match state.storage.get(&asset.storage_key).await {
        Ok(bytes) => {
            let mime = media::sniff_mime(&bytes).unwrap_or("application/octet-stream");
            (
                [
                    (axum::http::header::CONTENT_TYPE, mime),
                    (axum::http::header::CACHE_CONTROL, "private, no-store"),
                    (axum::http::header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
                ],
                bytes,
            )
                .into_response()
        }
        Err(_) => err("STORAGE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    }
}
