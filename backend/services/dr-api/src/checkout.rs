use crate::{
    ApiError, AppState, RequestId,
    access::{AuthUser, require_permission},
    idem,
};
use axum::{
    Extension, Json,
    body::Bytes,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use dr_persistence::checkout::{self, CheckoutError, QuoteItem};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use utoipa::ToSchema;
use uuid::Uuid;

fn err(code: &str, status: StatusCode, id: RequestId) -> Response {
    ApiError::response(code, status, id)
}
fn map(e: CheckoutError, id: RequestId) -> Response {
    match e {
        CheckoutError::NotFound => err("NOT_FOUND", StatusCode::NOT_FOUND, id),
        CheckoutError::Forbidden => err("FORBIDDEN", StatusCode::FORBIDDEN, id),
        CheckoutError::HoldExpired | CheckoutError::Expired => {
            err("HOLD_EXPIRED", StatusCode::CONFLICT, id)
        }
        CheckoutError::InvalidSignature => err("INVALID_SIGNATURE", StatusCode::UNAUTHORIZED, id),
        CheckoutError::UnitConflict => err("UNIT_UNAVAILABLE", StatusCode::CONFLICT, id),
        CheckoutError::CapacityExceeded => err("CAPACITY_EXCEEDED", StatusCode::CONFLICT, id),
        CheckoutError::RefundCap => err("REFUND_CAP_EXCEEDED", StatusCode::CONFLICT, id),
        CheckoutError::InvalidState => err("STATE_CONFLICT", StatusCode::CONFLICT, id),
        CheckoutError::PaymentMismatch => err("PAYMENT_MISMATCH", StatusCode::CONFLICT, id),
        CheckoutError::OrderRefConflict => err("ORDER_REF_CONFLICT", StatusCode::CONFLICT, id),
        CheckoutError::InvalidEvent => err("INVALID_EVENT", StatusCode::UNPROCESSABLE_ENTITY, id),
        CheckoutError::Policy(code) => {
            let status = if code == "QUOTE_STALE" {
                StatusCode::CONFLICT
            } else {
                StatusCode::UNPROCESSABLE_ENTITY
            };
            err(code, status, id)
        }
        CheckoutError::EventConflict => err("EVENT_CONFLICT", StatusCode::CONFLICT, id),
        CheckoutError::IdempotencyConflict => err("IDEMPOTENCY_CONFLICT", StatusCode::CONFLICT, id),
        CheckoutError::Database(_) => {
            err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id)
        }
    }
}
fn ok(v: serde_json::Value, id: RequestId) -> Response {
    let mut v = v;
    v["request_id"] = serde_json::json!(id.0);
    Json(v).into_response()
}

#[derive(Deserialize, Serialize, ToSchema)]
pub struct QuoteItemBody {
    pub unit_id: Uuid,
    pub rental_start: String,
    pub rental_end: String,
    pub delivery_slot_id: Option<Uuid>,
    pub pickup_slot_id: Option<Uuid>,
    pub delivery_visit_key: Option<String>,
    pub pickup_visit_key: Option<String>,
    pub delivery_pincode: Option<String>,
}
#[derive(Deserialize, Serialize, ToSchema)]
pub struct QuoteRequest {
    pub items: Vec<QuoteItemBody>,
}
#[derive(Deserialize, Serialize, ToSchema)]
pub struct CheckoutRequest {
    pub quote_id: Uuid,
    pub agreement_id: Uuid,
    pub agreement_accepted: bool,
}
#[derive(Deserialize, ToSchema)]
pub struct RefundRequest {
    pub amount_paise: i64,
    pub business_ref: String,
    pub order_item_id: Uuid,
    /// RENT or DEPOSIT - refunds are limited per item component.
    pub component: String,
}
#[derive(Serialize, ToSchema)]
pub struct ReconciliationRow {
    pub kind: String,
    pub id: Uuid,
    pub reference: String,
    pub state: String,
    pub attempts: i32,
    pub last_error: Option<String>,
    pub amount_paise: Option<i64>,
}
#[derive(Serialize, ToSchema)]
pub struct ReconciliationResponse {
    pub items: Vec<ReconciliationRow>,
    pub request_id: Uuid,
}
#[derive(Serialize, ToSchema)]
pub struct QuoteResponse {
    pub quote_id: Uuid,
    /// Server-computed totals — authoritative; clients must display these,
    /// never their own estimate (rounding/charge periods live server-side).
    pub total_rent_paise: i64,
    pub total_deposit_paise: i64,
    pub request_id: Uuid,
}
#[derive(Serialize, ToSchema)]
pub struct CheckoutResponse {
    pub checkout_session_id: Uuid,
    pub hold_expires_at: String,
    /// DB server time — clients use this to skew-correct hold countdowns (C-3).
    pub server_now: String,
    pub request_id: Uuid,
}
#[derive(Serialize, ToSchema)]
pub struct PaymentOrderResponse {
    pub payment_id: Uuid,
    pub amount_paise: i64,
    /// Real provider order id (order_...) when a driver is configured;
    /// null for the internal placeholder used by mock/dev flows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider_order_id: Option<String>,
    pub request_id: Uuid,
}
#[derive(Serialize, ToSchema)]
pub struct OrderItemView {
    pub order_item_id: Uuid,
    pub state: String,
    pub rent_paise: i64,
    pub deposit_paise: i64,
    pub rental_start: String,
    pub rental_end: String,
}
#[derive(Serialize, ToSchema)]
pub struct OrderResponse {
    pub order_id: Uuid,
    pub order_ref: String,
    pub state: String,
    pub items: usize,
    pub item_details: Vec<OrderItemView>,
    pub request_id: Uuid,
}

