use crate::{
    ApiError, AppState, RequestId,
    access::{AuthUser, require_permission},
    idem,
};
use axum::{
    Extension, Json,
    extract::{Path, State},
    http::HeaderMap,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use dr_persistence::catalog::{self, CatalogError, OfferParams};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

fn err(code: &str, status: StatusCode, id: RequestId) -> Response {
    ApiError::response(code, status, id)
}
fn map(e: CatalogError, id: RequestId) -> Response {
    match e {
        CatalogError::NotFound => err("NOT_FOUND", StatusCode::NOT_FOUND, id),
        CatalogError::Forbidden => err("FORBIDDEN", StatusCode::FORBIDDEN, id),
        CatalogError::InvalidState => err("STATE_CONFLICT", StatusCode::CONFLICT, id),
        CatalogError::OfferExpired => err("OFFER_EXPIRED", StatusCode::CONFLICT, id),
        CatalogError::Evidence | CatalogError::Validation => {
            err("VALIDATION_FAILED", StatusCode::UNPROCESSABLE_ENTITY, id)
        }
        CatalogError::Database(_) => {
            err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id)
        }
    }
}
fn ok(value: serde_json::Value, id: RequestId) -> Response {
    let mut v = value;
    v["request_id"] = serde_json::json!(id.0);
    Json(v).into_response()
}

#[derive(Deserialize, Serialize, ToSchema)]
pub struct RegistrationRequest {
    pub kind: String,
    pub boutique_name: Option<String>,
    pub documents: Vec<Uuid>,
}
#[derive(Deserialize, Serialize, ToSchema)]
pub struct Decision {
    pub decision: String,
    pub reason: Option<String>,
}
#[derive(Deserialize, Serialize, ToSchema)]
pub struct IdentitySubmissionRequest {
    pub purpose: String,
    pub media_id: Uuid,
    /// Required for CUSTOMER_BOOKING — the captured-payment order that
    /// triggered collection (BR-36).
    pub order_id: Option<Uuid>,
}
#[derive(Deserialize, ToSchema)]
pub struct ListingApplicationRequest {
    pub partner_profile_id: Uuid,
    pub category_id: Uuid,
    pub evidence: Vec<Uuid>,
}
#[derive(Deserialize, Serialize, ToSchema)]
pub struct EvidenceRequest {
    pub evidence: Vec<Uuid>,
}
#[derive(Deserialize, Serialize, ToSchema)]
pub struct ValuationRequest {
    pub valuation_paise: i64,
    pub media: Vec<Uuid>,
}
#[derive(Deserialize, Serialize, ToSchema)]
pub struct OfferRequest {
    pub rent_paise: i64,
    pub deposit_paise: i64,
    pub owner_share_bps: i32,
    pub daily_late_paise: i64,
    pub min_commitment_days: i32,
    pub agreement_id: Uuid,
    pub ttl_secs: i64,
}
#[derive(Deserialize, ToSchema)]
pub struct PublicationDecision {
    pub approve: bool,
    /// Required when rejecting; recorded in the audit payload only.
    pub reason: Option<String>,
}
#[derive(Serialize, ToSchema)]
pub struct CatalogEntry {
    pub listing_id: Uuid,
    pub category: String,
    pub rent_paise: i64,
    pub deposit_paise: i64,
}
#[derive(Serialize, ToSchema)]
pub struct CatalogResponse {
    pub items: Vec<CatalogEntry>,
    pub request_id: Uuid,
}

#[utoipa::path(post, path = "/api/v1/partner-applications", request_body = RegistrationRequest)]
pub async fn create_registration(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    headers: HeaderMap,
    Json(body): Json<RegistrationRequest>,
) -> Response {
    if !matches!(body.kind.as_str(), "INDIVIDUAL" | "BOUTIQUE") {
        return err("VALIDATION_FAILED", StatusCode::UNPROCESSABLE_ENTITY, id);
    }
    let bj = serde_json::to_value(&body).unwrap_or_default();
    let probe: idem::Probe = Box::new(move |p| {
        Box::pin(async move {
            let n: Option<uuid::Uuid> = sqlx::query_scalar(
                "SELECT id FROM registration_applications WHERE applicant_user_id=$1 ORDER BY created_at DESC LIMIT 1",
            )
            .bind(user.0)
            .fetch_optional(p)
            .await?;
            Ok(n.map(|i| serde_json::json!({"application_id":i,"revision":1})))
        })
    });
    idem::wrap_p(
        &state,
        user.0,
        "partner.applications.create",
        &headers,
        &bj,
        id,
        || async {
            match catalog::create_registration(
                &state.pool,
                user.0,
                &body.kind,
                body.boutique_name.as_deref(),
                &body.documents,
            )
            .await
            {
                Ok(app) => Ok((
                    StatusCode::OK,
                    serde_json::json!({"application_id":app,"revision":1}),
                )),
                Err(e) => Err(map(e, id)),
            }
        },
        Some(probe),
    )
    .await
}

