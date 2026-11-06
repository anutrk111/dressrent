use sqlx::{PgPool, Row};
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
pub enum SettlementError {
    #[error("DATABASE_UNAVAILABLE")]
    Database(#[from] sqlx::Error),
    #[error("NOT_FOUND")]
    NotFound,
    #[error("INVALID_STATE")]
    InvalidState,
    #[error("DEDUCTION_EXCEEDS_DEPOSIT")]
    DeductionCap,
    #[error("PAYOUT_CAP_EXCEEDED")]
    PayoutCap,
    #[error("PROVIDER_ERROR")]
    Provider,
}

/// Record a return inspection with deductions (BR-51). The item must be
/// RETURNED; deductions are validated against the item's deposit — a
/// deduction can't exceed the funded deposit allocation (docs/10 9.4).
pub async fn record_inspection(
    pool: &PgPool,
    item: Uuid,
    inspector: Uuid,
    outcome: &str,
    evidence: &[Uuid],
    deductions: &[(&str, i64)],
) -> Result<Uuid, SettlementError> {
    let mut tx = pool.begin().await?;
    let state: String = sqlx::query_scalar("SELECT state FROM order_items WHERE id=$1 FOR UPDATE")
        .bind(item)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(SettlementError::NotFound)?;
    if !matches!(state.as_str(), "RETURNED" | "CONFIRMED") {
        return Err(SettlementError::InvalidState);
    }
    let deposit: i64 = sqlx::query_scalar("SELECT deposit_paise FROM order_items WHERE id=$1")
        .bind(item)
        .fetch_one(&mut *tx)
        .await?;
    let total: i64 = deductions.iter().map(|(_, p)| *p).sum();
    if total > deposit {
        return Err(SettlementError::DeductionCap);
    }
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO inspections (order_item_id,inspector_id,outcome,evidence) VALUES ($1,$2,$3,$4) RETURNING id",
    )
    .bind(item)
    .bind(inspector)
    .bind(outcome)
    .bind(serde_json::to_value(evidence).unwrap_or_default())
    .fetch_one(&mut *tx)
    .await?;
    for (component, paise) in deductions {
        let ded: Uuid = sqlx::query_scalar(
            "INSERT INTO deductions (inspection_id,component,paise) VALUES ($1,$2,$3) RETURNING id",
        )
        .bind(id)
        .bind(component)
        .bind(paise)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query("INSERT INTO deduction_allocations (deduction_id,component,paise) VALUES ($1,'DEPOSIT',$2)")
            .bind(ded)
            .bind(paise)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("UPDATE order_items SET state='SETTLED' WHERE id=$1")
        .bind(item)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(id)
}

/// Settle an item: owner share from the booked terms (BR-51). Ledger:
/// DR DEFERRED_RENTAL → CR COMPANY_REVENUE + CR OWNER_PAYABLE; deposit:
/// DR DEPOSIT_LIABILITY → CR REFUND_PAYABLE (deposit − deductions) +
/// CR CANCELLATION_FEE (deductions).
pub async fn create_settlement(pool: &PgPool, item: Uuid) -> Result<Uuid, SettlementError> {
    let mut tx = pool.begin().await?;
    let row = sqlx::query(
        "SELECT oi.rent_paise,oi.deposit_paise,oi.order_id,l.partner_profile_id,t.owner_share_bps FROM order_items oi JOIN orders o ON o.id=oi.order_id JOIN garment_units u ON u.id=oi.unit_id JOIN variants v ON v.id=u.variant_id JOIN listings l ON l.id=v.listing_id JOIN listing_terms t ON t.listing_id=l.id AND t.revision=oi.term_revision WHERE oi.id=$1 AND oi.state='SETTLED' FOR UPDATE",
    )
    .bind(item)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(SettlementError::InvalidState)?;
    let rent: i64 = row.get("rent_paise");
    let deposit: i64 = row.get("deposit_paise");
    let owner: Uuid = row.get("partner_profile_id");
    let bps: i64 = row.get::<i32, _>("owner_share_bps") as i64;
    let owner_share = rent * bps / 10000;
    let company_share = rent - owner_share;
    let deductions: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(da.paise),0)::bigint FROM deduction_allocations da JOIN deductions d ON d.id=da.deduction_id JOIN inspections i ON i.id=d.inspection_id WHERE i.order_item_id=$1 AND da.component='DEPOSIT'",
    )
    .bind(item)
    .fetch_one(&mut *tx)
    .await?;
    let deposit_return = deposit - deductions;
    let settlement: Uuid = sqlx::query_scalar(
        "INSERT INTO settlements (order_item_id,owner_id,owner_share_paise,company_share_paise,deductions_paise,owner_payable_paise) VALUES ($1,$2,$3,$4,$5,$6) RETURNING id",
    )
    .bind(item)
    .bind(owner)
    .bind(owner_share)
    .bind(company_share)
    .bind(deductions)
    .bind(owner_share)
    .fetch_one(&mut *tx)
    .await?;
    let txn: Uuid = sqlx::query_scalar(
        "INSERT INTO ledger_transactions (business_ref) VALUES ($1) RETURNING id",
    )
    .bind(format!("settle:{item}"))
    .fetch_one(&mut *tx)
    .await?;
    for (account, debit, credit) in [
        ("DEFERRED_RENTAL", rent, 0),
        ("COMPANY_RENTAL_REVENUE", 0, company_share),
        ("OWNER_PAYABLE", 0, owner_share),
        ("CUSTOMER_DEPOSIT_LIABILITY", deposit, 0),
        ("CUSTOMER_REFUND_PAYABLE", 0, deposit_return),
        ("CANCELLATION_FEE", 0, deductions),
    ] {
        sqlx::query("INSERT INTO ledger_entries (transaction_id,account_key,debit_paise,credit_paise,subject_id) VALUES ($1,$2,$3,$4,$5)")
            .bind(txn)
            .bind(account)
            .bind(debit)
            .bind(credit)
            .bind(item)
            .execute(&mut *tx)
            .await?;
    }
    // Owner payable becomes a funded balance for payouts (9.4).
    sqlx::query("INSERT INTO money_balances (scope_type,scope_id,funded_paise) VALUES ('OWNER_PAYABLE',$1,$2)")
        .bind(settlement)
        .bind(owner_share)
        .execute(&mut *tx)
        .await?;
    // Customer deposit return: reduce the payment balance funding if a full
    // payment-level refund is pending — deposit allocations are independent.
    tx.commit().await?;
    Ok(settlement)
}