#[utoipa::path(post, path = "/api/v1/quotes", request_body = QuoteRequest, responses((status = 200, body = QuoteResponse)))]
pub async fn create_quote(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    headers: HeaderMap,
    Json(body): Json<QuoteRequest>,
) -> Response {
    let request = serde_json::to_value(&body).unwrap_or_default();
    idem::wrap(
        &state,
        user.0,
        "quote.create",
        &headers,
        &request,
        id,
        || async {
            let items: Vec<QuoteItem> = body
                .items
                .iter()
                .map(|i| QuoteItem {
                    unit_id: i.unit_id,
                    rental_start: i.rental_start.clone(),
                    rental_end: i.rental_end.clone(),
                    delivery_slot_id: i.delivery_slot_id,
                    pickup_slot_id: i.pickup_slot_id,
                    delivery_visit_key: i.delivery_visit_key.clone(),
                    pickup_visit_key: i.pickup_visit_key.clone(),
                    delivery_pincode: i.delivery_pincode.clone(),
                })
                .collect();
            let quote = checkout::create_quote(&state.pool, user.0, &items)
                .await
                .map_err(|e| map(e, id))?;
            let totals: (i64, i64) = sqlx::query_as(
                "SELECT total_rent_paise,total_deposit_paise FROM quotes WHERE id=$1",
            )
            .bind(quote)
            .fetch_one(&state.pool)
            .await
            .map_err(|_| err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id))?;
            Ok((
                StatusCode::OK,
                serde_json::json!({
                    "quote_id": quote,
                    "total_rent_paise": totals.0,
                    "total_deposit_paise": totals.1,
                }),
            ))
        },
    )
    .await
}

#[utoipa::path(post, path = "/api/v1/checkout-sessions", request_body = CheckoutRequest, responses((status = 200, body = CheckoutResponse)))]
pub async fn create_checkout(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    headers: HeaderMap,
    Json(body): Json<CheckoutRequest>,
) -> Response {
    if !body.agreement_accepted {
        return err("VALIDATION_FAILED", StatusCode::UNPROCESSABLE_ENTITY, id);
    }
    let request = serde_json::to_value(&body).unwrap_or_default();
    idem::wrap(
        &state,
        user.0,
        "checkout.create",
        &headers,
        &request,
        id,
        || async {
            let session =
                checkout::create_checkout(&state.pool, user.0, body.quote_id, body.agreement_id)
                    .await
                    .map_err(|e| map(e, id))?;
            let expiry: chrono::DateTime<chrono::Utc> =
                sqlx::query_scalar("SELECT hold_expires_at FROM checkout_sessions WHERE id=$1")
                    .bind(session)
                    .fetch_one(&state.pool)
                    .await
                    .map_err(|_| {
                        err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id)
                    })?;
            let server_now: chrono::DateTime<chrono::Utc> = sqlx::query_scalar("SELECT now()")
                .fetch_one(&state.pool)
                .await
                .map_err(|_| err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id))?;
            // Fire-and-forget analytics — spawned task, errors swallowed
            // inside Ga4Client::send; can never affect checkout.
            if let Some(ga) = state.analytics.clone() {
                let mut ev =
                    dr_integrations::analytics::AnalyticsEvent::new("checkout_created", "api");
                ev.prop("has_agreement", serde_json::json!(true));
                tokio::spawn(async move { ga.send(&ev).await });
            }
            Ok((
                StatusCode::OK,
                serde_json::json!({
                    "checkout_session_id": session,
                    "hold_expires_at": expiry.to_rfc3339(),
                    "server_now": server_now.to_rfc3339()
                }),
            ))
        },
    )
    .await
}