#[utoipa::path(post, path = "/api/v1/partner-applications/{id}/decisions", request_body = Decision)]
pub async fn decide_registration(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    headers: HeaderMap,
    Path(app): Path<Uuid>,
    Json(body): Json<Decision>,
) -> Response {
    if !matches!(
        body.decision.as_str(),
        "APPROVED" | "REJECTED" | "NEEDS_INFORMATION"
    ) {
        return err("VALIDATION_FAILED", StatusCode::UNPROCESSABLE_ENTITY, id);
    }
    if let Err(r) = require_permission(&state, user, "compliance.review", None, None, id).await {
        return r;
    }
    let bj = serde_json::to_value(&body).unwrap_or_default();
    let probe: idem::Probe = Box::new(move |p| {
        Box::pin(async move {
            let done: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM audit_events WHERE event_type='partner.registration_decision' AND aggregate_id=$1)",
            )
            .bind(app)
            .fetch_one(p)
            .await?;
            if !done {
                return Ok(None);
            }
            let pp: Option<uuid::Uuid> = sqlx::query_scalar(
                "SELECT pp.id FROM partner_profiles pp JOIN registration_applications ra ON ra.applicant_user_id=pp.owner_user_id WHERE ra.id=$1",
            )
            .bind(app)
            .fetch_optional(p)
            .await?;
            Ok(Some(
                serde_json::json!({"application_id":app,"partner_profile_id":pp}),
            ))
        })
    });
    return idem::wrap_p(
        &state,
        user.0,
        &format!("partner.decide.{app}"),
        &headers,
        &bj,
        id,
        || async { decide_registration_inner(&state, id, user, app, body).await },
        Some(probe),
    )
    .await;
}

async fn decide_registration_inner(
    state: &AppState,
    id: RequestId,
    user: AuthUser,
    app: Uuid,
    body: Decision,
) -> Result<(StatusCode, serde_json::Value), Response> {
    match catalog::decide_registration(
        &state.pool,
        app,
        user.0,
        &body.decision,
        body.reason.as_deref(),
    )
    .await
    {
        Ok(partner) => Ok((
            StatusCode::OK,
            serde_json::json!({"application_id":app,"partner_profile_id":partner}),
        )),
        Err(e) => Err(map(e, id)),
    }
}

#[utoipa::path(post, path = "/api/v1/me/identity-submissions", request_body = IdentitySubmissionRequest)]
pub async fn submit_identity(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    headers: HeaderMap,
    Json(body): Json<IdentitySubmissionRequest>,
) -> Response {
    let bj = serde_json::to_value(&body).unwrap_or_default();
    let media = body.media_id;
    let probe: idem::Probe = Box::new(move |p| {
        Box::pin(async move {
            let n: Option<uuid::Uuid> = sqlx::query_scalar(
                "SELECT id FROM identity_submissions WHERE user_id=$1 AND media_id=$2 ORDER BY created_at DESC LIMIT 1",
            )
            .bind(user.0)
            .bind(media)
            .fetch_optional(p)
            .await?;
            Ok(n.map(|i| serde_json::json!({"submission_id":i})))
        })
    });
    return idem::wrap_p(
        &state,
        user.0,
        "identity.submit",
        &headers,
        &bj,
        id,
        || async { submit_identity_inner(&state, id, user, body).await },
        Some(probe),
    )
    .await;
}