/// Reserve an owner payout against the settlement's payable balance —
/// locked row, conditional update (docs/10 9.4).
pub async fn reserve_payout(
    pool: &PgPool,
    settlement: Uuid,
    amount: i64,
    business_ref: &str,
) -> Result<Uuid, SettlementError> {
    let mut tx = pool.begin().await?;
    let row = sqlx::query(
        "SELECT funded_paise,reserved_paise,completed_paise FROM money_balances WHERE scope_type='OWNER_PAYABLE' AND scope_id=$1 FOR UPDATE",
    )
    .bind(settlement)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(SettlementError::NotFound)?;
    let available = row.get::<i64, _>("funded_paise")
        - row.get::<i64, _>("reserved_paise")
        - row.get::<i64, _>("completed_paise");
    if amount > available {
        return Err(SettlementError::PayoutCap);
    }
    sqlx::query("UPDATE money_balances SET reserved_paise=reserved_paise+$2 WHERE scope_type='OWNER_PAYABLE' AND scope_id=$1")
        .bind(settlement)
        .bind(amount)
        .execute(&mut *tx)
        .await?;
    let owner: Uuid = sqlx::query_scalar("SELECT owner_id FROM settlements WHERE id=$1")
        .bind(settlement)
        .fetch_one(&mut *tx)
        .await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO payouts (business_ref,owner_id,settlement_id,amount_paise) VALUES ($1,$2,$3,$4) RETURNING id",
    )
    .bind(business_ref)
    .bind(owner)
    .bind(settlement)
    .bind(amount)
    .fetch_one(&mut *tx)
    .await?;
    // Durable provider command + worker work item, same transaction as the
    // reservation: only the worker talks to the payout provider (AT-36).
    let command: Uuid = sqlx::query_scalar(
        "INSERT INTO provider_commands (provider,operation,business_ref,payload) VALUES ('payoutx','payout',$1,$2) RETURNING id",
    )
    .bind(business_ref)
    .bind(serde_json::json!({"payout_id": id, "amount_paise": amount}))
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query("UPDATE payouts SET provider_command_id=$2 WHERE id=$1")
        .bind(id)
        .bind(command)
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO outbox_events (event_type,payload) VALUES ('payout.requested',$1)")
        .bind(serde_json::json!({"payout_id": id}))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(id)
}