#[utoipa::path(post, path = "/api/v1/checkout-sessions/{id}/payment-orders", responses((status = 200, body = PaymentOrderResponse)))]
pub async fn create_payment_order(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(session): Path<Uuid>,
) -> Response {
    let (payment, amount) = match checkout::create_payment_order(&state.pool, user.0, session).await
    {
        Ok(v) => v,
        Err(e) => return map(e, id),
    };
    // Provider order creation: when PAYMENT is configured for razorpay with
    // credentials, create the real provider order and store its id. Failure
    // is fail-closed — we never hand the client a fake/placeholder order.
    let provider_order_id = match razorpay_order(&state, payment, amount, id).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    Json(PaymentOrderResponse {
        payment_id: payment,
        amount_paise: amount,
        provider_order_id,
        request_id: id.0,
    })
    .into_response()
}

/// Selected PAYMENT adapter captured on AppState at startup from the
/// validated runtime config — never re-read from env per request.
fn payment_adapter(state: &AppState) -> &str {
    state.payment_adapter.as_str()
}

/// Create a provider order when PAYMENT_ADAPTER=razorpay. Any missing,
/// disabled, mismatched, undecryptable, or store-error state is a hard API
/// error — never a mock/placeholder order. Ok(None) ONLY for an explicit
/// mock/disabled adapter selection.
async fn razorpay_order(
    state: &AppState,
    payment: Uuid,
    amount: i64,
    id: RequestId,
) -> Result<Option<String>, Response> {
    match payment_adapter(state) {
        "mock" | "disabled" => return Ok(None),
        "razorpay" => {}
        other => {
            return Err(err(
                &format!("PAYMENT_ADAPTER_UNSUPPORTED:{other}"),
                StatusCode::SERVICE_UNAVAILABLE,
                id,
            ));
        }
    }
    let stored = match dr_persistence::integrations::get(&state.pool, "PAYMENT").await {
        Ok(Some(c)) => c,
        Ok(None) => {
            return Err(err(
                "PAYMENT_NOT_CONFIGURED",
                StatusCode::SERVICE_UNAVAILABLE,
                id,
            ));
        }
        Err(_) => {
            return Err(err(
                "DATABASE_UNAVAILABLE",
                StatusCode::SERVICE_UNAVAILABLE,
                id,
            ));
        }
    };
    if stored.provider != "razorpay" {
        return Err(err(
            "PAYMENT_PROVIDER_MISMATCH",
            StatusCode::SERVICE_UNAVAILABLE,
            id,
        ));
    }
    if !stored.enabled {
        return Err(err(
            "INTEGRATION_DISABLED",
            StatusCode::SERVICE_UNAVAILABLE,
            id,
        ));
    }
    let Some(keyring) = state.integrations.keyring.as_ref() else {
        return Err(err(
            "ENCRYPTION_KEY_UNAVAILABLE",
            StatusCode::SERVICE_UNAVAILABLE,
            id,
        ));
    };
    let secrets = match keyring.open_map(
        stored.key_id.as_deref(),
        stored.secret_nonce.as_deref(),
        stored.secret_ciphertext.as_deref(),
        &dr_integrations::secret_box::aad("PAYMENT", "razorpay", &stored.environment),
    ) {
        Ok(m) => m,
        Err(_) => {
            return Err(err(
                "INTEGRATION_SECRET_UNREADABLE",
                StatusCode::SERVICE_UNAVAILABLE,
                id,
            ));
        }
    };
    let (Some(key_id), Some(key_secret)) = (secrets.get("key_id"), secrets.get("key_secret"))
    else {
        return Err(err(
            "PAYMENT_NOT_CONFIGURED",
            StatusCode::SERVICE_UNAVAILABLE,
            id,
        ));
    };
    // Serialize order creation per payment: SELECT ... FOR UPDATE locks
    // the payment row for the whole check -> provider-call -> persist
    // sequence, so concurrent requests (any instance) cannot both create
    // provider orders. The row lock is held during the provider HTTP call,
    // bounded by the client's 15s request timeout; on provider failure the
    // transaction rolls back and the lock releases for the next caller.
    // A lookup/claim/persist error is a hard failure — never "no order".
    // (Reuse of OUR stored id only; no Razorpay-side idempotency claim.)
    let mut tx = match state.pool.begin().await {
        Ok(t) => t,
        Err(_) => {
            return Err(err(
                "DATABASE_UNAVAILABLE",
                StatusCode::SERVICE_UNAVAILABLE,
                id,
            ));
        }
    };
    let existing: Option<String> = match sqlx::query_scalar::<_, Option<String>>(
        "SELECT provider_order_id FROM payments WHERE id=$1 FOR UPDATE",
    )
    .bind(payment)
    .fetch_one(&mut *tx)
    .await
    {
        Ok(v) => v,
        Err(_) => {
            return Err(err(
                "DATABASE_UNAVAILABLE",
                StatusCode::SERVICE_UNAVAILABLE,
                id,
            ));
        }
    };
    // The persistence layer writes the payment's own UUID as a placeholder
    // for the mock flow; only a different, non-empty value is a real
    // provider order and may be reused.
    if let Some(existing) = existing
        && !existing.is_empty()
        && existing != payment.to_string()
    {
        let _ = tx.rollback().await;
        return Ok(Some(existing));
    }
    let client = dr_integrations::drivers::razorpay::RazorpayClient::with_base_url(
        key_id.clone(),
        key_secret.clone(),
        state
            .razorpay_base_url
            .clone()
            .unwrap_or_else(|| "https://api.razorpay.com".into()),
    );
    let order_id = match client.create_order(amount, &payment.to_string()).await {
        Ok(v) => v,
        Err(_) => {
            let _ = tx.rollback().await;
            return Err(err(
                "PROVIDER_UNAVAILABLE",
                StatusCode::SERVICE_UNAVAILABLE,
                id,
            ));
        }
    };
    if sqlx::query("UPDATE payments SET provider_order_id=$2 WHERE id=$1")
        .bind(payment)
        .bind(&order_id)
        .execute(&mut *tx)
        .await
        .is_err()
    {
        let _ = tx.rollback().await;
        return Err(err(
            "DATABASE_UNAVAILABLE",
            StatusCode::SERVICE_UNAVAILABLE,
            id,
        ));
    }
    if tx.commit().await.is_err() {
        return Err(err(
            "DATABASE_UNAVAILABLE",
            StatusCode::SERVICE_UNAVAILABLE,
            id,
        ));
    }
    Ok(Some(order_id))
}

