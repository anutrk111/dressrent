use sqlx::{PgPool, Row};
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
pub enum OrderOpsError {
    #[error("DATABASE_UNAVAILABLE")]
    Database(#[from] sqlx::Error),
    #[error("NOT_FOUND")]
    NotFound,
    #[error("FORBIDDEN")]
    Forbidden,
    #[error("INVALID_STATE")]
    InvalidState,
    #[error("UNIT_UNAVAILABLE")]
    UnitConflict,
    #[error("VERIFICATION_REQUIRED")]
    VerificationRequired,
    #[error("REFUND_CAP_EXCEEDED")]
    RefundCap,
}

/// BR-36 / docs/10 §10: CUSTOMER_BOOKING identity submission requires, checked
/// transactionally: (1) the order belongs to the customer, (2) a
/// server-verified captured payment exists for it, (3) the customer is
/// eligible to submit/resubmit.
pub async fn submit_customer_identity(
    pool: &PgPool,
    user: Uuid,
    order: Uuid,
    media: Uuid,
) -> Result<Uuid, OrderOpsError> {
    let mut tx = pool.begin().await?;
    let owned: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM orders WHERE id=$1 AND user_id=$2)")
            .bind(order)
            .bind(user)
            .fetch_one(&mut *tx)
            .await?;
    if !owned {
        return Err(OrderOpsError::Forbidden);
    }
    let captured: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM payments p JOIN checkout_sessions cs ON cs.id=p.checkout_session_id JOIN orders o ON o.checkout_session_id=cs.id WHERE o.id=$1 AND p.state='CAPTURED' AND p.verified_by IN ('EVENT','RECONCILIATION'))",
    )
    .bind(order)
    .fetch_one(&mut *tx)
    .await?;
    if !captured {
        return Err(OrderOpsError::VerificationRequired);
    }
    let pending: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM identity_submissions WHERE user_id=$1 AND purpose='CUSTOMER_BOOKING' AND status='PENDING_REVIEW')",
    )
    .bind(user)
    .fetch_one(&mut *tx)
    .await?;
    if pending {
        return Err(OrderOpsError::InvalidState);
    }
    let media_ok: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM media_assets WHERE id=$1 AND owner_user_id=$2 AND classification='IDENTITY' AND state='FINALIZED')",
    )
    .bind(media)
    .bind(user)
    .fetch_one(&mut *tx)
    .await?;
    if !media_ok {
        return Err(OrderOpsError::InvalidState);
    }
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO identity_submissions (user_id,purpose,revision,media_id,trigger_order_id) VALUES ($1,'CUSTOMER_BOOKING',(SELECT COALESCE(max(revision),0)+1 FROM identity_submissions WHERE user_id=$1 AND purpose='CUSTOMER_BOOKING'),$2,$3) RETURNING id",
    )
    .bind(user)
    .bind(media)
    .bind(order)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(id)
}