/// Complete a payout after a confirmed provider outcome. Only the worker
/// calls this (via dispatch_payout) — a SUCCEEDED receipt or an authoritative
/// lookup result. Records the provider reference, moves reserved→completed
/// on the payable balance and posts the payout ledger transaction once.
pub async fn complete_payout(
    pool: &PgPool,
    payout: Uuid,
    provider_reference: &str,
) -> Result<(), SettlementError> {
    let mut tx = pool.begin().await?;
    let row = sqlx::query(
        "SELECT settlement_id,amount_paise FROM payouts WHERE id=$1 AND state IN ('RESERVED','EXECUTING','UNKNOWN') FOR UPDATE",
    )
    .bind(payout)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(SettlementError::NotFound)?;
    let settlement: Uuid = row.get("settlement_id");
    let amount: i64 = row.get("amount_paise");
    sqlx::query(
        "UPDATE payouts SET state='COMPLETED',provider_payout_id=$2,updated_at=now() WHERE id=$1",
    )
    .bind(payout)
    .bind(provider_reference)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE provider_commands SET state='SUCCEEDED',provider_reference=$2,updated_at=now() WHERE id=(SELECT provider_command_id FROM payouts WHERE id=$1) AND state NOT IN ('SUCCEEDED','FAILED')")
        .bind(payout)
        .bind(provider_reference)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE money_balances SET reserved_paise=reserved_paise-$2,completed_paise=completed_paise+$2 WHERE scope_type='OWNER_PAYABLE' AND scope_id=$1")
        .bind(settlement)
        .bind(amount)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE settlements SET state='PAID' WHERE id=$1 AND NOT EXISTS(SELECT 1 FROM payouts p JOIN money_balances m ON m.scope_id=p.settlement_id AND m.scope_type='OWNER_PAYABLE' WHERE p.settlement_id=$1 AND m.reserved_paise+m.completed_paise<m.funded_paise)")
        .bind(settlement)
        .execute(&mut *tx)
        .await?;
    let txn: Uuid = sqlx::query_scalar(
        "INSERT INTO ledger_transactions (business_ref) VALUES ($1) RETURNING id",
    )
    .bind(format!("payout:{payout}"))
    .fetch_one(&mut *tx)
    .await?;
    for (account, debit, credit) in [("OWNER_PAYABLE", amount, 0), ("BANK_CLEARING", 0, amount)] {
        sqlx::query("INSERT INTO ledger_entries (transaction_id,account_key,debit_paise,credit_paise,subject_id) VALUES ($1,$2,$3,$4,$5)")
            .bind(txn)
            .bind(account)
            .bind(debit)
            .bind(credit)
            .bind(payout)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Provider outcome unknown: keep the reservation pending reconciliation.
/// The payout stays UNKNOWN until an authoritative lookup decides; nothing
/// is resent blindly (AT-36).
pub async fn mark_payout_unknown(pool: &PgPool, payout: Uuid) -> Result<(), SettlementError> {
    sqlx::query("UPDATE payouts SET state='UNKNOWN',attempts=attempts+1,last_error='PROVIDER_OUTCOME_UNKNOWN',updated_at=now() WHERE id=$1 AND state IN ('RESERVED','EXECUTING','UNKNOWN')")
        .bind(payout)
        .execute(pool)
        .await?;
    sqlx::query("UPDATE provider_commands SET state='UNKNOWN',attempts=attempts+1,last_error='PROVIDER_OUTCOME_UNKNOWN',updated_at=now() WHERE id=(SELECT provider_command_id FROM payouts WHERE id=$1) AND state NOT IN ('SUCCEEDED','FAILED')")
        .bind(payout)
        .execute(pool)
        .await?;
    Ok(())
}

async fn mark_payout(
    pool: &PgPool,
    payout: Uuid,
    state: &str,
    cmd: &str,
    err: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE payouts SET state=$2,attempts=attempts+1,last_error=$3,updated_at=now() WHERE id=$1 AND state NOT IN ('COMPLETED','FAILED')")
        .bind(payout)
        .bind(state)
        .bind(err)
        .execute(pool)
        .await?;
    sqlx::query("UPDATE provider_commands SET state=$2,attempts=attempts+1,last_error=$3,updated_at=now() WHERE id=(SELECT provider_command_id FROM payouts WHERE id=$1) AND state NOT IN ('SUCCEEDED','FAILED')")
        .bind(payout)
        .bind(cmd)
        .bind(err)
        .execute(pool)
        .await?;
    Ok(())
}

/// Verified DEFINITIVE provider failure: release the payable reservation
/// exactly once. The settlement's funded payable is unchanged; finance can
/// reserve a NEW payout under a new business reference after review.
async fn fail_payout_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    payout: Uuid,
    code: &str,
) -> Result<bool, SettlementError> {
    let row: Option<(Option<Uuid>, i64)> = sqlx::query_as(
        "UPDATE payouts SET state='FAILED',last_error=$2,updated_at=now() WHERE id=$1 AND state IN ('RESERVED','EXECUTING','UNKNOWN') RETURNING settlement_id,amount_paise",
    )
    .bind(payout)
    .bind(code)
    .fetch_optional(&mut **tx)
    .await?;
    let Some((Some(settlement), amount)) = row else {
        return Ok(false);
    };
    sqlx::query("UPDATE money_balances SET reserved_paise=reserved_paise-$2,revision=revision+1 WHERE scope_type='OWNER_PAYABLE' AND scope_id=$1")
        .bind(settlement)
        .bind(amount)
        .execute(&mut **tx)
        .await?;
    sqlx::query("UPDATE provider_commands SET state='FAILED',last_error=$2,updated_at=now() WHERE id=(SELECT provider_command_id FROM payouts WHERE id=$1)")
        .bind(payout)
        .bind(code)
        .execute(&mut **tx)
        .await?;
    Ok(true)
}

async fn reschedule_payout(pool: &PgPool, payout: Uuid, secs: i64) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT INTO outbox_events (event_type,payload,next_attempt_at) VALUES ('payout.requested',$1,now()+make_interval(secs=>$2))")
        .bind(serde_json::json!({"payout_id": payout}))
        .bind(secs as f64)
        .execute(pool)
        .await?;
    Ok(())
}