#[derive(Deserialize, ToSchema)]
pub struct PaymentVerifyRequest {
    /// Razorpay payment id (pay_...) from the checkout callback.
    pub payment_id: String,
    /// Razorpay checkout signature for order_id|payment_id.
    pub signature: String,
}
#[derive(Serialize, ToSchema)]
pub struct PaymentVerifyResponse {
    /// HMAC signature over order_id|payment_id validated under key_secret.
    /// False for bad/missing signatures and non-applicable states.
    pub signature_valid: bool,
    /// Provider-reported payment status (authorized/captured/failed/...)
    /// or a local token (not_applicable/bad_signature).
    pub payment_status: String,
    /// True ONLY when the provider status is exactly "captured". An
    /// "authorized" payment is signature-valid but NOT captured — the API
    /// and UI must never present it as paid. Capture stays authoritative
    /// through the signed webhook -> provider_events -> worker flow.
    pub captured: bool,
    pub request_id: Uuid,
}

/// Client-return verification: validates the Razorpay checkout signature
/// (HMAC-SHA256 of order_id|payment_id under key_secret) and confirms the
/// payment status provider-side. This NEVER marks an order paid — capture
/// stays authoritative through the signed webhook -> provider_events ->
/// worker transaction. A forged or mismatched callback simply reports
/// verified=false.
#[utoipa::path(post, path = "/api/v1/checkout-sessions/{id}/payment-verify", request_body = PaymentVerifyRequest, responses((status = 200, body = PaymentVerifyResponse)))]
pub async fn verify_payment_callback(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(session): Path<Uuid>,
    Json(body): Json<PaymentVerifyRequest>,
) -> Response {
    // Owner check via the session's payment row.
    let order_id: Option<String> = match sqlx::query_scalar(
        "SELECT p.provider_order_id FROM payments p JOIN checkout_sessions cs ON cs.id=p.checkout_session_id WHERE p.checkout_session_id=$1 AND cs.user_id=$2",
    )
    .bind(session)
    .bind(user.0)
    .fetch_optional(&state.pool)
    .await
    {
        Ok(v) => v,
        Err(_) => return err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    };
    let Some(order_id) = order_id.filter(|s| !s.is_empty() && !s.starts_with("pay_")) else {
        // No razorpay order on this session (mock flow or missing config).
        return Json(PaymentVerifyResponse {
            signature_valid: false,
            payment_status: "not_applicable".into(),
            captured: false,
            request_id: id.0,
        })
        .into_response();
    };
    // Same adapter gate as order creation: only an explicit mock adapter
    // may report not_applicable; razorpay selection requires a real,
    // enabled, decryptable config — lookup errors are 503, never
    // "not_configured" or a false success.
    if matches!(payment_adapter(&state), "mock" | "disabled") {
        return Json(PaymentVerifyResponse {
            signature_valid: false,
            payment_status: "not_applicable".into(),
            captured: false,
            request_id: id.0,
        })
        .into_response();
    }
    let stored = match dr_persistence::integrations::get(&state.pool, "PAYMENT").await {
        Ok(Some(c)) if c.provider == "razorpay" && c.enabled => c,
        Ok(Some(_)) => {
            return err(
                "PAYMENT_PROVIDER_MISMATCH",
                StatusCode::SERVICE_UNAVAILABLE,
                id,
            );
        }
        Ok(None) => {
            return err(
                "PAYMENT_NOT_CONFIGURED",
                StatusCode::SERVICE_UNAVAILABLE,
                id,
            );
        }
        Err(_) => {
            return err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id);
        }
    };
    let Some(keyring) = state.integrations.keyring.as_ref() else {
        return err(
            "ENCRYPTION_KEY_UNAVAILABLE",
            StatusCode::SERVICE_UNAVAILABLE,
            id,
        );
    };
    let secrets = match keyring.open_map(
        stored.key_id.as_deref(),
        stored.secret_nonce.as_deref(),
        stored.secret_ciphertext.as_deref(),
        &dr_integrations::secret_box::aad("PAYMENT", "razorpay", &stored.environment),
    ) {
        Ok(m) => m,
        Err(_) => {
            return err(
                "INTEGRATION_SECRET_UNREADABLE",
                StatusCode::SERVICE_UNAVAILABLE,
                id,
            );
        }
    };
    let Some(key_secret) = secrets.get("key_secret") else {
        return err(
            "PAYMENT_NOT_CONFIGURED",
            StatusCode::SERVICE_UNAVAILABLE,
            id,
        );
    };
    let sig_ok = dr_integrations::drivers::razorpay::verify_payment_signature(
        key_secret.as_bytes(),
        &order_id,
        &body.payment_id,
        &body.signature,
    );
    if !sig_ok {
        return Json(PaymentVerifyResponse {
            signature_valid: false,
            payment_status: "bad_signature".into(),
            captured: false,
            request_id: id.0,
        })
        .into_response();
    }
    // Signature valid — confirm status provider-side (authoritative).
    let (Some(key_id), Some(ks)) = (secrets.get("key_id"), secrets.get("key_secret")) else {
        return err(
            "PAYMENT_NOT_CONFIGURED",
            StatusCode::SERVICE_UNAVAILABLE,
            id,
        );
    };
    let client = dr_integrations::drivers::razorpay::RazorpayClient::with_base_url(
        key_id.clone(),
        ks.clone(),
        state
            .razorpay_base_url
            .clone()
            .unwrap_or_else(|| "https://api.razorpay.com".into()),
    );
    // Provider lookup failure is a non-success ERROR — never reported as
    // a verification result.
    let v = match client.fetch_payment(&body.payment_id).await {
        Ok(v) => v,
        Err(_) => {
            return err("PROVIDER_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id);
        }
    };
    let status = v["status"].as_str().unwrap_or("unknown").to_owned();
    // Signature was already validated above; captured is true ONLY for an
    // exact "captured" provider status — "authorized" is not paid.
    Json(PaymentVerifyResponse {
        signature_valid: true,
        payment_status: status.clone(),
        captured: status == "captured",
        request_id: id.0,
    })
    .into_response()
}