/// Reviewer decision on a customer submission; APPROVED inserts the reusable
/// customer_verification record.
pub async fn decide_customer_identity(
    pool: &PgPool,
    submission: Uuid,
    reviewer: Uuid,
    decision: &str,
) -> Result<(), OrderOpsError> {
    let mut tx = pool.begin().await?;
    let row = sqlx::query(
        "SELECT user_id FROM identity_submissions WHERE id=$1 AND purpose='CUSTOMER_BOOKING' AND status='PENDING_REVIEW' FOR UPDATE",
    )
    .bind(submission)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(OrderOpsError::NotFound)?;
    sqlx::query("UPDATE identity_submissions SET status=$2 WHERE id=$1")
        .bind(submission)
        .bind(decision)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO verification_decisions (submission_id,reviewer_user_id,decision) VALUES ($1,$2,$3)",
    )
    .bind(submission)
    .bind(reviewer)
    .bind(decision)
    .execute(&mut *tx)
    .await?;
    if decision == "APPROVED" {
        sqlx::query(
            "INSERT INTO customer_verification (user_id,approved_submission_id) VALUES ($1,$2) ON CONFLICT (user_id) DO NOTHING",
        )
        .bind(row.get::<Uuid, _>("user_id"))
        .bind(submission)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Reschedule an item to a new range (docs/10 9.7): validate the new range is
/// free, then swap occupancy atomically — the original stays effective if
/// anything fails.
pub async fn reschedule_item(
    pool: &PgPool,
    item: Uuid,
    actor: Uuid,
    new_start: &str,
    new_end: &str,
) -> Result<(), OrderOpsError> {
    let mut tx = pool.begin().await?;
    let row = sqlx::query(
        "SELECT oi.unit_id,oi.state,oi.occupied_range,o.user_id,o.checkout_session_id FROM order_items oi JOIN orders o ON o.id=oi.order_id WHERE oi.id=$1 FOR UPDATE OF oi,o",
    )
    .bind(item)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(OrderOpsError::NotFound)?;
    if row.get::<Uuid, _>("user_id") != actor {
        return Err(OrderOpsError::Forbidden);
    }
    if !matches!(
        row.get::<String, _>("state").as_str(),
        "CONFIRMED" | "DELIVERED"
    ) {
        return Err(OrderOpsError::InvalidState);
    }
    let unit: Uuid = row.get("unit_id");
    // New range must not collide with OTHER active occupancy on this unit.
    let conflict: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM unit_occupancy WHERE unit_id=$1 AND occupied_range && tstzrange($2::timestamptz,$3::timestamptz,'[)') AND state IN ('HELD','CONFIRMED','ACTIVE_BLOCK') AND holder_id<>$4)",
    )
    .bind(unit)
    .bind(new_start)
    .bind(new_end)
    .bind(row.get::<Uuid, _>("checkout_session_id"))
    .fetch_one(&mut *tx)
    .await?;
    if conflict {
        return Err(OrderOpsError::UnitConflict);
    }
    // Swap: release old row, insert the new CONFIRMED range — same tx.
    sqlx::query(
        "UPDATE unit_occupancy SET state='RELEASED' WHERE unit_id=$1 AND holder_id=$2 AND state IN ('HELD','CONFIRMED')",
    )
    .bind(unit)
    .bind(row.get::<Uuid, _>("checkout_session_id"))
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO unit_occupancy (unit_id,occupied_range,rental_range,state,holder_type,holder_id) VALUES ($1,tstzrange($2::timestamptz,$3::timestamptz,'[)'),tstzrange($2::timestamptz,$3::timestamptz,'[)'),'CONFIRMED','ORDER',$4)",
    )
    .bind(unit)
    .bind(new_start)
    .bind(new_end)
    .bind(row.get::<Uuid, _>("checkout_session_id"))
    .execute(&mut *tx)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db)
            if db.is_unique_violation() || db.code().as_deref() == Some("23P01") =>
        {
            OrderOpsError::UnitConflict
        }
        _ => OrderOpsError::Database(e),
    })?;
    sqlx::query("UPDATE order_items SET rental_range=tstzrange($2::timestamptz,$3::timestamptz,'[)'),occupied_range=tstzrange($2::timestamptz,$3::timestamptz,'[)'),item_revision=item_revision+1 WHERE id=$1")
        .bind(item)
        .bind(new_start)
        .bind(new_end)
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO change_requests (order_item_id,kind,requested_by,old_range,new_range) VALUES ($1,'RESCHEDULE',$2,$3,tstzrange($4::timestamptz,$5::timestamptz,'[)'))")
        .bind(item)
        .bind(actor)
        .bind(row.get::<sqlx::postgres::types::PgRange<chrono::DateTime<chrono::Utc>>, _>("occupied_range"))
        .bind(new_start)
        .bind(new_end)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// Cancel one order item (BR-42 provisional full refund): releases unit and
