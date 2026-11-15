//! CR-2-02 worker handler tests: notification.send, tryon.render/delete and
//! payout.requested dispatch through the provider registry (AT-36/41/43).
mod common;
use common::*;
use dr_integrations::{MockProvider, Outcome};
use sqlx::PgPool;
use std::sync::Arc;
use uuid::Uuid;

fn providers(mock: &MockProvider) -> dr_integrations::Providers {
    dr_integrations::Providers::of(Arc::new(mock.clone()))
}

async fn force_due(pool: &PgPool, kind: &str) {
    sqlx::query(
        "UPDATE outbox_events SET next_attempt_at=now() WHERE event_type=$1 AND state='PENDING'",
    )
    .bind(kind)
    .execute(pool)
    .await
    .unwrap();
}

async fn queued_notification(pool: &PgPool, template: &str) -> (Uuid, Uuid) {
    let who = user(pool).await;
    let id = dr_persistence::notifications::queue_notification(
        pool,
        template,
        who,
        serde_json::json!({"k":"v"}),
    )
    .await
    .unwrap();
    (id, who)
}

async fn notification_state(pool: &PgPool, id: Uuid) -> (String, i32) {
    sqlx::query_as("SELECT state,attempts FROM notification_queue WHERE id=$1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2_notification_send_marks_sent(pool: PgPool) {
    let mock = MockProvider::default();
    let (id, _) = queued_notification(&pool, "booking.confirmed").await;
    drain_outbox_with(&pool, &mock).await;
    let (state, _) = notification_state(&pool, id).await;
    assert_eq!(state, "SENT");
    let mobile: String = sqlx::query_scalar("SELECT mobile FROM users WHERE id=(SELECT recipient_user_id FROM notification_queue WHERE id=$1)")
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(
        mock.call_count("whatsapp", &format!("{mobile}:booking.confirmed")),
        1
    );
}

/// AT-43: a WhatsApp channel failure keeps the in-app row and stays retriable.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn at_43_notification_channel_failure_retries(pool: PgPool) {
    let mock = MockProvider::default();
    let (id, _) = queued_notification(&pool, "booking.confirmed").await;
    let mobile: String = sqlx::query_scalar("SELECT mobile FROM users WHERE id=(SELECT recipient_user_id FROM notification_queue WHERE id=$1)")
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
    mock.lose_response_for("whatsapp", &format!("{mobile}:booking.confirmed"));
    drain_outbox_with(&pool, &mock).await;
    let (state, attempts) = notification_state(&pool, id).await;
    assert_eq!((state.as_str(), attempts), ("QUEUED", 1));
    force_due(&pool, "notification.send").await;
    drain_outbox_with(&pool, &mock).await;
    let (state, _) = notification_state(&pool, id).await;
    assert_eq!(state, "SENT");
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2_notification_dead_letters_after_retry_limit(pool: PgPool) {
    let mock = MockProvider::default();
    let (id, _) = queued_notification(&pool, "booking.confirmed").await;
    let mobile: String = sqlx::query_scalar("SELECT mobile FROM users WHERE id=(SELECT recipient_user_id FROM notification_queue WHERE id=$1)")
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
    let registry = providers(&mock);
    for _ in 0..5 {
        mock.lose_response_for("whatsapp", &format!("{mobile}:booking.confirmed"));
        force_due(&pool, "notification.send").await;
        dr_persistence::run_outbox_once(&pool, &registry)
            .await
            .unwrap();
    }
    let event: String = sqlx::query_scalar(
        "SELECT state FROM outbox_events WHERE event_type='notification.send' AND payload->>'notification_id'=$1",
    )
    .bind(id.to_string())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(event, "DEAD");
    let (state, attempts) = notification_state(&pool, id).await;
    assert_eq!((state.as_str(), attempts), ("QUEUED", 5));
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2_notification_inactive_template_fails_permanently(pool: PgPool) {
    sqlx::query("INSERT INTO notification_templates (key,channel,body,active) VALUES ('test.off','WHATSAPP','x',false)")
        .execute(&pool)
        .await
        .unwrap();
    let (id, _) = queued_notification(&pool, "test.off").await;
    let done = drain_outbox(&pool).await;
    assert!(done[0].1, "permanent fault must ack, not retry");
    let (state, _) = notification_state(&pool, id).await;
    assert_eq!(state, "FAILED");
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2_order_confirmed_fans_out_notification_once(pool: PgPool) {
    let who = user(&pool).await;
    let quote: Uuid = sqlx::query_scalar(
        "INSERT INTO quotes (user_id,items,total_rent_paise,total_deposit_paise,expires_at) VALUES ($1,'[]',0,0,now()+interval '1 hour') RETURNING id",
    )
    .bind(who)
    .fetch_one(&pool)
    .await
    .unwrap();
    let session: Uuid = sqlx::query_scalar(
        "INSERT INTO checkout_sessions (user_id,quote_id,agreement_version_id,hold_expires_at) VALUES ($1,$2,(SELECT id FROM agreement_versions LIMIT 1),now()+interval '1 hour') RETURNING id",
    )
    .bind(who)
    .bind(quote)
    .fetch_one(&pool)
    .await
    .unwrap();
    let order: Uuid = sqlx::query_scalar(
        "INSERT INTO orders (order_ref,user_id,checkout_session_id) VALUES ($1,$2,$3) RETURNING id",
    )
    .bind(Uuid::new_v4().to_string())
    .bind(who)
    .bind(session)
    .fetch_one(&pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO outbox_events (event_type,payload) VALUES ('order.confirmed',$1)")
        .bind(serde_json::json!({"order_id": order}))
        .execute(&pool)
        .await
        .unwrap();
    drain_outbox(&pool).await;
    drain_outbox(&pool).await;
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM notification_queue WHERE template_key='booking.confirmed' AND recipient_user_id=$1 AND payload->>'order_id'=$2",
    )
    .bind(who)
    .bind(order.to_string())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(n, 1);
    let state: String =
        sqlx::query_scalar("SELECT state FROM notification_queue WHERE recipient_user_id=$1")
            .bind(who)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(state, "SENT");
}

async fn tryon_session(pool: &PgPool) -> (Uuid, Uuid, String) {
    let who = user(pool).await;
    let key = format!("selfie-{}", Uuid::new_v4());
    let media: Uuid = sqlx::query_scalar(
        "INSERT INTO media_assets (owner_user_id,purpose,storage_key,classification,state) VALUES ($1,'TRYON_INPUT',$2,'PRIVATE','FINALIZED') RETURNING id",
    )
    .bind(who)
    .bind(&key)
    .fetch_one(pool)
    .await
    .unwrap();
    let session = dr_persistence::notifications::request_tryon(pool, who, media, None, true)
        .await
        .unwrap();
    (session, who, key)
}

async fn tryon_state(pool: &PgPool, id: Uuid) -> (String, Option<String>) {
    sqlx::query_as("SELECT state,provider_reference FROM tryon_sessions WHERE id=$1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2_tryon_render_succeeds(pool: PgPool) {
    let mock = MockProvider::default();
    let (session, _, key) = tryon_session(&pool).await;
    drain_outbox_with(&pool, &mock).await; // provider accepts → Pending
    mock.set_outcome(&format!("tryon:{key}"), Outcome::Succeeded)
        .unwrap();
    force_due(&pool, "tryon.render").await;
    drain_outbox_with(&pool, &mock).await;
    let (state, reference) = tryon_state(&pool, session).await;
    assert_eq!(state, "RENDERED");
    assert_eq!(reference.as_deref(), Some(format!("tryon:{key}").as_str()));
}

/// AT-41: a session deleted after the provider rendered gets its result erased.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn at_41_late_tryon_result_erased_after_deletion(pool: PgPool) {
    let mock = MockProvider::default();
    let (session, _, key) = tryon_session(&pool).await;
    drain_outbox_with(&pool, &mock).await;
    mock.set_outcome(&format!("tryon:{key}"), Outcome::Succeeded)
        .unwrap();
    force_due(&pool, "tryon.render").await;
    drain_outbox_with(&pool, &mock).await;
    let (state, _) = tryon_state(&pool, session).await;
    assert_eq!(state, "RENDERED");
    sqlx::query("UPDATE tryon_sessions SET retention_until=now()-interval '1s' WHERE id=$1")
        .bind(session)
        .execute(&pool)
        .await
        .unwrap();
    dr_persistence::notifications::expire_tryons(&pool)
        .await
        .unwrap();
    drain_outbox_with(&pool, &mock).await;
    assert_eq!(
        mock.call_count("tryon.delete", &format!("tryon:{key}")),
        1,
        "provider render must be erased"
    );
    assert_eq!(
        mock.command_count("tryon"),
        0,
        "render must no longer exist provider-side"
    );
    let (state, _) = tryon_state(&pool, session).await;
    assert_eq!(state, "DELETED");
}

/// A render whose response was lost is reconciled by input lookup instead of
/// being rendered a second time — and can still be erased afterwards.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2_tryon_lost_response_reconciled_via_lookup(pool: PgPool) {
    let mock = MockProvider::default();
    let (session, _, key) = tryon_session(&pool).await;
    mock.lose_response_for("tryon", &key);
    drain_outbox_with(&pool, &mock).await;
    let (state, _) = tryon_state(&pool, session).await;
    assert_eq!(state, "QUEUED", "lost response leaves it retryable");
    assert_eq!(
        mock.command_count("tryon"),
        1,
        "provider executed the render"
    );
    force_due(&pool, "tryon.render").await;
    drain_outbox_with(&pool, &mock).await;
    let (state, reference) = tryon_state(&pool, session).await;
    assert_eq!(state, "RENDERED");
    assert_eq!(reference.as_deref(), Some(format!("tryon:{key}").as_str()));
    assert_eq!(
        mock.command_count("tryon"),
        1,
        "reconcile must not render twice"
    );
}

/// A SETTLED item + its funded owner payable, via the real settlement path.
async fn seed_payable(pool: &PgPool) -> Uuid {
    let owner: Uuid = sqlx::query_scalar(
        "INSERT INTO users (mobile) VALUES (concat('+9144', floor(random()*1e9)::bigint)) RETURNING id",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    let profile: Uuid = sqlx::query_scalar(
        "INSERT INTO partner_profiles (type,owner_user_id) VALUES ('COMPANY',$1) RETURNING id",
    )
    .bind(owner)
    .fetch_one(pool)
    .await
    .unwrap();
    let category: Uuid = sqlx::query_scalar("SELECT id FROM categories LIMIT 1")
        .fetch_one(pool)
        .await
        .unwrap();
    let application: Uuid = sqlx::query_scalar(
        "INSERT INTO listing_applications (partner_profile_id,category_id,submitted_by,state) VALUES ($1,$2,$3,'APPROVED') RETURNING id",
    )
    .bind(profile)
    .bind(category)
    .bind(owner)
    .fetch_one(pool)
    .await
    .unwrap();
    let listing: Uuid = sqlx::query_scalar(
        "INSERT INTO listings (application_id,partner_profile_id,category_id) VALUES ($1,$2,$3) RETURNING id",
    )
    .bind(application)
    .bind(profile)
    .bind(category)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO listing_terms (listing_id,rent_paise,deposit_paise,owner_share_bps,agreement_id) VALUES ($1,10000,10000,6000,(SELECT id FROM agreement_versions LIMIT 1))",
    )
    .bind(listing)
    .execute(pool)
    .await
    .unwrap();
    let variant: Uuid = sqlx::query_scalar(
        "INSERT INTO variants (listing_id,size_label) VALUES ($1,'M') RETURNING id",
    )
    .bind(listing)
    .fetch_one(pool)
    .await
    .unwrap();
    let unit: Uuid = sqlx::query_scalar(
        "INSERT INTO garment_units (variant_id,serial) VALUES ($1,$2) RETURNING id",
    )
    .bind(variant)
    .bind(Uuid::new_v4().to_string())
    .fetch_one(pool)
    .await
    .unwrap();
    let customer = user(pool).await;
    let quote: Uuid = sqlx::query_scalar(
        "INSERT INTO quotes (user_id,items,total_rent_paise,total_deposit_paise,expires_at) VALUES ($1,'[]',0,0,now()+interval '1 hour') RETURNING id",
    )
    .bind(customer)
    .fetch_one(pool)
    .await
    .unwrap();
    let session: Uuid = sqlx::query_scalar(
        "INSERT INTO checkout_sessions (user_id,quote_id,agreement_version_id,hold_expires_at) VALUES ($1,$2,(SELECT id FROM agreement_versions LIMIT 1),now()+interval '1 hour') RETURNING id",
    )
    .bind(customer)
    .bind(quote)
    .fetch_one(pool)
    .await
    .unwrap();
    let order: Uuid = sqlx::query_scalar(
        "INSERT INTO orders (order_ref,user_id,checkout_session_id) VALUES ($1,$2,$3) RETURNING id",
    )
    .bind(Uuid::new_v4().to_string())
    .bind(customer)
    .bind(session)
    .fetch_one(pool)
    .await
    .unwrap();
    let item: Uuid = sqlx::query_scalar(
        "INSERT INTO order_items (order_id,unit_id,rental_range,occupied_range,rent_paise,deposit_paise,state) VALUES ($1,$2,tstzrange('2026-11-10','2026-11-12','[)'),tstzrange('2026-11-10','2026-11-12','[)'),20000,10000,'SETTLED') RETURNING id",
    )
    .bind(order)
    .bind(unit)
    .fetch_one(pool)
    .await
    .unwrap();
    dr_persistence::settlement::create_settlement(pool, item)
        .await
        .unwrap()
}

async fn payout_state(pool: &PgPool, id: Uuid) -> (String, Option<String>, i32) {
    sqlx::query_as("SELECT state,provider_payout_id,attempts FROM payouts WHERE id=$1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2_payout_dispatch_completes_once(pool: PgPool) {
    let mock = MockProvider::default();
    let settlement = seed_payable(&pool).await;
    let payout = dr_persistence::settlement::reserve_payout(&pool, settlement, 5000, "po-a")
        .await
        .unwrap();
    drain_outbox_with(&pool, &mock).await; // provider accepts → Pending
    mock.set_outcome("payout:po-a", Outcome::Succeeded).unwrap();
    force_due(&pool, "payout.requested").await;
    drain_outbox_with(&pool, &mock).await; // lookup → Succeeded → complete
    let (state, reference, _) = payout_state(&pool, payout).await;
    assert_eq!(state, "COMPLETED");
    assert_eq!(reference.as_deref(), Some("payout:po-a"));
    let command: String = sqlx::query_scalar(
        "SELECT state FROM provider_commands WHERE id=(SELECT provider_command_id FROM payouts WHERE id=$1)",
    )
    .bind(payout)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(command, "SUCCEEDED");
    let txns: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ledger_transactions WHERE business_ref=$1")
            .bind(format!("payout:{payout}"))
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(txns, 1);
    drain_outbox_with(&pool, &mock).await;
    assert_eq!(
        mock.call_count("payout", "po-a"),
        1,
        "no second provider call"
    );
}

/// AT-36: a lost UPI payout response reconciles by lookup before any resend;
/// the owner is paid exactly once.
#[sqlx::test(migrations = "../../../db/migrations")]
async fn at_36_lost_payout_response_reconciles_once(pool: PgPool) {
    let mock = MockProvider::default();
    let settlement = seed_payable(&pool).await;
    let payout = dr_persistence::settlement::reserve_payout(&pool, settlement, 5000, "po-lost")
        .await
        .unwrap();
    mock.lose_response_for("payout", "po-lost");
    drain_outbox_with(&pool, &mock).await;
    let (state, _, _) = payout_state(&pool, payout).await;
    assert_eq!(state, "UNKNOWN", "lost response keeps the reservation");
    force_due(&pool, "payout.requested").await;
    drain_outbox_with(&pool, &mock).await;
    let (state, reference, _) = payout_state(&pool, payout).await;
    assert_eq!(state, "COMPLETED");
    assert_eq!(reference.as_deref(), Some("payout:po-lost"));
    assert_eq!(
        mock.command_count("payout"),
        1,
        "provider executed exactly one payout"
    );
    let completed: i64 = sqlx::query_scalar(
        "SELECT completed_paise FROM money_balances WHERE scope_type='OWNER_PAYABLE' AND scope_id=$1",
    )
    .bind(settlement)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(completed, 5000);
    force_due(&pool, "payout.requested").await;
    drain_outbox_with(&pool, &mock).await;
    assert_eq!(mock.call_count("payout", "po-lost"), 1, "still no resend");
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2_payout_pending_never_resends(pool: PgPool) {
    let mock = MockProvider::default();
    let settlement = seed_payable(&pool).await;
    dr_persistence::settlement::reserve_payout(&pool, settlement, 5000, "po-pend")
        .await
        .unwrap();
    drain_outbox_with(&pool, &mock).await;
    force_due(&pool, "payout.requested").await;
    drain_outbox_with(&pool, &mock).await;
    force_due(&pool, "payout.requested").await;
    drain_outbox_with(&pool, &mock).await;
    assert_eq!(mock.call_count("payout", "po-pend"), 1);
}

#[sqlx::test(migrations = "../../../db/migrations")]
async fn cr2_payout_definitive_failure_releases_reservation_once(pool: PgPool) {
    let mock = MockProvider::default();
    let settlement = seed_payable(&pool).await;
    let payout = dr_persistence::settlement::reserve_payout(&pool, settlement, 5000, "po-fail")
        .await
        .unwrap();
    drain_outbox_with(&pool, &mock).await; // provider accepts → Pending
    mock.set_outcome("payout:po-fail", Outcome::Failed).unwrap();
    force_due(&pool, "payout.requested").await;
    drain_outbox_with(&pool, &mock).await;
    let (state, _, _) = payout_state(&pool, payout).await;
    assert_eq!(state, "FAILED");
    let (reserved, completed): (i64, i64) = sqlx::query_as(
        "SELECT reserved_paise,completed_paise FROM money_balances WHERE scope_type='OWNER_PAYABLE' AND scope_id=$1",
    )
    .bind(settlement)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (reserved, completed),
        (0, 0),
        "reservation released exactly once"
    );
    // The freed balance can fund a new payout under a new reference.
    dr_persistence::settlement::reserve_payout(&pool, settlement, 5000, "po-retry")
        .await
        .unwrap();
}