/// Signed webhook: authenticate the RAW bytes with the keyed gateway secret
/// (constant-time), durably store + queue, and acknowledge only then. The
/// worker owns the capture transaction and its retries (PAY-01/PAY-02).
/// Provider-specific header/algorithm mapping belongs to the adapter once a
/// provider is named; HMAC-SHA256 over the raw body is the baseline scheme.
#[utoipa::path(post, path = "/api/v1/integrations/payments/webhook")]
pub async fn payment_webhook(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let Some(secret) = state.webhook_secret.as_ref() else {
        return err(
            "WEBHOOK_NOT_CONFIGURED",
            StatusCode::SERVICE_UNAVAILABLE,
            id,
        );
    };
    if body.len() > 64 * 1024 {
        return err("PAYLOAD_TOO_LARGE", StatusCode::PAYLOAD_TOO_LARGE, id);
    }
    let supplied = headers
        .get("x-provider-signature")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    let expected =
        dr_persistence::crypto::to_hex(&dr_persistence::crypto::hmac_sha256(secret, &body));
    if supplied.is_empty()
        || !dr_persistence::crypto::ct_eq(supplied.as_bytes(), expected.as_bytes())
    {
        return err("INVALID_SIGNATURE", StatusCode::UNAUTHORIZED, id);
    }
    match checkout::receive_event(&state.pool, &body).await {
        Ok(checkout::Receipt::Accepted) => {
            ok(serde_json::json!({"accepted":true,"duplicate":false}), id)
        }
        Ok(checkout::Receipt::Duplicate) => {
            ok(serde_json::json!({"accepted":true,"duplicate":true}), id)
        }
        Err(e) => map(e, id),
    }
}