/// visit resources, reserves a refund from the funded balance, posts the
/// reversal ledger — all in one transaction.
pub async fn cancel_item(pool: &PgPool, item: Uuid, actor: Uuid) -> Result<(), OrderOpsError> {
    let mut tx = pool.begin().await?;
    let row = sqlx::query(
        "SELECT oi.unit_id,oi.state,oi.rent_paise,oi.deposit_paise,oi.delivery_visit_id,oi.pickup_visit_id,o.user_id,o.checkout_session_id,o.id AS oid FROM order_items oi JOIN orders o ON o.id=oi.order_id WHERE oi.id=$1 FOR UPDATE OF oi,o",
    )
    .bind(item)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(OrderOpsError::NotFound)?;
    if row.get::<Uuid, _>("user_id") != actor {
        return Err(OrderOpsError::Forbidden);
    }
    if !matches!(
        row.get::<String, _>("state").as_str(),
        "CONFIRMED" | "DELIVERED"
    ) {
        return Err(OrderOpsError::InvalidState);
    }
    let session: Uuid = row.get("checkout_session_id");
    // Release unit occupancy for this item's unit.
    sqlx::query(
        "UPDATE unit_occupancy SET state='RELEASED' WHERE unit_id=$1 AND holder_id=$2 AND state IN ('HELD','CONFIRMED')",
    )
    .bind(row.get::<Uuid, _>("unit_id"))
    .bind(session)
    .execute(&mut *tx)
    .await?;
    // Visits: this item stops referencing its visits. A session's reference to
    // the shared physical visit is dropped only when none of ITS other active
    // items still use it; slot capacity is freed only when the last reference
    // from any session leaves (drop_ref_tx owns the counters).
    for col in ["delivery_visit_id", "pickup_visit_id"] {
        let Some(visit) = row.get::<Option<Uuid>, _>(col) else {
            continue;
        };
        let (slot, key): (Uuid, String) =
            sqlx::query_as("SELECT slot_id,address_key FROM visits WHERE id=$1 FOR UPDATE")
                .bind(visit)
                .fetch_one(&mut *tx)
                .await?;
        let left: i32 = sqlx::query_scalar(
            "UPDATE visits SET item_refcount=item_refcount-1 WHERE id=$1 AND item_refcount>0 RETURNING item_refcount",
        )
        .bind(visit)
        .fetch_one(&mut *tx)
        .await?;
        let session_still_uses: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM order_items WHERE order_id=$1 AND id<>$2 AND state<>'CANCELLED' AND (delivery_visit_id=$3 OR pickup_visit_id=$3)",
        )
        .bind(row.get::<Uuid, _>("oid"))
        .bind(item)
        .bind(visit)
        .fetch_one(&mut *tx)
        .await?;
        if session_still_uses == 0 {
            let reservation: Option<Uuid> = sqlx::query_scalar(
                "SELECT id FROM capacity_reservations WHERE slot_id=$1 AND visit_key=$2 AND state IN ('HELD','CONFIRMED')",
            )
            .bind(slot)
            .bind(&key)
            .fetch_optional(&mut *tx)
            .await?;
            if let Some(reservation) = reservation {
                crate::availability::drop_ref_tx(&mut tx, reservation, session, "RELEASED")
                    .await
                    .map_err(|e| match e {
                        crate::availability::AvailabilityError::Database(e) => {
                            OrderOpsError::Database(e)
                        }
                        _ => OrderOpsError::InvalidState,
                    })?;
            }
        }
        if left == 0 {
            sqlx::query("UPDATE visits SET state='CANCELLED' WHERE id=$1")
                .bind(visit)
                .execute(&mut *tx)
                .await?;
        }
    }
    let amount: i64 = row.get::<i64, _>("rent_paise") + row.get::<i64, _>("deposit_paise");
    let payment: Uuid = sqlx::query_scalar("SELECT id FROM payments WHERE order_id=$1")
        .bind(row.get::<Uuid, _>("oid"))
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(OrderOpsError::NotFound)?;
    // Reserve THIS item's rent and deposit against ITS OWN allocations (locked,
    // conditional); create the durable provider command in the same tx.
    let refund = crate::checkout::reserve_cancellation_refund_tx(
        &mut tx,
        payment,
        item,
        &format!("refund-cancel:{item}"),
    )
    .await
    .map_err(|e| match e {
        crate::checkout::CheckoutError::RefundCap => OrderOpsError::RefundCap,
        crate::checkout::CheckoutError::Database(e) => OrderOpsError::Database(e),
        _ => OrderOpsError::InvalidState,
    })?;
    // Reversal: release deferred rent + deposit liability into refund payable.
    let txn: Uuid = sqlx::query_scalar(
        "INSERT INTO ledger_transactions (business_ref) VALUES ($1) RETURNING id",
    )
    .bind(format!("cancel:{item}"))
    .fetch_one(&mut *tx)
    .await?;
    for (account, debit, credit) in [
        ("DEFERRED_RENTAL", row.get::<i64, _>("rent_paise"), 0),
        (
            "CUSTOMER_DEPOSIT_LIABILITY",
            row.get::<i64, _>("deposit_paise"),
            0,
        ),
        ("CUSTOMER_REFUND_PAYABLE", 0, amount),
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
    sqlx::query("INSERT INTO cancellations (order_item_id,requested_by,refund_request_id) VALUES ($1,$2,$3)")
        .bind(item)
        .bind(actor)
        .bind(refund)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "UPDATE order_items SET state='CANCELLED',item_revision=item_revision+1 WHERE id=$1",
    )
    .bind(item)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE orders SET state=CASE WHEN NOT EXISTS(SELECT 1 FROM order_items WHERE order_id=$1 AND state<>'CANCELLED') THEN 'CANCELLED' ELSE 'PARTIALLY_CANCELLED' END WHERE id=$1",
    )
    .bind(row.get::<Uuid, _>("oid"))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Customer's own order list for the account page (docs/06 order tracking).