async fn submit_identity_inner(
    state: &AppState,
    id: RequestId,
    user: AuthUser,
    body: IdentitySubmissionRequest,
) -> Result<(StatusCode, serde_json::Value), Response> {
    match body.purpose.as_str() {
        "SUPPLIER_APPLICATION" => {
            match catalog::submit_supplier_identity(&state.pool, user.0, body.media_id).await {
                Ok(s) => Ok((StatusCode::OK, serde_json::json!({"submission_id":s}))),
                Err(e) => Err(map(e, id)),
            }
        }
        "CUSTOMER_BOOKING" => {
            let Some(order) = body.order_id else {
                return Err(err(
                    "VALIDATION_FAILED",
                    StatusCode::UNPROCESSABLE_ENTITY,
                    id,
                ));
            };
            match dr_persistence::order_ops::submit_customer_identity(
                &state.pool,
                user.0,
                order,
                body.media_id,
            )
            .await
            {
                Ok(s) => Ok((StatusCode::OK, serde_json::json!({"submission_id":s}))),
                Err(dr_persistence::order_ops::OrderOpsError::VerificationRequired) => {
                    Err(err("PAYMENT_NOT_CAPTURED", StatusCode::CONFLICT, id))
                }
                Err(dr_persistence::order_ops::OrderOpsError::Forbidden) => {
                    Err(err("FORBIDDEN", StatusCode::FORBIDDEN, id))
                }
                Err(dr_persistence::order_ops::OrderOpsError::InvalidState) => {
                    Err(err("STATE_CONFLICT", StatusCode::CONFLICT, id))
                }
                Err(_) => Err(err(
                    "DATABASE_UNAVAILABLE",
                    StatusCode::SERVICE_UNAVAILABLE,
                    id,
                )),
            }
        }
        _ => Err(err(
            "VALIDATION_FAILED",
            StatusCode::UNPROCESSABLE_ENTITY,
            id,
        )),
    }
}

#[utoipa::path(post, path = "/api/v1/identity-submissions/{id}/decisions", request_body = Decision)]
pub async fn decide_identity(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    headers: HeaderMap,
    Path(submission): Path<Uuid>,
    Json(body): Json<Decision>,
) -> Response {
    if !matches!(body.decision.as_str(), "APPROVED" | "REJECTED") {
        return err("VALIDATION_FAILED", StatusCode::UNPROCESSABLE_ENTITY, id);
    }
    if let Err(r) = require_permission(&state, user, "identity.review", None, None, id).await {
        return r;
    }
    let bj = serde_json::to_value(&body).unwrap_or_default();
    let probe: idem::Probe = Box::new(move |p| {
        Box::pin(async move {
            let done: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM verification_decisions WHERE submission_id=$1)",
            )
            .bind(submission)
            .fetch_one(p)
            .await?;
            Ok(if done {
                Some(serde_json::json!({"submission_id":submission}))
            } else {
                None
            })
        })
    });
    return idem::wrap_p(
        &state,
        user.0,
        &format!("identity.decide.{submission}"),
        &headers,
        &bj,
        id,
        || async { decide_identity_inner(&state, id, submission, user, body).await },
        Some(probe),
    )
    .await;
}

async fn decide_identity_inner(
    state: &AppState,
    id: RequestId,
    submission: Uuid,
    user: AuthUser,
    body: Decision,
) -> Result<(StatusCode, serde_json::Value), Response> {
    // Dispatch on purpose: customer approvals also write the reusable
    // customer_verification record (P5).
    let purpose: Option<String> =
        sqlx::query_scalar("SELECT purpose FROM identity_submissions WHERE id=$1")
            .bind(submission)
            .fetch_optional(&state.pool)
            .await
            .unwrap_or(None);
    match purpose.as_deref() {
        Some("CUSTOMER_BOOKING") => {
            match dr_persistence::order_ops::decide_customer_identity(
                &state.pool,
                submission,
                user.0,
                &body.decision,
            )
            .await
            {
                Ok(()) => Ok((
                    StatusCode::OK,
                    serde_json::json!({"submission_id":submission}),
                )),
                Err(_) => Err(err("STATE_CONFLICT", StatusCode::CONFLICT, id)),
            }
        }
        Some("SUPPLIER_APPLICATION") => {
            match catalog::decide_identity(
                &state.pool,
                submission,
                user.0,
                &body.decision,
                body.reason.as_deref(),
            )
            .await
            {
                Ok(()) => Ok((
                    StatusCode::OK,
                    serde_json::json!({"submission_id":submission}),
                )),
                Err(e) => Err(map(e, id)),
            }
        }
        _ => Err(err("NOT_FOUND", StatusCode::NOT_FOUND, id)),
    }
}