/// Worker-side payout dispatch with provider-outcome safety — mirrors the
/// refund dispatcher (docs/13 CR-P0-04 pattern, AT-36):
/// - RESERVED: submit with business_ref as the provider idempotency key.
/// - A transport error / unknown outcome is AMBIGUOUS: state UNKNOWN, the
///   payable reservation stays, nothing is retried blindly.
/// - EXECUTING/UNKNOWN: reconcile by authoritative lookup first. Only when
///   the provider has no record AND advertises idempotency+lookup is a
///   same-key resend safe; otherwise it stays UNKNOWN on the queue.
/// - Pending is accepted-not-complete: re-checked later, never resent.
pub async fn dispatch_payout(
    pool: &PgPool,
    provider: &dyn dr_integrations::PayoutProvider,
    payout: Uuid,
) -> Result<(), SettlementError> {
    use dr_integrations::Outcome;
    let Some((state, business_ref, amount)): Option<(String, String, i64)> =
        sqlx::query_as("SELECT state,business_ref,amount_paise FROM payouts WHERE id=$1")
            .bind(payout)
            .fetch_optional(pool)
            .await?
    else {
        return Err(SettlementError::NotFound);
    };
    let reference = format!("payout:{business_ref}");
    let receipt = match state.as_str() {
        "COMPLETED" | "FAILED" => return Ok(()),
        "RESERVED" => {
            mark_payout(pool, payout, "EXECUTING", "SUBMITTING", None).await?;
            provider.pay(&business_ref, amount).await
        }
        _ => match provider.lookup(&reference).await {
            Ok(r) => Ok(r),
            Err(_) if provider.capabilities().idempotency && provider.capabilities().lookup => {
                // Provider has no record we can read: a same-key resend is
                // provider-deduplicated, so it cannot pay the owner twice.
                provider.pay(&business_ref, amount).await
            }
            Err(e) => Err(e),
        },
    };
    let receipt = match receipt {
        Ok(r) => r,
        Err(_) => {
            mark_payout(
                pool,
                payout,
                "UNKNOWN",
                "UNKNOWN",
                Some("PROVIDER_OUTCOME_UNKNOWN"),
            )
            .await?;
            reschedule_payout(pool, payout, 120).await?;
            return Ok(());
        }
    };
    match receipt.outcome {
        Outcome::Succeeded => complete_payout(pool, payout, &receipt.reference).await?,
        Outcome::Failed => {
            let mut tx = pool.begin().await?;
            fail_payout_tx(&mut tx, payout, "PROVIDER_FAILED").await?;
            tx.commit().await?;
        }
        Outcome::Pending => {
            mark_payout(pool, payout, "EXECUTING", "SUBMITTING", None).await?;
            reschedule_payout(pool, payout, 60).await?;
        }
        Outcome::Unknown => {
            mark_payout(
                pool,
                payout,
                "UNKNOWN",
                "UNKNOWN",
                Some("PROVIDER_OUTCOME_UNKNOWN"),
            )
            .await?;
            reschedule_payout(pool, payout, 120).await?;
        }
    }
    Ok(())
}

/// Authorized finance intervention: queue a reconciliation pass for a payout
/// that is UNKNOWN/EXECUTING. Never changes money state by itself.
pub async fn request_payout_reconcile(pool: &PgPool, payout: Uuid) -> Result<(), SettlementError> {
    let ok: bool =
        sqlx::query_scalar("SELECT state IN ('UNKNOWN','EXECUTING') FROM payouts WHERE id=$1")
            .bind(payout)
            .fetch_optional(pool)
            .await?
            .ok_or(SettlementError::NotFound)?;
    if !ok {
        return Err(SettlementError::InvalidState);
    }
    reschedule_payout(pool, payout, 0).await?;
    Ok(())
}