/// Razorpay webhook: verifies `X-Razorpay-Signature` = hex HMAC-SHA256 of
/// the RAW body keyed by the configured webhook secret (decrypted from the
/// PAYMENT/razorpay integration config), then feeds the same durable
/// provider_events inbox as the generic gateway webhook. Fails closed when
/// no webhook secret is configured. Never trusts client claims.
#[utoipa::path(post, path = "/api/v1/integrations/payments/razorpay/webhook")]
pub async fn razorpay_webhook(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if body.len() > 64 * 1024 {
        return err("PAYLOAD_TOO_LARGE", StatusCode::PAYLOAD_TOO_LARGE, id);
    }
    // Load + decrypt the configured Razorpay webhook secret.
    let stored = match dr_persistence::integrations::get(&state.pool, "PAYMENT").await {
        Ok(Some(c)) if c.provider == "razorpay" => c,
        _ => {
            return err(
                "WEBHOOK_NOT_CONFIGURED",
                StatusCode::SERVICE_UNAVAILABLE,
                id,
            );
        }
    };
    let Some(keyring) = state.integrations.keyring.as_ref() else {
        return err(
            "ENCRYPTION_KEY_UNAVAILABLE",
            StatusCode::SERVICE_UNAVAILABLE,
            id,
        );
    };
    let secrets = match keyring.open_map(
        stored.key_id.as_deref(),
        stored.secret_nonce.as_deref(),
        stored.secret_ciphertext.as_deref(),
        &dr_integrations::secret_box::aad("PAYMENT", "razorpay", &stored.environment),
    ) {
        Ok(m) => m,
        Err(_) => {
            return err(
                "INTEGRATION_SECRET_UNREADABLE",
                StatusCode::SERVICE_UNAVAILABLE,
                id,
            );
        }
    };
    let Some(webhook_secret) = secrets.get("webhook_secret") else {
        return err(
            "WEBHOOK_NOT_CONFIGURED",
            StatusCode::SERVICE_UNAVAILABLE,
            id,
        );
    };
    let supplied = headers
        .get("x-razorpay-signature")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    if supplied.is_empty()
        || !dr_integrations::drivers::razorpay::verify_webhook_signature(
            webhook_secret.as_bytes(),
            &body,
            supplied,
        )
    {
        return err("INVALID_SIGNATURE", StatusCode::UNAUTHORIZED, id);
    }
    // Normalize Razorpay's envelope into the inbox contract. Razorpay sends
    // no unique event id — dedupe key = sha256(raw body), so identical
    // retries collapse while distinct events never do.
    let parsed: serde_json::Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(_) => return err("INVALID_EVENT", StatusCode::UNPROCESSABLE_ENTITY, id),
    };
    let event_type = parsed["event"].as_str().unwrap_or("").to_owned();
    if event_type.is_empty() {
        return err("INVALID_EVENT", StatusCode::UNPROCESSABLE_ENTITY, id);
    }
    let digest = dr_persistence::crypto::to_hex(&dr_persistence::crypto::sha256(&body));
    let normalized = serde_json::json!({
        "event_id": format!("rzp:{digest}"),
        "event_type": event_type,
        "provider": "razorpay",
        "raw": parsed,
    });
    let normalized_bytes = serde_json::to_vec(&normalized).unwrap_or_default();
    match checkout::receive_event(&state.pool, &normalized_bytes).await {
        Ok(checkout::Receipt::Accepted) => {
            ok(serde_json::json!({"accepted":true,"duplicate":false}), id)
        }
        Ok(checkout::Receipt::Duplicate) => {
            ok(serde_json::json!({"accepted":true,"duplicate":true}), id)
        }
        Err(e) => map(e, id),
    }
}

#[utoipa::path(get, path = "/api/v1/orders/{id}", responses((status = 200, body = OrderResponse)))]
pub async fn get_order(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(order): Path<Uuid>,
) -> Response {
    let row = match sqlx::query("SELECT order_ref,state,user_id FROM orders WHERE id=$1")
        .bind(order)
        .fetch_optional(&state.pool)
        .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return err("NOT_FOUND", StatusCode::NOT_FOUND, id),
        Err(_) => return err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    };
    // Customer sees own order; staff with order.view sees any.
    if row.get::<Uuid, _>("user_id") != user.0
        && let Err(r) = require_permission(&state, user, "order.view", None, None, id).await
    {
        return r;
    }
    let detail: Vec<OrderItemView> = sqlx::query(
        "SELECT id,state,rent_paise,deposit_paise,lower(rental_range) AS rs,upper(rental_range) AS re FROM order_items WHERE order_id=$1 ORDER BY id",
    )
    .bind(order)
    .fetch_all(&state.pool)
    .await
    .unwrap_or_default()
    .iter()
    .map(|r| OrderItemView {
        order_item_id: r.get("id"),
        state: r.get("state"),
        rent_paise: r.get("rent_paise"),
        deposit_paise: r.get("deposit_paise"),
        rental_start: r.get::<chrono::DateTime<chrono::Utc>, _>("rs").to_rfc3339(),
        rental_end: r.get::<chrono::DateTime<chrono::Utc>, _>("re").to_rfc3339(),
    })
    .collect();
    Json(OrderResponse {
        order_id: order,
        order_ref: row.get("order_ref"),
        state: row.get("state"),
        items: detail.len(),
        item_details: detail,
        request_id: id.0,
    })
    .into_response()
}