#[utoipa::path(post, path = "/api/v1/listing-applications", request_body = ListingApplicationRequest)]
pub async fn create_listing_application(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Json(body): Json<ListingApplicationRequest>,
) -> Response {
    match catalog::submit_listing_application(
        &state.pool,
        body.partner_profile_id,
        user.0,
        body.category_id,
        &body.evidence,
    )
    .await
    {
        Ok(app) => ok(serde_json::json!({"application_id":app,"revision":1}), id),
        Err(e) => map(e, id),
    }
}

#[utoipa::path(post, path = "/api/v1/listing-applications/{id}/evidence-decisions", request_body = Decision)]
pub async fn decide_evidence(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    headers: HeaderMap,
    Path(app): Path<Uuid>,
    Json(body): Json<Decision>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "valuation.review", None, None, id).await {
        return r;
    }
    let bj = serde_json::to_value(&body).unwrap_or_default();
    let probe = idem::audit_done(
        "catalog.evidence_decision",
        app,
        serde_json::json!({"application_id":app}),
    );
    idem::wrap_p(
        &state,
        user.0,
        &format!("evidence.decide.{app}"),
        &headers,
        &bj,
        id,
        || async {
            match catalog::decide_evidence(
                &state.pool,
                app,
                user.0,
                &body.decision,
                body.reason.as_deref(),
            )
            .await
            {
                Ok(()) => Ok((StatusCode::OK, serde_json::json!({"application_id":app}))),
                Err(e) => Err(map(e, id)),
            }
        },
        Some(probe),
    )
    .await
}

#[utoipa::path(post, path = "/api/v1/listing-applications/{id}/evidence", request_body = EvidenceRequest)]
pub async fn resubmit_evidence(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(app): Path<Uuid>,
    Json(body): Json<EvidenceRequest>,
) -> Response {
    match catalog::resubmit_evidence(&state.pool, app, user.0, &body.evidence).await {
        Ok(()) => ok(serde_json::json!({"application_id":app}), id),
        Err(e) => map(e, id),
    }
}

#[utoipa::path(post, path = "/api/v1/listing-applications/{id}/valuations", request_body = ValuationRequest)]
pub async fn create_valuation(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    headers: HeaderMap,
    Path(app): Path<Uuid>,
    Json(body): Json<ValuationRequest>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "valuation.review", None, None, id).await {
        return r;
    }
    let bj = serde_json::to_value(&body).unwrap_or_default();
    let probe: idem::Probe = Box::new(move |p| {
        Box::pin(async move {
            let n: Option<uuid::Uuid> = sqlx::query_scalar(
                "SELECT id FROM valuation_reports WHERE application_id=$1 ORDER BY version DESC LIMIT 1",
            )
            .bind(app)
            .fetch_optional(p)
            .await?;
            Ok(n.map(|i| serde_json::json!({"valuation_id":i})))
        })
    });
    idem::wrap_p(
        &state,
        user.0,
        &format!("valuation.create.{app}"),
        &headers,
        &bj,
        id,
        || async {
            match catalog::create_valuation(
                &state.pool,
                app,
                user.0,
                body.valuation_paise,
                &body.media,
            )
            .await
            {
                Ok(v) => Ok((StatusCode::OK, serde_json::json!({"valuation_id":v}))),
                Err(e) => Err(map(e, id)),
            }
        },
        Some(probe),
    )
    .await
}

#[utoipa::path(post, path = "/api/v1/listing-applications/{id}/offers", request_body = OfferRequest)]
pub async fn create_offer(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    headers: HeaderMap,
    Path(app): Path<Uuid>,
    Json(body): Json<OfferRequest>,
) -> Response {
    // BR-13/14: rent/deposit needs pricing.set; owner share needs owner_share.set.
    for permission in ["pricing.set", "owner_share.set"] {
        if let Err(r) = require_permission(&state, user, permission, None, None, id).await {
            return r;
        }
    }
    let bj = serde_json::to_value(&body).unwrap_or_default();
    let probe: idem::Probe = Box::new(move |p| {
        Box::pin(async move {
            let n: Option<uuid::Uuid> = sqlx::query_scalar(
                "SELECT id FROM offers WHERE application_id=$1 ORDER BY version DESC LIMIT 1",
            )
            .bind(app)
            .fetch_optional(p)
            .await?;
            Ok(n.map(|i| serde_json::json!({"offer_id":i})))
        })
    });
    idem::wrap_p(
        &state,
        user.0,
        &format!("offer.create.{app}"),
        &headers,
        &bj,
        id,
        || async { create_offer_inner(&state, id, app, body).await },
        Some(probe),
    )
    .await
}