#[derive(Debug, serde::Serialize)]
pub struct MyOrder {
    pub order_id: Uuid,
    pub order_ref: String,
    pub state: String,
    pub item_count: i64,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

pub async fn my_orders(pool: &PgPool, user: Uuid) -> Result<Vec<MyOrder>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT o.id,o.order_ref,o.state,o.created_at,(SELECT count(*) FROM order_items i WHERE i.order_id=o.id) AS item_count FROM orders o WHERE o.user_id=$1 ORDER BY o.created_at DESC LIMIT 100",
    )
    .bind(user)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| MyOrder {
            order_id: r.get("id"),
            order_ref: r.get("order_ref"),
            state: r.get("state"),
            item_count: r.get("item_count"),
            created_at: r.get("created_at"),
        })
        .collect())
}

/// Staff Mode: tasks assigned to the caller (docs/06 — assigned work list,
/// only operationally necessary fields).
#[derive(Debug, serde::Serialize)]
pub struct MyTask {
    pub task_id: Uuid,
    pub kind: String,
    pub state: String,
    pub order_item_id: Option<Uuid>,
    pub unit_id: Option<Uuid>,
    pub visit_id: Option<Uuid>,
    pub notes: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

pub async fn my_tasks(pool: &PgPool, user: Uuid) -> Result<Vec<MyTask>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT id,kind,state,order_item_id,unit_id,visit_id,notes,created_at FROM staff_tasks WHERE assigned_to=$1 AND state<>'CANCELLED' ORDER BY created_at DESC LIMIT 100",
    )
    .bind(user)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| MyTask {
            task_id: r.get("id"),
            kind: r.get("kind"),
            state: r.get("state"),
            order_item_id: r.get("order_item_id"),
            unit_id: r.get("unit_id"),
            visit_id: r.get("visit_id"),
            notes: r.get("notes"),
            created_at: r.get("created_at"),
        })
        .collect())
}

