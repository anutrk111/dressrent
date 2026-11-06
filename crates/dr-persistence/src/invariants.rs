//! Operational invariant monitors (CR-P0-06). Each check returns offending
//! row counts; any non-zero count is a release-blocking violation. Used by
//! `dr-api check-invariants` in CI/ops and by regression tests.
use sqlx::PgPool;

/// (code, SQL returning a single bigint count of violating rows).
const CHECKS: &[(&str, &str)] = &[
    (
        "UNBALANCED_LEDGER_TRANSACTION",
        "SELECT count(*) FROM (SELECT transaction_id FROM ledger_entries GROUP BY transaction_id HAVING SUM(debit_paise)<>SUM(credit_paise)) t",
    ),
    (
        "DUPLICATE_ORDER_FOR_SESSION",
        "SELECT count(*) FROM (SELECT checkout_session_id FROM orders GROUP BY 1 HAVING count(*)>1) t",
    ),
    (
        "CONFIRMED_INVENTORY_WITHOUT_ORDER",
        "SELECT count(*) FROM unit_occupancy o WHERE o.state='CONFIRMED' AND o.holder_type='ORDER' AND NOT EXISTS (SELECT 1 FROM orders od WHERE od.checkout_session_id=o.holder_id)",
    ),
    (
        "CAPTURED_PAYMENT_WITHOUT_DISPOSITION",
        "SELECT count(*) FROM payments WHERE state IN ('CAPTURED','REFUNDED') AND disposition IS NULL",
    ),
    (
        "SLOT_COUNTER_DRIFT",
        "SELECT count(*) FROM slot_instances s WHERE (SELECT count(*) FROM capacity_reservations r WHERE r.slot_id=s.id AND r.state='HELD')<>s.reserved_count OR (SELECT count(*) FROM capacity_reservations r WHERE r.slot_id=s.id AND r.state='CONFIRMED')<>s.confirmed_count OR s.reserved_count+s.confirmed_count>s.capacity",
    ),
    (
        "TERMINAL_SESSION_WITH_LIVE_HOLDS",
        "SELECT count(*) FROM checkout_sessions cs WHERE cs.state IN ('EXPIRED','RELEASED','REFUND_PENDING','REFUNDED') AND (EXISTS (SELECT 1 FROM unit_occupancy o WHERE o.holder_id=cs.id AND o.state IN ('HELD','CONFIRMED')) OR EXISTS (SELECT 1 FROM capacity_reservation_refs r WHERE r.holder_id=cs.id AND r.state<>'RELEASED'))",
    ),
    (
        "ORPHAN_REFUND_COMMAND",
        "SELECT count(*) FROM refund_requests r WHERE r.state IN ('RESERVED','EXECUTING','UNKNOWN') AND NOT EXISTS (SELECT 1 FROM outbox_events e WHERE e.event_type='refund.requested' AND e.state IN ('PENDING','PROCESSING') AND e.payload->>'refund_id'=r.id::text)",
    ),
    (
        "ABANDONED_PAYMENT_EVENT",
        "SELECT count(*) FROM provider_events p WHERE p.status IN ('RECEIVED','RETRYABLE') AND NOT EXISTS (SELECT 1 FROM outbox_events e WHERE e.event_type='payment.event' AND e.state IN ('PENDING','PROCESSING') AND e.payload->>'provider_event_row'=p.id::text)",
    ),
    (
        "PAYMENT_BALANCE_DISAGREES_WITH_REFUNDS",
        "SELECT count(*) FROM money_balances b WHERE b.scope_type='PAYMENT' AND (b.reserved_paise<>COALESCE((SELECT SUM(amount_paise) FROM refund_requests r WHERE r.payment_id=b.scope_id AND r.state IN ('RESERVED','EXECUTING','UNKNOWN')),0) OR b.completed_paise<>COALESCE((SELECT SUM(amount_paise) FROM refund_requests r WHERE r.payment_id=b.scope_id AND r.state='COMPLETED'),0))",
    ),
    (
        "UNKNOWN_MONEY_OUTSIDE_RECONCILIATION",
        "SELECT count(*) FROM refund_requests r WHERE r.state IN ('UNKNOWN','EXECUTING','FAILED') AND NOT EXISTS (SELECT 1 FROM finance_reconciliation_queue q WHERE q.id=r.id)",
    ),
];

#[derive(Debug)]
pub struct Report {
    pub postgres_version: String,
    pub migration_version: i64,
    pub violations: Vec<(&'static str, i64)>,
}

pub async fn check(pool: &PgPool) -> Result<Report, sqlx::Error> {
    let postgres_version: String = sqlx::query_scalar("SHOW server_version")
        .fetch_one(pool)
        .await?;
    let migration_version: i64 =
        sqlx::query_scalar("SELECT COALESCE(MAX(version),0) FROM _sqlx_migrations WHERE success")
            .fetch_one(pool)
            .await
            .unwrap_or(0);
    let mut violations = Vec::new();
    for (code, sql) in CHECKS {
        let n: i64 = sqlx::query_scalar(sql).fetch_one(pool).await?;
        if n > 0 {
            violations.push((*code, n));
        }
    }
    Ok(Report {
        postgres_version,
        migration_version,
        violations,
    })
}