async fn create_offer_inner(
    state: &AppState,
    id: RequestId,
    app: Uuid,
    body: OfferRequest,
) -> Result<(StatusCode, serde_json::Value), Response> {
    match catalog::create_offer(
        &state.pool,
        app,
        &OfferParams {
            rent_paise: body.rent_paise,
            deposit_paise: body.deposit_paise,
            owner_share_bps: body.owner_share_bps,
            daily_late_paise: body.daily_late_paise,
            min_commitment_days: body.min_commitment_days,
            agreement_id: body.agreement_id,
            ttl_secs: body.ttl_secs,
        },
    )
    .await
    {
        Ok(o) => Ok((StatusCode::OK, serde_json::json!({"offer_id":o}))),
        Err(e) => Err(map(e, id)),
    }
}

#[utoipa::path(post, path = "/api/v1/offers/{id}/acceptances")]
pub async fn accept_offer(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    headers: HeaderMap,
    Path(offer): Path<Uuid>,
) -> Response {
    let probe: idem::Probe = Box::new(move |p| {
        Box::pin(async move {
            let st: Option<String> = sqlx::query_scalar("SELECT state FROM offers WHERE id=$1")
                .bind(offer)
                .fetch_optional(p)
                .await?;
            Ok(match st.as_deref() {
                Some("ACCEPTED") => Some(serde_json::json!({"offer_id":offer,"accepted":true})),
                _ => None,
            })
        })
    });
    idem::wrap_p(
        &state,
        user.0,
        &format!("offer.accept.{offer}"),
        &headers,
        &serde_json::json!({}),
        id,
        || async {
            match catalog::accept_offer(&state.pool, offer, user.0).await {
                Ok(()) => Ok((
                    StatusCode::OK,
                    serde_json::json!({"offer_id":offer,"accepted":true}),
                )),
                Err(e) => Err(map(e, id)),
            }
        },
        Some(probe),
    )
    .await
}

#[utoipa::path(post, path = "/api/v1/listing-applications/{id}/publication-decisions", request_body = PublicationDecision)]
pub async fn publication_decision(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(app): Path<Uuid>,
    Json(body): Json<PublicationDecision>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "publication.approve", None, None, id).await {
        return r;
    }
    if !body.approve
        && body
            .reason
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .is_empty()
    {
        return err("REASON_REQUIRED", StatusCode::UNPROCESSABLE_ENTITY, id);
    }
    match catalog::publication_decision(
        &state.pool,
        app,
        user.0,
        body.approve,
        body.reason.as_deref(),
    )
    .await
    {
        Ok(listing) => ok(
            serde_json::json!({"application_id":app,"listing_id":listing}),
            id,
        ),
        Err(e) => map(e, id),
    }
}

#[utoipa::path(post, path = "/api/v1/listings/{id}/renewal-acceptances")]
pub async fn renew_commitment(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(listing): Path<Uuid>,
) -> Response {
    match catalog::renew_commitment(&state.pool, listing, user.0).await {
        Ok(()) => ok(serde_json::json!({"listing_id":listing,"renewed":true}), id),
        Err(e) => map(e, id),
    }
}