/// Owner/Boutique workspace: caller's profile, applications, offers,
/// listings and payable totals (docs/06 — registration → payout status).
pub async fn my_partner(pool: &PgPool, user: Uuid) -> Result<serde_json::Value, sqlx::Error> {
    let profile: Option<serde_json::Value> = sqlx::query_scalar(
        "SELECT jsonb_build_object('profile_id',p.id,'type',p.type,'state',p.status,'is_owner',(p.owner_user_id=$1)) FROM partner_profiles p WHERE p.owner_user_id=$1 OR EXISTS(SELECT 1 FROM boutique_memberships b WHERE b.boutique_id=(SELECT boutiques.id FROM boutiques WHERE boutiques.partner_profile_id=p.id) AND b.user_id=$1 AND b.revoked_at IS NULL) LIMIT 1",
    )
    .bind(user)
    .fetch_optional(pool)
    .await?;
    let applications: serde_json::Value = sqlx::query_scalar(
        "SELECT COALESCE(jsonb_agg(x),'[]') FROM (SELECT id,type,state,revision,boutique_name FROM registration_applications WHERE applicant_user_id=$1 ORDER BY created_at DESC LIMIT 20) x",
    )
    .bind(user)
    .fetch_one(pool)
    .await?;
    let listings: serde_json::Value = sqlx::query_scalar(
        "SELECT COALESCE(jsonb_agg(x),'[]') FROM (SELECT l.id,l.publication_state,c.name AS category,t.rent_paise,t.deposit_paise FROM listings l JOIN partner_profiles p ON p.id=l.partner_profile_id JOIN categories c ON c.id=l.category_id JOIN listing_terms t ON t.listing_id=l.id AND t.revision=1 WHERE p.owner_user_id=$1 OR EXISTS(SELECT 1 FROM boutique_memberships b WHERE b.boutique_id=(SELECT boutiques.id FROM boutiques WHERE boutiques.partner_profile_id=p.id) AND b.user_id=$1 AND b.revoked_at IS NULL) LIMIT 50) x",
    )
    .bind(user)
    .fetch_one(pool)
    .await?;
    let listing_applications: serde_json::Value = sqlx::query_scalar(
        "SELECT COALESCE(jsonb_agg(x),'[]') FROM (SELECT a.id,a.state,a.revision,c.name AS category,COALESCE((c.measurement_rules->>'required_photos')::bigint,0) AS required_photos FROM listing_applications a JOIN partner_profiles p ON p.id=a.partner_profile_id JOIN categories c ON c.id=a.category_id WHERE p.owner_user_id=$1 OR EXISTS(SELECT 1 FROM boutique_memberships b WHERE b.boutique_id=(SELECT boutiques.id FROM boutiques WHERE boutiques.partner_profile_id=p.id) AND b.user_id=$1 AND b.revoked_at IS NULL) ORDER BY a.created_at DESC LIMIT 50) x",
    )
    .bind(user)
    .fetch_one(pool)
    .await?;
    let offers: serde_json::Value = sqlx::query_scalar(
        "SELECT COALESCE(jsonb_agg(x),'[]') FROM (SELECT o.id,o.application_id,o.state,o.rent_paise,o.deposit_paise,o.owner_share_bps,o.daily_late_paise,o.min_commitment_days,o.expires_at,o.agreement_id,av.version AS agreement_version,(p.owner_user_id=$1) AS can_accept FROM offers o JOIN listing_applications a ON a.id=o.application_id JOIN partner_profiles p ON p.id=a.partner_profile_id JOIN agreement_versions av ON av.id=o.agreement_id WHERE p.owner_user_id=$1 OR EXISTS(SELECT 1 FROM boutique_memberships b WHERE b.boutique_id=(SELECT boutiques.id FROM boutiques WHERE boutiques.partner_profile_id=p.id) AND b.user_id=$1 AND b.revoked_at IS NULL) ORDER BY o.created_at DESC LIMIT 50) x",
    )
    .bind(user)
    .fetch_one(pool)
    .await?;
    let payable: serde_json::Value = sqlx::query_scalar(
        "SELECT COALESCE(jsonb_build_object('funded_paise',COALESCE(sum(m.funded_paise),0),'reserved_paise',COALESCE(sum(m.reserved_paise),0),'completed_paise',COALESCE(sum(m.completed_paise),0)),'{}') FROM money_balances m JOIN settlements s ON s.id=m.scope_id JOIN partner_profiles p ON p.id=s.owner_id WHERE m.scope_type='OWNER_PAYABLE' AND (p.owner_user_id=$1 OR EXISTS(SELECT 1 FROM boutique_memberships b WHERE b.boutique_id=(SELECT boutiques.id FROM boutiques WHERE boutiques.partner_profile_id=p.id) AND b.user_id=$1 AND b.revoked_at IS NULL))",
    )
    .bind(user)
    .fetch_one(pool)
    .await?;
    Ok(
        serde_json::json!({"profile":profile,"applications":applications,"listing_applications":listing_applications,"listings":listings,"offers":offers,"payable":payable}),
    )
}