#[derive(Deserialize, ToSchema)]
pub struct RescheduleRequest {
    pub rental_start: String,
    pub rental_end: String,
}

fn ops_err(e: dr_persistence::order_ops::OrderOpsError, id: RequestId) -> Response {
    use dr_persistence::order_ops::OrderOpsError::*;
    match e {
        NotFound => err("NOT_FOUND", StatusCode::NOT_FOUND, id),
        Forbidden => err("FORBIDDEN", StatusCode::FORBIDDEN, id),
        UnitConflict => err("UNIT_UNAVAILABLE", StatusCode::CONFLICT, id),
        RefundCap => err("REFUND_CAP_EXCEEDED", StatusCode::CONFLICT, id),
        VerificationRequired => err("VERIFICATION_REQUIRED", StatusCode::CONFLICT, id),
        InvalidState => err("STATE_CONFLICT", StatusCode::CONFLICT, id),
        Database(_) => err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    }
}

/// A direct customer reschedule is NOT an approved date change.
/// BR-33/34 require an authorized team decision and a server-verified
/// additional captured payment (or an authorized difference refund).
/// Until that transactional workflow exists, keep the accepted dates,
/// occupancy, visits and payment allocations untouched. Fail closed.
#[utoipa::path(post, path = "/api/v1/order-items/{id}/reschedule", request_body = RescheduleRequest)]
pub async fn reschedule_item(
    State(_state): State<AppState>,
    Extension(id): Extension<RequestId>,
    _user: AuthUser,
    Path(_item): Path<Uuid>,
    Json(_body): Json<RescheduleRequest>,
) -> Response {
    err(
        "RESCHEDULE_REQUIRES_TEAM_APPROVAL_AND_SETTLED_PAYMENT",
        StatusCode::CONFLICT,
        id,
    )
}

/// Cancel one order item: releases all its resources and reserves a refund —
/// other items in the order are untouched (BR-27).
#[utoipa::path(post, path = "/api/v1/order-items/{id}/cancel")]
pub async fn cancel_item(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    headers: HeaderMap,
    Path(item): Path<Uuid>,
) -> Response {
    let probe: idem::Probe = Box::new(move |p| {
        Box::pin(async move {
            let st: Option<String> =
                sqlx::query_scalar("SELECT state FROM order_items WHERE id=$1")
                    .bind(item)
                    .fetch_optional(p)
                    .await?;
            Ok(match st.as_deref() {
                Some("CANCELLED") => {
                    Some(serde_json::json!({"order_item_id":item,"cancelled":true}))
                }
                _ => None,
            })
        })
    });
    idem::wrap_p(
        &state,
        user.0,
        &format!("order_item.cancel.{item}"),
        &headers,
        &serde_json::json!({}),
        id,
        || async {
            match dr_persistence::order_ops::cancel_item(&state.pool, item, user.0).await {
                Ok(()) => Ok((
                    StatusCode::OK,
                    serde_json::json!({"order_item_id":item,"cancelled":true}),
                )),
                Err(e) => Err(ops_err(e, id)),
            }
        },
        Some(probe),
    )
    .await
}

/// Refund initiation (BR-26/59): server reserves funds first; the provider
/// call happens next with the business_ref as the provider idempotency key.
#[utoipa::path(post, path = "/api/v1/payments/{id}/refunds", request_body = RefundRequest)]
pub async fn request_refund(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(payment): Path<Uuid>,
    Json(body): Json<RefundRequest>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "refund.execute", None, None, id).await {
        return r;
    }
    match checkout::reserve_refund(
        &state.pool,
        payment,
        body.amount_paise,
        &body.business_ref,
        (body.order_item_id, &body.component),
    )
    .await
    {
        Ok((refund, replayed)) => ok(
            serde_json::json!({"refund_id":refund,"state":"RESERVED","replayed":replayed}),
            id,
        ),
        Err(e) => map(e, id),
    }
}