#[utoipa::path(get, path = "/api/v1/catalog", responses((status = 200, body = CatalogResponse)))]
pub async fn get_catalog(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
) -> Response {
    match catalog::catalog(&state.pool).await {
        Ok(items) => Json(CatalogResponse {
            items: items
                .into_iter()
                .map(
                    |(listing_id, category, rent_paise, deposit_paise)| CatalogEntry {
                        listing_id,
                        category,
                        rent_paise,
                        deposit_paise,
                    },
                )
                .collect(),
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

/// Public listing detail (customer site): terms, units and commitment end.
#[utoipa::path(get, path = "/api/v1/listings/{id}")]
pub async fn get_listing(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    Path(listing): Path<Uuid>,
) -> Response {
    match catalog::listing_detail(&state.pool, listing).await {
        Ok(Some(detail)) => {
            Json(serde_json::json!({"listing_id":listing,"detail":detail,"request_id":id.0}))
                .into_response()
        }
        Ok(None) => err("NOT_FOUND", StatusCode::NOT_FOUND, id),
        Err(e) => map(e, id),
    }
}

#[utoipa::path(get, path = "/api/v1/agreements/{id}",
    responses((status = 200, body = serde_json::Value), (status = 404, body = ApiError)))]
/// Read-only view of an immutable agreement version — the offer references
/// it by id; the client displays the real version text + content hash.
pub async fn agreement(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    _user: AuthUser,
    Path(agreement_id): Path<Uuid>,
) -> Response {
    // The agreement must be linked to an offer visible to this partner
    // (owner or active member of that offer's partner profile).
    match sqlx::query_as::<_, (String, String, Vec<u8>, chrono::DateTime<chrono::Utc>, String)>(
        "SELECT av.kind,av.version,av.body_hash,av.effective_at,av.body FROM agreement_versions av WHERE av.id=$1 AND EXISTS(SELECT 1 FROM offers o JOIN listing_applications la ON la.id=o.application_id JOIN partner_profiles p ON p.id=la.partner_profile_id WHERE o.agreement_id=av.id AND (p.owner_user_id=$2 OR EXISTS(SELECT 1 FROM boutique_memberships bm WHERE bm.boutique_id=(SELECT b.id FROM boutiques b WHERE b.partner_profile_id=p.id) AND bm.user_id=$2 AND bm.revoked_at IS NULL)))",
    )
    .bind(agreement_id)
    .bind(_user.0)
    .fetch_optional(&state.pool)
    .await
    {
        Ok(Some((kind, version, hash, effective, body))) => Json(serde_json::json!({
            "kind": kind,
            "version": version,
            "body": body,
            "body_hash": hash.iter().map(|b| format!("{b:02x}")).collect::<String>(),
            "effective_at": effective.to_rfc3339(),
            "request_id": id.0,
        }))
        .into_response(),
        Ok(None) => err("NOT_FOUND", StatusCode::NOT_FOUND, id),
        Err(_) => err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    }
}

async fn attach_public_image(
    state: &AppState,
    slot: &mut serde_json::Map<String, serde_json::Value>,
) {
    let Some(raw) = slot.get("image_id").and_then(serde_json::Value::as_str) else {
        return;
    };
    let Ok(id) = Uuid::parse_str(raw) else {
        return;
    };
    let Ok(asset) = dr_persistence::media::get_asset(&state.pool, id).await else {
        return;
    };
    if asset.classification == "PUBLIC" && asset.state == "FINALIZED" {
        slot.insert(
            "image_url".to_string(),
            serde_json::Value::String(crate::media::public_download_path(id, &state.signing_key)),
        );
    }
}

async fn attach_dress_urls(state: &AppState, payload: &mut serde_json::Value) {
    let Some(items) = payload
        .as_object_mut()
        .and_then(|root| root.get_mut("items"))
        .and_then(|value| value.as_array_mut())
    else {
        return;
    };
    for item in items {
        if let Some(slot) = item.as_object_mut() {
            attach_public_image(state, slot).await;
        }
    }
}

async fn attach_showcase_urls(state: &AppState, payload: &mut serde_json::Value) {
    let Some(root) = payload.as_object_mut() else {
        return;
    };
    if let Some(slides) = root
        .get_mut("slides")
        .and_then(|value| value.as_array_mut())
    {
        for slide in slides {
            if let Some(slot) = slide.as_object_mut() {
                attach_public_image(state, slot).await;
            }
        }
    }
    if let Some(tiles) = root.get_mut("tiles").and_then(|value| value.as_array_mut()) {
        for tile in tiles {
            if let Some(slot) = tile.as_object_mut() {
                attach_public_image(state, slot).await;
            }
        }
    }
    if let Some(slot) = root
        .get_mut("editorial")
        .and_then(|value| value.as_object_mut())
    {
        attach_public_image(state, slot).await;
    }
}

/// Public landing sections — published only, no auth.
#[utoipa::path(get, path = "/api/v1/public/landing", responses((status = 200)))]
pub async fn public_landing(State(state): State<AppState>) -> Response {
    match dr_persistence::admin_ops::landing_public(&state.pool).await {
        Ok(sections) => {
            let mut map = serde_json::Map::new();
            for (key, mut payload) in sections {
                if key == "showcase" {
                    attach_showcase_urls(&state, &mut payload).await;
                }
                if key == "dresses" {
                    attach_dress_urls(&state, &mut payload).await;
                }
                map.insert(key, payload);
            }
            Json(serde_json::json!({"sections": map})).into_response()
        }
        Err(_) => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({"error":"unavailable"})),
        )
            .into_response(),
    }
}