/// Finance reconciliation queue: every unknown/pending/failed money command,
/// quarantined or dead payment event and capture lacking a disposition.
#[utoipa::path(get, path = "/api/v1/finance/reconciliation", responses((status = 200, body = ReconciliationResponse)))]
pub async fn reconciliation(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
) -> Response {
    if let Err(r) = require_permission(&state, user, "refund.execute", None, None, id).await {
        return r;
    }
    match checkout::reconciliation_queue(&state.pool).await {
        Ok(rows) => Json(ReconciliationResponse {
            items: rows
                .into_iter()
                .map(
                    |(kind, rid, reference, st, attempts, last_error, amount)| ReconciliationRow {
                        kind,
                        id: rid,
                        reference,
                        state: st,
                        attempts,
                        last_error,
                        amount_paise: amount,
                    },
                )
                .collect(),
            request_id: id.0,
        })
        .into_response(),
        Err(e) => map(e, id),
    }
}

/// Authorized intervention: queue a provider reconciliation pass.
#[utoipa::path(post, path = "/api/v1/refunds/{id}/reconcile")]
pub async fn reconcile_refund(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(refund): Path<Uuid>,
) -> Response {
    if let Err(r) = require_permission(&state, user, "refund.execute", None, None, id).await {
        return r;
    }
    match checkout::request_refund_reconcile(&state.pool, refund).await {
        Ok(()) => ok(serde_json::json!({"refund_id":refund,"queued":true}), id),
        Err(e) => map(e, id),
    }
}

/// Customer's own orders (account page).
#[utoipa::path(get, path = "/api/v1/me/orders")]
pub async fn my_orders(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
) -> Response {
    match dr_persistence::order_ops::my_orders(&state.pool, user.0).await {
        Ok(orders) => Json(serde_json::json!({"orders":orders,"request_id":id.0})).into_response(),
        Err(_) => err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    }
}

/// Latest agreement version of a kind — the text a checkout acceptance binds.
#[utoipa::path(get, path = "/api/v1/agreements/{kind}/current")]
pub async fn current_agreement(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    _user: AuthUser,
    Path(kind): Path<String>,
) -> Response {
    if !matches!(kind.as_str(), "CUSTOMER" | "SUPPLIER") {
        return err("NOT_FOUND", StatusCode::NOT_FOUND, id);
    }
    match checkout::current_agreement(&state.pool, &kind).await {
        Ok(Some((agreement, version))) => {
            Json(serde_json::json!({"agreement_id":agreement,"version":version,"request_id":id.0}))
                .into_response()
        }
        Ok(None) => err("NOT_FOUND", StatusCode::NOT_FOUND, id),
        Err(_) => err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    }
}

/// Owner/Boutique workspace: caller's profile, applications, listings, payable.
#[utoipa::path(get, path = "/api/v1/me/partner")]
pub async fn my_partner(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
) -> Response {
    match dr_persistence::order_ops::my_partner(&state.pool, user.0).await {
        Ok(v) => Json(serde_json::json!({"partner":v,"request_id":id.0})).into_response(),
        Err(_) => err("DATABASE_UNAVAILABLE", StatusCode::SERVICE_UNAVAILABLE, id),
    }
}

#[derive(Serialize, ToSchema)]
pub struct SessionStatusResponse {
    pub session_id: Uuid,
    pub state: String,
    pub order_id: Option<Uuid>,
    pub payment_state: Option<String>,
    pub server_now: String,
    pub request_id: Uuid,
}

/// Checkout status: owner-only, server-time for poll/expiry decisions.
#[utoipa::path(get, path = "/api/v1/checkout-sessions/{id}", responses((status = 200, body = SessionStatusResponse)))]
pub async fn get_checkout(
    State(state): State<AppState>,
    Extension(id): Extension<RequestId>,
    user: AuthUser,
    Path(session): Path<Uuid>,
) -> Response {
    match checkout::session_status(&state.pool, session, user.0).await {
        Ok(None) => err("NOT_FOUND", StatusCode::NOT_FOUND, id),
        Ok(Some(v)) => {
            let server_now: chrono::DateTime<chrono::Utc> = sqlx::query_scalar("SELECT now()")
                .fetch_one(&state.pool)
                .await
                .unwrap_or_else(|_| chrono::Utc::now());
            Json(SessionStatusResponse {
                session_id: session,
                state: v["state"].as_str().unwrap_or_default().to_owned(),
                order_id: v["order_id"].as_str().and_then(|s| s.parse().ok()),
                payment_state: v["payment_state"].as_str().map(str::to_owned),
                server_now: server_now.to_rfc3339(),
                request_id: id.0,
            })
            .into_response()
        }
        Err(e) => map(e, id),
    }
}
