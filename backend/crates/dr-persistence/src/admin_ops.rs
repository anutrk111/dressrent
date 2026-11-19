//! Admin-operated controls: booking policy revisions, serviceability,
//! slot templates/capacity and the operational review queue (docs/06,
//! docs/14 CR-2-03). Every write audits actor + change; policy values stay
//! provisional until a CONFIRMED decision_records entry clears the flag.
use sqlx::{PgPool, Row};
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
pub enum AdminError {
    #[error("DATABASE_UNAVAILABLE")]
    Database(#[from] sqlx::Error),
    #[error("NOT_FOUND")]
    NotFound,
    #[error("INVALID_STATE")]
    InvalidState,
    #[error("DECISION_REQUIRED")]
    DecisionRequired,
    #[error("CAPACITY_CONFLICT")]
    CapacityConflict,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct BookingPolicy {
    pub revision: i32,
    pub hold_secs: i32,
    pub horizon_days: i32,
    pub min_lead_minutes: i32,
    pub max_rental_days: Option<i32>,
    pub provisional: bool,
}

#[derive(Debug, Default)]
pub struct PolicyPatch {
    pub hold_secs: Option<i32>,
    pub horizon_days: Option<i32>,
    pub min_lead_minutes: Option<i32>,
    /// Some(v) writes the column (v may be None = unconstrained); None leaves it.
    pub max_rental_days: Option<Option<i32>>,
    /// Clear `provisional` — only honoured with a CONFIRMED decision id.
    pub confirm_decision_id: Option<String>,
}

pub async fn get_booking_policy(pool: &PgPool) -> Result<BookingPolicy, AdminError> {
    let row = sqlx::query(
        "SELECT revision,hold_secs,horizon_days,min_lead_minutes,max_rental_days,provisional FROM booking_policy",
    )
    .fetch_one(pool)
    .await?;
    Ok(BookingPolicy {
        revision: row.get("revision"),
        hold_secs: row.get("hold_secs"),
        horizon_days: row.get("horizon_days"),
        min_lead_minutes: row.get("min_lead_minutes"),
        max_rental_days: row.get("max_rental_days"),
        provisional: row.get("provisional"),
    })
}

/// Revisioned policy write (AT-34: past quotes/bookings keep the revision
/// they snapshotted; only new work sees the new values). Clearing
/// `provisional` requires a CONFIRMED decision record — the API can never
/// decide an open business question by itself (O-01..O-13 stay PROPOSED).
pub async fn update_booking_policy(
    pool: &PgPool,
    actor: Uuid,
    patch: PolicyPatch,
) -> Result<BookingPolicy, AdminError> {
    if let Some(secs) = patch.hold_secs
        && !(60..=3600).contains(&secs)
    {
        return Err(AdminError::InvalidState);
    }
    if let Some(days) = patch.horizon_days
        && days <= 0
    {
        return Err(AdminError::InvalidState);
    }
    if let Some(min) = patch.min_lead_minutes
        && min < 0
    {
        return Err(AdminError::InvalidState);
    }
    if let Some(Some(days)) = patch.max_rental_days
        && days <= 0
    {
        return Err(AdminError::InvalidState);
    }
    let mut tx = pool.begin().await?;
    if let Some(decision) = &patch.confirm_decision_id {
        let confirmed: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM decision_records WHERE id=$1 AND status='CONFIRMED')",
        )
        .bind(decision)
        .fetch_one(&mut *tx)
        .await?;
        if !confirmed {
            return Err(AdminError::DecisionRequired);
        }
    }
    let touch_max = patch.max_rental_days.is_some();
    let row = sqlx::query(
        "UPDATE booking_policy SET revision=revision+1,updated_at=now(),\
         hold_secs=COALESCE($1,hold_secs),horizon_days=COALESCE($2,horizon_days),\
         min_lead_minutes=COALESCE($3,min_lead_minutes),\
         max_rental_days=CASE WHEN $4 THEN $5 ELSE max_rental_days END,\
         provisional=CASE WHEN $6 THEN false ELSE provisional END \
         RETURNING revision,hold_secs,horizon_days,min_lead_minutes,max_rental_days,provisional",
    )
    .bind(patch.hold_secs)
    .bind(patch.horizon_days)
    .bind(patch.min_lead_minutes)
    .bind(touch_max)
    .bind(patch.max_rental_days.flatten())
    .bind(patch.confirm_decision_id.is_some())
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query("INSERT INTO audit_events (actor_id,event_type,payload) VALUES ($1,'policy.booking_update',$2)")
        .bind(actor)
        .bind(serde_json::json!({
            "hold_secs": patch.hold_secs,
            "horizon_days": patch.horizon_days,
            "min_lead_minutes": patch.min_lead_minutes,
            "max_rental_days": patch.max_rental_days,
            "decision_id": patch.confirm_decision_id,
            "revision": row.get::<i32, _>("revision"),
        }))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(BookingPolicy {
        revision: row.get("revision"),
        hold_secs: row.get("hold_secs"),
        horizon_days: row.get("horizon_days"),
        min_lead_minutes: row.get("min_lead_minutes"),
        max_rental_days: row.get("max_rental_days"),
        provisional: row.get("provisional"),
    })
}

/// Activate/deactivate a pincode (BR-32). Deactivation returns the number of
/// future commitments flagged for operational review — new checkouts are
/// rejected by the existing serviceability check, while booked work gets an
/// ops_reviews row instead of a silent cancel (AT-45).
/// `city` upserts a new (city, pincode) row; without it all rows for the
/// pincode are updated to match the city-agnostic serviceability check.
pub async fn set_pincode_active(
    pool: &PgPool,
    actor: Uuid,
    pincode: &str,
    active: bool,
    city: Option<Uuid>,
) -> Result<i64, AdminError> {
    let mut tx = pool.begin().await?;
    match city {
        Some(city) => {
            sqlx::query("INSERT INTO serviceable_pincodes (city_id,pincode,active) VALUES ($1,$2,$3) ON CONFLICT (city_id,pincode) DO UPDATE SET active=$3")
                .bind(city)
                .bind(pincode)
                .bind(active)
                .execute(&mut *tx)
                .await?
                .rows_affected()
        }
        None => {
            let n = sqlx::query("UPDATE serviceable_pincodes SET active=$2 WHERE pincode=$1")
                .bind(pincode)
                .bind(active)
                .execute(&mut *tx)
                .await?
                .rows_affected();
            if n == 0 {
                return Err(AdminError::NotFound);
            }
            n
        }
    };
    let mut flagged = 0i64;
    if !active {
        // Commitments whose accepted quote carries this delivery pincode and
        // whose work has not yet reached a terminal state.
        let items: Vec<Uuid> = sqlx::query_scalar(
            "SELECT oi.id FROM order_items oi \
             JOIN orders o ON o.id=oi.order_id \
             JOIN checkout_sessions cs ON cs.id=o.checkout_session_id \
             JOIN quotes q ON q.id=cs.quote_id \
             WHERE oi.state IN ('CONFIRMED','FULFILLING','DELIVERED') \
               AND EXISTS (SELECT 1 FROM jsonb_array_elements(q.items) it \
                           WHERE it->>'delivery_pincode'=$1)",
        )
        .bind(pincode)
        .fetch_all(&mut *tx)
        .await?;
        for item in &items {
            sqlx::query("INSERT INTO ops_reviews (kind,subject_id,reason) VALUES ('PINCODE_DISABLED',$1,$2)")
                .bind(item)
                .bind(format!("pincode {pincode} deactivated with open commitment"))
                .execute(&mut *tx)
                .await?;
        }
        flagged = items.len() as i64;
    }
    sqlx::query("INSERT INTO audit_events (actor_id,event_type,payload) VALUES ($1,'serviceability.pincode',$2)")
        .bind(actor)
        .bind(serde_json::json!({"pincode": pincode, "active": active, "flagged": flagged}))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(flagged)
}

pub async fn create_slot_template(
    pool: &PgPool,
    actor: Uuid,
    city: Uuid,
    kind: &str,
    start: chrono::NaiveTime,
    end: chrono::NaiveTime,
) -> Result<Uuid, AdminError> {
    if !matches!(kind, "DELIVERY" | "PICKUP") || start >= end {
        return Err(AdminError::InvalidState);
    }
    let mut tx = pool.begin().await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO slot_templates (city_id,kind,start_time,end_time) VALUES ($1,$2,$3,$4) RETURNING id",
    )
    .bind(city)
    .bind(kind)
    .bind(start)
    .bind(end)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query("INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,'serviceability.slot_template',$2,$3)")
        .bind(actor)
        .bind(id)
        .bind(serde_json::json!({"kind": kind, "city_id": city}))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(id)
}

pub async fn set_slot_template_active(
    pool: &PgPool,
    actor: Uuid,
    template: Uuid,
    active: bool,
) -> Result<(), AdminError> {
    let n = sqlx::query("UPDATE slot_templates SET active=$2 WHERE id=$1")
        .bind(template)
        .bind(active)
        .execute(pool)
        .await?
        .rows_affected();
    if n == 0 {
        return Err(AdminError::NotFound);
    }
    sqlx::query("INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,'serviceability.slot_template',$2,$3)")
        .bind(actor)
        .bind(template)
        .bind(serde_json::json!({"active": active}))
        .execute(pool)
        .await?;
    Ok(())
}

/// Resize a slot's shared capacity. Never below the reserved+confirmed load —
/// the database CHECK also enforces this, so the pre-check only improves the
/// error. Reductions touching held work are flagged for review.
pub async fn set_slot_capacity(
    pool: &PgPool,
    actor: Uuid,
    slot: Uuid,
    capacity: i32,
) -> Result<(), AdminError> {
    let mut tx = pool.begin().await?;
    let n = sqlx::query(
        "UPDATE slot_instances SET capacity=$2 WHERE id=$1 AND reserved_count+confirmed_count<=$2",
    )
    .bind(slot)
    .bind(capacity)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if n == 0 {
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM slot_instances WHERE id=$1)")
                .bind(slot)
                .fetch_one(&mut *tx)
                .await?;
        return Err(if exists {
            AdminError::CapacityConflict
        } else {
            AdminError::NotFound
        });
    }
    let open: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM capacity_reservations WHERE slot_id=$1 AND state IN ('HELD','CONFIRMED')",
    )
    .bind(slot)
    .fetch_one(&mut *tx)
    .await?;
    if open > 0 {
        sqlx::query(
            "INSERT INTO ops_reviews (kind,subject_id,reason) VALUES ('SLOT_CAPACITY',$1,$2)",
        )
        .bind(slot)
        .bind(format!(
            "capacity set to {capacity} with {open} open reservations"
        ))
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query("INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,'serviceability.slot_capacity',$2,$3)")
        .bind(actor)
        .bind(slot)
        .bind(serde_json::json!({"capacity": capacity, "open_reservations": open}))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

#[derive(Debug, serde::Serialize)]
pub struct OpsReview {
    pub id: Uuid,
    pub kind: String,
    pub subject_id: Uuid,
    pub reason: String,
    pub state: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

pub async fn list_ops_reviews(
    pool: &PgPool,
    only_open: bool,
) -> Result<Vec<OpsReview>, AdminError> {
    let rows = sqlx::query(
        "SELECT id,kind,subject_id,reason,state,created_at FROM ops_reviews WHERE (NOT $1 OR state='OPEN') ORDER BY created_at DESC LIMIT 200",
    )
    .bind(only_open)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| OpsReview {
            id: r.get("id"),
            kind: r.get("kind"),
            subject_id: r.get("subject_id"),
            reason: r.get("reason"),
            state: r.get("state"),
            created_at: r.get("created_at"),
        })
        .collect())
}

pub async fn resolve_ops_review(pool: &PgPool, actor: Uuid, id: Uuid) -> Result<(), AdminError> {
    let n = sqlx::query(
        "UPDATE ops_reviews SET state='RESOLVED',resolved_at=now(),resolved_by=$2 WHERE id=$1 AND state='OPEN'",
    )
    .bind(id)
    .bind(actor)
    .execute(pool)
    .await?
    .rows_affected();
    if n == 0 {
        return Err(AdminError::NotFound);
    }
    sqlx::query("INSERT INTO audit_events (actor_id,event_type,aggregate_id) VALUES ($1,'ops.review_resolved',$2)")
        .bind(actor)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct OpsMetrics {
    pub open_reviews: i64,
    pub recon_queue: i64,
    pub pending_partner_applications: i64,
    pub pending_identity_submissions: i64,
    pub pending_listing_applications: i64,
    pub tasks_due_today: i64,
}

/// Overview-dashboard counts (single query per domain, scoped admin reads).
pub async fn ops_metrics(pool: &PgPool) -> Result<OpsMetrics, AdminError> {
    let row = sqlx::query(
        "SELECT
          (SELECT count(*) FROM ops_reviews WHERE state='OPEN') AS open_reviews,
          (SELECT count(*) FROM provider_commands WHERE state NOT IN ('SUCCEEDED','FAILED')) AS recon_queue,
          (SELECT count(*) FROM registration_applications WHERE state='SUBMITTED') AS pending_partner_applications,
          (SELECT count(*) FROM identity_submissions WHERE status='PENDING_REVIEW') AS pending_identity_submissions,
          (SELECT count(*) FROM listing_applications WHERE state NOT IN ('DRAFT','APPROVED','REJECTED')) AS pending_listing_applications,
          (SELECT count(*) FROM staff_tasks WHERE state IN ('OPEN','IN_PROGRESS') AND created_at::date=current_date) AS tasks_due_today",
    )
    .fetch_one(pool)
    .await?;
    Ok(OpsMetrics {
        open_reviews: row.get("open_reviews"),
        recon_queue: row.get("recon_queue"),
        pending_partner_applications: row.get("pending_partner_applications"),
        pending_identity_submissions: row.get("pending_identity_submissions"),
        pending_listing_applications: row.get("pending_listing_applications"),
        tasks_due_today: row.get("tasks_due_today"),
    })
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct OverviewVisit {
    pub id: Uuid,
    pub kind: String,
    pub state: String,
    pub starts_at: chrono::DateTime<chrono::Utc>,
    pub ends_at: chrono::DateTime<chrono::Utc>,
    pub city_name: Option<String>,
    pub item_refcount: i32,
}
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct OverviewTask {
    pub id: Uuid,
    pub kind: String,
    pub state: String,
    pub assigned_to: Option<Uuid>,
    pub visit_starts_at: Option<chrono::DateTime<chrono::Utc>>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct OverviewCleaning {
    pub id: Uuid,
    pub cleaner_name: String,
    pub state: String,
    pub items: i64,
    pub dispatched_at: Option<chrono::DateTime<chrono::Utc>>,
}
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct OverviewCommitment {
    pub id: Uuid,
    pub listing_id: Uuid,
    pub end_at: chrono::DateTime<chrono::Utc>,
}
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct OverviewRenewal {
    pub id: Uuid,
    pub commitment_id: Uuid,
    pub state: String,
    pub requested_at: chrono::DateTime<chrono::Utc>,
    pub decided_at: Option<chrono::DateTime<chrono::Utc>>,
}
/// Operational overview feed for the admin dashboard (docs/06). Counts and
/// references only — no customer identity data or address snapshots.
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct OpsOverview {
    pub generated_at: chrono::DateTime<chrono::Utc>,
    /// DELIVERY visits scheduled in the future (preview capped at 50).
    pub upcoming_deliveries: Vec<OverviewVisit>,
    /// Exact total of upcoming delivery visits (unaffected by preview cap).
    pub upcoming_deliveries_total: i64,
    /// PICKUP visits whose slot already ended without completion (preview capped at 50).
    pub pickup_backlog: Vec<OverviewVisit>,
    /// Exact total of overdue pickup visits (unaffected by preview cap).
    pub pickup_backlog_total: i64,
    /// Open/in-progress staff tasks past their visit slot or older than 24h (preview capped at 100).
    pub overdue_tasks: Vec<OverviewTask>,
    /// Exact total of overdue tasks (unaffected by preview cap).
    pub overdue_tasks_total: i64,
    /// Cleaning jobs still open.
    pub cleaning_open: Vec<OverviewCleaning>,
    pub identity_pending: i64,
    pub identity_oldest_pending_at: Option<chrono::DateTime<chrono::Utc>>,
    /// ACTIVE listing commitments ending within 14 days (or already past).
    pub expiring_commitments: Vec<OverviewCommitment>,
    pub pending_renewals: Vec<OverviewRenewal>,
}

const OVERVIEW_VISIT_TAIL: &str =
    "FROM visits v JOIN slot_instances si ON si.id=v.slot_id LEFT JOIN cities c ON c.id=si.city_id";

pub async fn ops_overview(pool: &PgPool) -> Result<OpsOverview, AdminError> {
    let generated_at: chrono::DateTime<chrono::Utc> =
        sqlx::query_scalar("SELECT now()").fetch_one(pool).await?;
    let deliveries = sqlx::query(&format!(
        "SELECT v.id,v.kind,v.state,lower(si.slot_range) AS starts_at,upper(si.slot_range) AS ends_at,c.name AS city_name,v.item_refcount,count(*) OVER() AS total_count {OVERVIEW_VISIT_TAIL} WHERE v.kind='DELIVERY' AND v.state='SCHEDULED' AND lower(si.slot_range) > now() ORDER BY starts_at LIMIT 50"
    ))
    .fetch_all(pool)
    .await?;
    let pickups = sqlx::query(&format!(
        "SELECT v.id,v.kind,v.state,lower(si.slot_range) AS starts_at,upper(si.slot_range) AS ends_at,c.name AS city_name,v.item_refcount,count(*) OVER() AS total_count {OVERVIEW_VISIT_TAIL} WHERE v.kind='PICKUP' AND v.state='SCHEDULED' AND lower(si.slot_range) <= now() ORDER BY starts_at LIMIT 50"
    ))
    .fetch_all(pool)
    .await?;
    let map_visit = |rows: &[sqlx::postgres::PgRow]| -> Vec<OverviewVisit> {
        rows.iter()
            .map(|r| OverviewVisit {
                id: r.get("id"),
                kind: r.get("kind"),
                state: r.get("state"),
                starts_at: r.get("starts_at"),
                ends_at: r.get("ends_at"),
                city_name: r.get("city_name"),
                item_refcount: r.get("item_refcount"),
            })
            .collect()
    };
    let overdue = sqlx::query(
        "SELECT t.id,t.kind,t.state,t.assigned_to,t.created_at,lower(si.slot_range) AS visit_starts_at,count(*) OVER() AS total_count FROM staff_tasks t LEFT JOIN visits v ON v.id=t.visit_id LEFT JOIN slot_instances si ON si.id=v.slot_id WHERE t.state IN ('OPEN','IN_PROGRESS') AND ((si.id IS NOT NULL AND upper(si.slot_range) < now()) OR (t.visit_id IS NULL AND t.created_at < now() - interval '24 hours')) ORDER BY visit_starts_at NULLS LAST, t.created_at LIMIT 100",
    )
    .fetch_all(pool)
    .await?;
    let overdue_tasks = overdue
        .iter()
        .map(|r| OverviewTask {
            id: r.get("id"),
            kind: r.get("kind"),
            state: r.get("state"),
            assigned_to: r.get("assigned_to"),
            visit_starts_at: r.get("visit_starts_at"),
            created_at: r.get("created_at"),
        })
        .collect();
    let cleaning = sqlx::query(
        "SELECT c.id,c.cleaner_name,c.state,c.dispatched_at,(SELECT count(*) FROM cleaning_job_items i WHERE i.job_id=c.id) AS items FROM cleaning_jobs c WHERE c.state='OPEN' ORDER BY c.dispatched_at LIMIT 100",
    )
    .fetch_all(pool)
    .await?;
    let cleaning_open = cleaning
        .iter()
        .map(|r| OverviewCleaning {
            id: r.get("id"),
            cleaner_name: r.get("cleaner_name"),
            state: r.get("state"),
            items: r.get("items"),
            dispatched_at: r.get("dispatched_at"),
        })
        .collect();
    let identity = sqlx::query(
        "SELECT count(*) AS pending, min(created_at) AS oldest FROM identity_submissions WHERE status='PENDING_REVIEW'",
    )
    .fetch_one(pool)
    .await?;
    let commitments = sqlx::query(
        "SELECT id,listing_id,end_at FROM listing_commitments WHERE state='ACTIVE' AND end_at <= now() + interval '14 days' ORDER BY end_at LIMIT 100",
    )
    .fetch_all(pool)
    .await?;
    let expiring_commitments = commitments
        .iter()
        .map(|r| OverviewCommitment {
            id: r.get("id"),
            listing_id: r.get("listing_id"),
            end_at: r.get("end_at"),
        })
        .collect();
    let renewals = sqlx::query(
        "SELECT id,commitment_id,state,requested_at,decided_at FROM renewal_requests WHERE state='PENDING' ORDER BY requested_at LIMIT 100",
    )
    .fetch_all(pool)
    .await?;
    let pending_renewals = renewals
        .iter()
        .map(|r| OverviewRenewal {
            id: r.get("id"),
            commitment_id: r.get("commitment_id"),
            state: r.get("state"),
            requested_at: r.get("requested_at"),
            decided_at: r.get("decided_at"),
        })
        .collect();
    let deliveries_total: i64 = deliveries
        .first()
        .map(|r| r.get("total_count"))
        .unwrap_or(0);
    let pickups_total: i64 = pickups.first().map(|r| r.get("total_count")).unwrap_or(0);
    let overdue_tasks_total: i64 = overdue.first().map(|r| r.get("total_count")).unwrap_or(0);
    Ok(OpsOverview {
        generated_at,
        upcoming_deliveries: map_visit(&deliveries),
        upcoming_deliveries_total: deliveries_total,
        pickup_backlog: map_visit(&pickups),
        pickup_backlog_total: pickups_total,
        overdue_tasks,
        overdue_tasks_total,
        cleaning_open,
        identity_pending: identity.get("pending"),
        identity_oldest_pending_at: identity.get("oldest"),
        expiring_commitments,
        pending_renewals,
    })
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct StaffTaskRow {
    pub id: Uuid,
    pub kind: String,
    pub state: String,
    pub order_item_id: Option<Uuid>,
    pub unit_id: Option<Uuid>,
    pub visit_id: Option<Uuid>,
    pub assigned_to: Option<Uuid>,
    pub notes: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

/// Dispatch board: recent tasks, optional state/kind filters.
pub async fn list_staff_tasks(
    pool: &PgPool,
    state: Option<&str>,
    kind: Option<&str>,
) -> Result<Vec<StaffTaskRow>, AdminError> {
    let rows = sqlx::query(
        "SELECT id,kind,state,order_item_id,unit_id,visit_id,assigned_to,notes,created_at FROM staff_tasks WHERE ($1::text IS NULL OR state=$1) AND ($2::text IS NULL OR kind=$2) ORDER BY created_at DESC LIMIT 200",
    )
    .bind(state)
    .bind(kind)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| StaffTaskRow {
            id: r.get("id"),
            kind: r.get("kind"),
            state: r.get("state"),
            order_item_id: r.get("order_item_id"),
            unit_id: r.get("unit_id"),
            visit_id: r.get("visit_id"),
            assigned_to: r.get("assigned_to"),
            notes: r.get("notes"),
            created_at: r.get("created_at"),
        })
        .collect())
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct StaffUser {
    pub id: Uuid,
    pub mobile: String,
    pub display_name: Option<String>,
}

/// Assignable directory: active users holding at least one role binding.
pub async fn list_staff_directory(pool: &PgPool) -> Result<Vec<StaffUser>, AdminError> {
    let rows = sqlx::query(
        "SELECT u.id,u.mobile,u.display_name FROM users u WHERE u.status='ACTIVE' AND EXISTS(SELECT 1 FROM role_bindings rb WHERE rb.user_id=u.id) ORDER BY u.display_name NULLS LAST, u.mobile LIMIT 200",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| StaffUser {
            id: r.get("id"),
            mobile: r.get("mobile"),
            display_name: r.get("display_name"),
        })
        .collect())
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct CleaningJobRow {
    pub id: Uuid,
    pub cleaner_name: String,
    pub state: String,
    pub items: i64,
    pub dispatched_at: Option<chrono::DateTime<chrono::Utc>>,
    pub returned_at: Option<chrono::DateTime<chrono::Utc>>,
}

pub async fn list_cleaning_jobs(pool: &PgPool) -> Result<Vec<CleaningJobRow>, AdminError> {
    let rows = sqlx::query(
        "SELECT c.id,c.cleaner_name,c.state,c.dispatched_at,c.returned_at,(SELECT count(*) FROM cleaning_job_items i WHERE i.job_id=c.id) AS items FROM cleaning_jobs c ORDER BY c.dispatched_at DESC NULLS LAST LIMIT 200",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| CleaningJobRow {
            id: r.get("id"),
            cleaner_name: r.get("cleaner_name"),
            state: r.get("state"),
            items: r.get("items"),
            dispatched_at: r.get("dispatched_at"),
            returned_at: r.get("returned_at"),
        })
        .collect())
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct VisitRow {
    pub id: Uuid,
    pub slot_id: Uuid,
    pub kind: String,
    pub state: String,
    pub item_refcount: i32,
}

/// Slot visits for the dispatch board (scheduled work by slot).
pub async fn list_visits(pool: &PgPool) -> Result<Vec<VisitRow>, AdminError> {
    let rows = sqlx::query(
        "SELECT id,slot_id,kind,state,item_refcount FROM visits ORDER BY slot_id LIMIT 400",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| VisitRow {
            id: r.get("id"),
            slot_id: r.get("slot_id"),
            kind: r.get("kind"),
            state: r.get("state"),
            item_refcount: r.get("item_refcount"),
        })
        .collect())
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct RefundRow {
    pub id: Uuid,
    pub business_ref: String,
    pub payment_id: Uuid,
    pub amount_paise: i64,
    pub reason: String,
    pub state: String,
    pub provider_refund_id: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct PayoutRow {
    pub id: Uuid,
    pub business_ref: String,
    pub owner_id: Uuid,
    pub settlement_id: Option<Uuid>,
    pub amount_paise: i64,
    pub state: String,
    pub provider_payout_id: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct SettlementRow {
    pub id: Uuid,
    pub order_item_id: Uuid,
    pub owner_id: Uuid,
    pub owner_share_paise: i64,
    pub company_share_paise: i64,
    pub deductions_paise: i64,
    pub owner_payable_paise: i64,
    pub state: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
}
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct OrderRow {
    pub id: Uuid,
    pub order_ref: String,
    pub user_id: Uuid,
    pub state: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

pub async fn list_refunds(
    pool: &PgPool,
    state: Option<&str>,
) -> Result<Vec<RefundRow>, AdminError> {
    let rows = sqlx::query(
        "SELECT id,business_ref,payment_id,amount_paise,reason,state,provider_refund_id,created_at FROM refund_requests WHERE ($1::text IS NULL OR state=$1) ORDER BY created_at DESC LIMIT 200",
    )
    .bind(state)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| RefundRow {
            id: r.get("id"),
            business_ref: r.get("business_ref"),
            payment_id: r.get("payment_id"),
            amount_paise: r.get("amount_paise"),
            reason: r.get("reason"),
            state: r.get("state"),
            provider_refund_id: r.get("provider_refund_id"),
            created_at: r.get("created_at"),
        })
        .collect())
}

pub async fn list_payouts(
    pool: &PgPool,
    state: Option<&str>,
) -> Result<Vec<PayoutRow>, AdminError> {
    let rows = sqlx::query(
        "SELECT id,business_ref,owner_id,settlement_id,amount_paise,state,provider_payout_id,created_at FROM payouts WHERE ($1::text IS NULL OR state=$1) ORDER BY created_at DESC LIMIT 200",
    )
    .bind(state)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| PayoutRow {
            id: r.get("id"),
            business_ref: r.get("business_ref"),
            owner_id: r.get("owner_id"),
            settlement_id: r.get("settlement_id"),
            amount_paise: r.get("amount_paise"),
            state: r.get("state"),
            provider_payout_id: r.get("provider_payout_id"),
            created_at: r.get("created_at"),
        })
        .collect())
}

pub async fn list_settlements(
    pool: &PgPool,
    state: Option<&str>,
) -> Result<Vec<SettlementRow>, AdminError> {
    let rows = sqlx::query(
        "SELECT id,order_item_id,owner_id,owner_share_paise,company_share_paise,deductions_paise,owner_payable_paise,state,created_at FROM settlements WHERE ($1::text IS NULL OR state=$1) ORDER BY created_at DESC LIMIT 200",
    )
    .bind(state)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| SettlementRow {
            id: r.get("id"),
            order_item_id: r.get("order_item_id"),
            owner_id: r.get("owner_id"),
            owner_share_paise: r.get("owner_share_paise"),
            company_share_paise: r.get("company_share_paise"),
            deductions_paise: r.get("deductions_paise"),
            owner_payable_paise: r.get("owner_payable_paise"),
            state: r.get("state"),
            created_at: r.get("created_at"),
        })
        .collect())
}

pub async fn list_orders_admin(
    pool: &PgPool,
    state: Option<&str>,
) -> Result<Vec<OrderRow>, AdminError> {
    let rows = sqlx::query(
        "SELECT id,order_ref,user_id,state,created_at FROM orders WHERE ($1::text IS NULL OR state=$1) ORDER BY created_at DESC LIMIT 200",
    )
    .bind(state)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| OrderRow {
            id: r.get("id"),
            order_ref: r.get("order_ref"),
            user_id: r.get("user_id"),
            state: r.get("state"),
            created_at: r.get("created_at"),
        })
        .collect())
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct PartnerApplicationRow {
    pub id: Uuid,
    pub applicant_user_id: Uuid,
    pub kind: String,
    pub boutique_name: Option<String>,
    pub state: String,
    pub revision: i32,
    pub decision_reason: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub decided_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// Compliance queue: partner registration applications.
pub async fn list_partner_applications(
    pool: &PgPool,
    state: Option<&str>,
) -> Result<Vec<PartnerApplicationRow>, AdminError> {
    let rows = sqlx::query(
        "SELECT id,applicant_user_id,type AS kind,boutique_name,state,revision,decision_reason,created_at,decided_at FROM registration_applications WHERE ($1::text IS NULL OR state=$1) ORDER BY created_at LIMIT 200",
    )
    .bind(state)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| PartnerApplicationRow {
            id: r.get("id"),
            applicant_user_id: r.get("applicant_user_id"),
            kind: r.get("kind"),
            boutique_name: r.get("boutique_name"),
            state: r.get("state"),
            revision: r.get("revision"),
            decision_reason: r.get("decision_reason"),
            created_at: r.get("created_at"),
            decided_at: r.get("decided_at"),
        })
        .collect())
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct IdentitySubmissionRow {
    pub id: Uuid,
    pub user_id: Uuid,
    pub purpose: String,
    pub revision: i32,
    pub media_id: Option<Uuid>,
    pub status: String,
    pub trigger_order_id: Option<Uuid>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

/// Identity-review queue (media viewed via authenticated viewer only — C3).
pub async fn list_identity_submissions(
    pool: &PgPool,
    status: Option<&str>,
) -> Result<Vec<IdentitySubmissionRow>, AdminError> {
    let rows = sqlx::query(
        "SELECT id,user_id,purpose,revision,media_id,status,trigger_order_id,created_at FROM identity_submissions WHERE ($1::text IS NULL OR status=$1) ORDER BY created_at LIMIT 200",
    )
    .bind(status)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| IdentitySubmissionRow {
            id: r.get("id"),
            user_id: r.get("user_id"),
            purpose: r.get("purpose"),
            revision: r.get("revision"),
            media_id: r.get("media_id"),
            status: r.get("status"),
            trigger_order_id: r.get("trigger_order_id"),
            created_at: r.get("created_at"),
        })
        .collect())
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct ListingApplicationRow {
    pub id: Uuid,
    pub partner_profile_id: Uuid,
    pub category_id: Uuid,
    pub submitted_by: Uuid,
    pub state: String,
    pub revision: i32,
    pub evidence_count: i64,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct ValuationReportRow {
    pub id: Uuid,
    pub application_id: Uuid,
    pub version: i32,
    pub valuation_paise: i64,
    pub condition_report_id: Option<Uuid>,
    pub created_by: Uuid,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct ListingApplicationDetail {
    pub id: Uuid,
    pub partner_profile_id: Uuid,
    pub partner_display_name: String,
    pub partner_type: String,
    pub category_id: Uuid,
    pub category_name: String,
    pub submitted_by: Uuid,
    pub state: String,
    pub revision: i32,
    pub evidence: serde_json::Value,
    pub valuations: Vec<ValuationReportRow>,
    pub offers: Vec<OfferRow>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

/// Catalog/publication queue: one application with evidence, valuations and
/// issued offers — the decision context for the detail drawer.
pub async fn get_listing_application(
    pool: &PgPool,
    app: Uuid,
) -> Result<Option<ListingApplicationDetail>, AdminError> {
    let row = sqlx::query(
        "SELECT a.id,a.partner_profile_id,a.category_id,a.submitted_by,a.state,a.revision,a.evidence,a.created_at,c.name AS category_name,p.display_name,p.type AS partner_type FROM listing_applications a JOIN categories c ON c.id=a.category_id JOIN partner_profiles p ON p.id=a.partner_profile_id WHERE a.id=$1",
    )
    .bind(app)
    .fetch_optional(pool)
    .await?;
    let Some(r) = row else { return Ok(None) };
    let valuations = sqlx::query(
        "SELECT id,application_id,version,valuation_paise,condition_report_id,created_by,created_at FROM valuation_reports WHERE application_id=$1 ORDER BY version DESC",
    )
    .bind(app)
    .fetch_all(pool)
    .await?
    .iter()
    .map(|v| ValuationReportRow {
        id: v.get("id"),
        application_id: v.get("application_id"),
        version: v.get("version"),
        valuation_paise: v.get("valuation_paise"),
        condition_report_id: v.get("condition_report_id"),
        created_by: v.get("created_by"),
        created_at: v.get("created_at"),
    })
    .collect();
    let offers = sqlx::query(
        "SELECT id,application_id,version,rent_paise,deposit_paise,owner_share_bps,daily_late_paise,min_commitment_days,expires_at,state,created_at FROM offers WHERE application_id=$1 ORDER BY version DESC",
    )
    .bind(app)
    .fetch_all(pool)
    .await?
    .iter()
    .map(|o| OfferRow {
        id: o.get("id"),
        application_id: o.get("application_id"),
        version: o.get("version"),
        rent_paise: o.get("rent_paise"),
        deposit_paise: o.get("deposit_paise"),
        owner_share_bps: o.get("owner_share_bps"),
        daily_late_paise: o.get("daily_late_paise"),
        min_commitment_days: o.get("min_commitment_days"),
        expires_at: o.get("expires_at"),
        state: o.get("state"),
        created_at: o.get("created_at"),
    })
    .collect();
    Ok(Some(ListingApplicationDetail {
        id: r.get("id"),
        partner_profile_id: r.get("partner_profile_id"),
        partner_display_name: r.get("display_name"),
        partner_type: r.get("partner_type"),
        category_id: r.get("category_id"),
        category_name: r.get("category_name"),
        submitted_by: r.get("submitted_by"),
        state: r.get("state"),
        revision: r.get("revision"),
        evidence: r.get("evidence"),
        valuations,
        offers,
        created_at: r.get("created_at"),
    }))
}

/// Valuation desk: listing applications across the pipeline.
pub async fn list_listing_applications(
    pool: &PgPool,
    state: Option<&str>,
) -> Result<Vec<ListingApplicationRow>, AdminError> {
    let rows = sqlx::query(
        "SELECT id,partner_profile_id,category_id,submitted_by,state,revision,jsonb_array_length(evidence) AS evidence_count,created_at FROM listing_applications WHERE ($1::text IS NULL OR state=$1) ORDER BY created_at LIMIT 200",
    )
    .bind(state)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| ListingApplicationRow {
            id: r.get("id"),
            partner_profile_id: r.get("partner_profile_id"),
            category_id: r.get("category_id"),
            submitted_by: r.get("submitted_by"),
            state: r.get("state"),
            revision: r.get("revision"),
            evidence_count: r.get("evidence_count"),
            created_at: r.get("created_at"),
        })
        .collect())
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct OfferRow {
    pub id: Uuid,
    pub application_id: Uuid,
    pub version: i32,
    pub rent_paise: i64,
    pub deposit_paise: i64,
    pub owner_share_bps: i32,
    pub daily_late_paise: i64,
    pub min_commitment_days: i32,
    pub expires_at: chrono::DateTime<chrono::Utc>,
    pub state: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

/// Valuation desk: offers issued against applications.
pub async fn list_offers_admin(
    pool: &PgPool,
    state: Option<&str>,
) -> Result<Vec<OfferRow>, AdminError> {
    let rows = sqlx::query(
        "SELECT id,application_id,version,rent_paise,deposit_paise,owner_share_bps,daily_late_paise,min_commitment_days,expires_at,state,created_at FROM offers WHERE ($1::text IS NULL OR state=$1) ORDER BY created_at DESC LIMIT 200",
    )
    .bind(state)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| OfferRow {
            id: r.get("id"),
            application_id: r.get("application_id"),
            version: r.get("version"),
            rent_paise: r.get("rent_paise"),
            deposit_paise: r.get("deposit_paise"),
            owner_share_bps: r.get("owner_share_bps"),
            daily_late_paise: r.get("daily_late_paise"),
            min_commitment_days: r.get("min_commitment_days"),
            expires_at: r.get("expires_at"),
            state: r.get("state"),
            created_at: r.get("created_at"),
        })
        .collect())
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct ListingRow {
    pub id: Uuid,
    pub application_id: Uuid,
    pub partner_profile_id: Uuid,
    pub category_id: Uuid,
    pub publication_state: String,
    pub rent_paise: Option<i64>,
    pub deposit_paise: Option<i64>,
    pub owner_share_bps: Option<i32>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

/// Catalog module: published listings with latest terms.
pub async fn list_listings_admin(
    pool: &PgPool,
    state: Option<&str>,
) -> Result<Vec<ListingRow>, AdminError> {
    let rows = sqlx::query(
        "SELECT l.id,l.application_id,l.partner_profile_id,l.category_id,l.publication_state,l.created_at,t.rent_paise,t.deposit_paise,t.owner_share_bps FROM listings l LEFT JOIN LATERAL (SELECT rent_paise,deposit_paise,owner_share_bps FROM listing_terms WHERE listing_id=l.id ORDER BY revision DESC LIMIT 1) t ON true WHERE ($1::text IS NULL OR l.publication_state=$1) ORDER BY l.created_at DESC LIMIT 200",
    )
    .bind(state)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| ListingRow {
            id: r.get("id"),
            application_id: r.get("application_id"),
            partner_profile_id: r.get("partner_profile_id"),
            category_id: r.get("category_id"),
            publication_state: r.get("publication_state"),
            rent_paise: r.get("rent_paise"),
            deposit_paise: r.get("deposit_paise"),
            owner_share_bps: r.get("owner_share_bps"),
            created_at: r.get("created_at"),
        })
        .collect())
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct UnitRow {
    pub id: Uuid,
    pub variant_id: Uuid,
    pub serial: String,
    pub custody: String,
    pub readiness: String,
    pub condition_revision: i32,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

/// Catalog module: physical garment units.
pub async fn list_units_admin(
    pool: &PgPool,
    readiness: Option<&str>,
) -> Result<Vec<UnitRow>, AdminError> {
    let rows = sqlx::query(
        "SELECT id,variant_id,serial,custody,readiness,condition_revision,created_at FROM garment_units WHERE ($1::text IS NULL OR readiness=$1) ORDER BY serial LIMIT 500",
    )
    .bind(readiness)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| UnitRow {
            id: r.get("id"),
            variant_id: r.get("variant_id"),
            serial: r.get("serial"),
            custody: r.get("custody"),
            readiness: r.get("readiness"),
            condition_revision: r.get("condition_revision"),
            created_at: r.get("created_at"),
        })
        .collect())
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct CityRow {
    pub id: Uuid,
    pub name: String,
    pub timezone: String,
    pub active: bool,
}

pub async fn list_cities_admin(pool: &PgPool) -> Result<Vec<CityRow>, AdminError> {
    let rows = sqlx::query("SELECT id,name,timezone,active FROM cities ORDER BY name")
        .fetch_all(pool)
        .await?;
    Ok(rows
        .iter()
        .map(|r| CityRow {
            id: r.get("id"),
            name: r.get("name"),
            timezone: r.get("timezone"),
            active: r.get("active"),
        })
        .collect())
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct PincodeRow {
    pub id: Uuid,
    pub city_id: Uuid,
    pub city_name: String,
    pub pincode: String,
    pub active: bool,
}

pub async fn list_pincodes(pool: &PgPool) -> Result<Vec<PincodeRow>, AdminError> {
    let rows = sqlx::query(
        "SELECT p.id,p.city_id,c.name AS city_name,p.pincode,p.active FROM serviceable_pincodes p JOIN cities c ON c.id=p.city_id ORDER BY c.name,p.pincode LIMIT 1000",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| PincodeRow {
            id: r.get("id"),
            city_id: r.get("city_id"),
            city_name: r.get("city_name"),
            pincode: r.get("pincode"),
            active: r.get("active"),
        })
        .collect())
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct SlotTemplateRow {
    pub id: Uuid,
    pub city_id: Uuid,
    pub city_name: String,
    pub kind: String,
    pub start_time: String,
    pub end_time: String,
    pub active: bool,
}

pub async fn list_slot_templates(pool: &PgPool) -> Result<Vec<SlotTemplateRow>, AdminError> {
    let rows = sqlx::query(
        "SELECT t.id,t.city_id,c.name AS city_name,t.kind,t.start_time::text AS start_time,t.end_time::text AS end_time,t.active FROM slot_templates t JOIN cities c ON c.id=t.city_id ORDER BY c.name,t.kind,t.start_time LIMIT 200",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| SlotTemplateRow {
            id: r.get("id"),
            city_id: r.get("city_id"),
            city_name: r.get("city_name"),
            kind: r.get("kind"),
            start_time: r.get("start_time"),
            end_time: r.get("end_time"),
            active: r.get("active"),
        })
        .collect())
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct SlotInstanceRow {
    pub id: Uuid,
    pub city_id: Uuid,
    pub city_name: String,
    pub kind: String,
    pub start_at: chrono::DateTime<chrono::Utc>,
    pub end_at: chrono::DateTime<chrono::Utc>,
    pub capacity: i32,
    pub reserved_count: i32,
    pub confirmed_count: i32,
}

/// Capacity view: upcoming slot instances.
pub async fn list_slot_instances(pool: &PgPool) -> Result<Vec<SlotInstanceRow>, AdminError> {
    let rows = sqlx::query(
        "SELECT s.id,s.city_id,c.name AS city_name,s.kind,lower(s.slot_range) AS start_at,upper(s.slot_range) AS end_at,s.capacity,s.reserved_count,s.confirmed_count FROM slot_instances s JOIN cities c ON c.id=s.city_id WHERE upper(s.slot_range) > now() ORDER BY lower(s.slot_range) LIMIT 500",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| SlotInstanceRow {
            id: r.get("id"),
            city_id: r.get("city_id"),
            city_name: r.get("city_name"),
            kind: r.get("kind"),
            start_at: r.get("start_at"),
            end_at: r.get("end_at"),
            capacity: r.get("capacity"),
            reserved_count: r.get("reserved_count"),
            confirmed_count: r.get("confirmed_count"),
        })
        .collect())
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct InspectionRow {
    pub id: Uuid,
    pub order_item_id: Uuid,
    pub inspector_id: Uuid,
    pub outcome: String,
    pub deduction_paise: i64,
    pub deduction_count: i64,
    pub evidence_count: i64,
    pub notes: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

/// Assessment module: recorded inspections with deduction rollups.
pub async fn list_inspections(
    pool: &PgPool,
    outcome: Option<&str>,
) -> Result<Vec<InspectionRow>, AdminError> {
    let rows = sqlx::query(
        "SELECT i.id,i.order_item_id,i.inspector_id,i.outcome,i.notes,i.created_at,jsonb_array_length(i.evidence) AS evidence_count,COALESCE(d.total,0) AS deduction_paise,COALESCE(d.cnt,0) AS deduction_count FROM inspections i LEFT JOIN LATERAL (SELECT sum(paise) AS total,count(*) AS cnt FROM deductions WHERE inspection_id=i.id) d ON true WHERE ($1::text IS NULL OR i.outcome=$1) ORDER BY i.created_at DESC LIMIT 200",
    )
    .bind(outcome)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| InspectionRow {
            id: r.get("id"),
            order_item_id: r.get("order_item_id"),
            inspector_id: r.get("inspector_id"),
            outcome: r.get("outcome"),
            deduction_paise: r.get("deduction_paise"),
            deduction_count: r.get("deduction_count"),
            evidence_count: r.get("evidence_count"),
            notes: r.get("notes"),
            created_at: r.get("created_at"),
        })
        .collect())
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct AgreementVersionRow {
    pub id: Uuid,
    pub kind: String,
    pub version: String,
    pub effective_at: chrono::DateTime<chrono::Utc>,
}

/// Agreements module: immutable accepted-terms versions.
pub async fn list_agreement_versions(
    pool: &PgPool,
) -> Result<Vec<AgreementVersionRow>, AdminError> {
    let rows = sqlx::query(
        "SELECT id,kind,version,effective_at FROM agreement_versions ORDER BY kind,effective_at DESC LIMIT 100",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| AgreementVersionRow {
            id: r.get("id"),
            kind: r.get("kind"),
            version: r.get("version"),
            effective_at: r.get("effective_at"),
        })
        .collect())
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct PolicyVersionRow {
    pub id: Uuid,
    pub policy_key: String,
    pub revision: i32,
    pub scope: String,
    pub effective_at: chrono::DateTime<chrono::Utc>,
    pub provisional: bool,
}

/// Agreements/rules module: policy version history incl. provisional flags.
pub async fn list_policy_versions(pool: &PgPool) -> Result<Vec<PolicyVersionRow>, AdminError> {
    let rows = sqlx::query(
        "SELECT id,policy_key,revision,scope,effective_at,provisional FROM policy_versions ORDER BY policy_key,revision DESC LIMIT 200",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| PolicyVersionRow {
            id: r.get("id"),
            policy_key: r.get("policy_key"),
            revision: r.get("revision"),
            scope: r.get("scope"),
            effective_at: r.get("effective_at"),
            provisional: r.get("provisional"),
        })
        .collect())
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct RenewalRow {
    pub id: Uuid,
    pub commitment_id: Uuid,
    pub actor_user_id: Uuid,
    pub state: String,
    pub requested_at: chrono::DateTime<chrono::Utc>,
    pub decided_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// Renewals module: commitment renewal requests.
pub async fn list_renewals(
    pool: &PgPool,
    state: Option<&str>,
) -> Result<Vec<RenewalRow>, AdminError> {
    let rows = sqlx::query(
        "SELECT id,commitment_id,actor_user_id,state,requested_at,decided_at FROM renewal_requests WHERE ($1::text IS NULL OR state=$1) ORDER BY requested_at DESC LIMIT 200",
    )
    .bind(state)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| RenewalRow {
            id: r.get("id"),
            commitment_id: r.get("commitment_id"),
            actor_user_id: r.get("actor_user_id"),
            state: r.get("state"),
            requested_at: r.get("requested_at"),
            decided_at: r.get("decided_at"),
        })
        .collect())
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct TryonSessionRow {
    pub id: Uuid,
    pub user_id: Uuid,
    pub listing_id: Option<Uuid>,
    pub state: String,
    pub retention_until: chrono::DateTime<chrono::Utc>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

/// Try-on module: session queue — media ids withheld from the list (C3).
pub async fn list_tryon_sessions(
    pool: &PgPool,
    state: Option<&str>,
) -> Result<Vec<TryonSessionRow>, AdminError> {
    let rows = sqlx::query(
        "SELECT id,user_id,listing_id,state,retention_until,created_at FROM tryon_sessions WHERE ($1::text IS NULL OR state=$1) ORDER BY created_at DESC LIMIT 200",
    )
    .bind(state)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| TryonSessionRow {
            id: r.get("id"),
            user_id: r.get("user_id"),
            listing_id: r.get("listing_id"),
            state: r.get("state"),
            retention_until: r.get("retention_until"),
            created_at: r.get("created_at"),
        })
        .collect())
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct NotificationRow {
    pub id: Uuid,
    pub user_id: Uuid,
    pub channel: String,
    pub template_key: String,
    pub state: String,
    pub attempts: i32,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

/// Messaging module: outbound notification queue.
pub async fn list_notifications(
    pool: &PgPool,
    state: Option<&str>,
) -> Result<Vec<NotificationRow>, AdminError> {
    let rows = sqlx::query(
        "SELECT id,user_id,channel,template_key,state,attempts,created_at FROM notification_queue WHERE ($1::text IS NULL OR state=$1) ORDER BY created_at DESC LIMIT 200",
    )
    .bind(state)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| NotificationRow {
            id: r.get("id"),
            user_id: r.get("user_id"),
            channel: r.get("channel"),
            template_key: r.get("template_key"),
            state: r.get("state"),
            attempts: r.get("attempts"),
            created_at: r.get("created_at"),
        })
        .collect())
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct NotificationTemplateRow {
    pub id: Uuid,
    pub key: String,
    pub channel: String,
    pub active: bool,
}

/// Messaging module: template registry (bodies contain no PII to expose).
pub async fn list_notification_templates(
    pool: &PgPool,
) -> Result<Vec<NotificationTemplateRow>, AdminError> {
    let rows = sqlx::query(
        "SELECT id,key,channel,active FROM notification_templates ORDER BY key LIMIT 200",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| NotificationTemplateRow {
            id: r.get("id"),
            key: r.get("key"),
            channel: r.get("channel"),
            active: r.get("active"),
        })
        .collect())
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct CategoryRow {
    pub id: Uuid,
    pub parent_id: Option<Uuid>,
    pub name: String,
    pub measurement_rules: serde_json::Value,
}
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct DesignRow {
    pub id: Uuid,
    pub category_id: Uuid,
    pub category_name: String,
    pub name: String,
}
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct VariantRow {
    pub id: Uuid,
    pub listing_id: Uuid,
    pub size_label: String,
    pub measurements: serde_json::Value,
}

/// Content module: taxonomy management.
pub async fn list_categories(pool: &PgPool) -> Result<Vec<CategoryRow>, AdminError> {
    let rows = sqlx::query(
        "SELECT id,parent_id,name,measurement_rules FROM categories ORDER BY name LIMIT 500",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| CategoryRow {
            id: r.get("id"),
            parent_id: r.get("parent_id"),
            name: r.get("name"),
            measurement_rules: r.get("measurement_rules"),
        })
        .collect())
}

pub async fn list_designs(pool: &PgPool) -> Result<Vec<DesignRow>, AdminError> {
    let rows = sqlx::query(
        "SELECT d.id,d.category_id,c.name AS category_name,d.name FROM designs d JOIN categories c ON c.id=d.category_id ORDER BY c.name,d.name LIMIT 500",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| DesignRow {
            id: r.get("id"),
            category_id: r.get("category_id"),
            category_name: r.get("category_name"),
            name: r.get("name"),
        })
        .collect())
}

/// Content module: listing size variants.
pub async fn list_variants(pool: &PgPool) -> Result<Vec<VariantRow>, AdminError> {
    let rows = sqlx::query("SELECT id,listing_id,size_label,measurements FROM variants ORDER BY listing_id,size_label LIMIT 500")
        .fetch_all(pool)
        .await?;
    Ok(rows
        .iter()
        .map(|r| VariantRow {
            id: r.get("id"),
            listing_id: r.get("listing_id"),
            size_label: r.get("size_label"),
            measurements: r.get("measurements"),
        })
        .collect())
}

#[derive(Debug, serde::Serialize, serde::Deserialize, utoipa::ToSchema)]
pub struct AdminUserBinding {
    pub id: Uuid,
    pub role_key: String,
    pub city_id: Option<Uuid>,
    pub city_name: Option<String>,
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct AdminUserRow {
    pub id: Uuid,
    pub mobile: String,
    pub display_name: Option<String>,
    pub status: String,
    pub is_admin: bool,
    pub login_id: Option<String>,
    pub password_must_change: bool,
    pub roles: Vec<String>,
    pub bindings: Vec<AdminUserBinding>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

/// Security module: staff users — password_hash never leaves the DB.
/// Bindings ride along in one lateral aggregate to avoid an N+1 in the UI.
pub async fn list_admin_users(pool: &PgPool) -> Result<Vec<AdminUserRow>, AdminError> {
    let rows = sqlx::query(
        "SELECT u.id,u.mobile,u.display_name,u.status,u.is_admin,u.login_id,u.password_must_change,u.created_at,COALESCE(roles.keys,'{}') AS roles,COALESCE(b.bindings,'[]'::jsonb) AS bindings FROM users u LEFT JOIN LATERAL (SELECT array_agg(role_key) AS keys FROM role_bindings WHERE user_id=u.id) roles ON true LEFT JOIN LATERAL (SELECT jsonb_agg(jsonb_build_object('id',rb.id,'role_key',rb.role_key,'city_id',rb.city_id,'city_name',c.name) ORDER BY rb.created_at) AS bindings FROM role_bindings rb LEFT JOIN cities c ON c.id=rb.city_id WHERE rb.user_id=u.id) b ON true WHERE u.is_admin OR u.login_id IS NOT NULL OR COALESCE(array_length(roles.keys,1),0)>0 ORDER BY u.created_at LIMIT 500",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| AdminUserRow {
            id: r.get("id"),
            mobile: r.get("mobile"),
            display_name: r.get("display_name"),
            status: r.get("status"),
            is_admin: r.get("is_admin"),
            login_id: r.get("login_id"),
            password_must_change: r.get("password_must_change"),
            roles: r.get::<Vec<String>, _>("roles"),
            bindings: serde_json::from_value::<Vec<AdminUserBinding>>(r.get("bindings"))
                .unwrap_or_default(),
            created_at: r.get("created_at"),
        })
        .collect())
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct RoleBindingRow {
    pub id: Uuid,
    pub user_id: Uuid,
    pub user_label: String,
    pub role_key: String,
    pub city_name: Option<String>,
    pub boutique_id: Option<Uuid>,
    pub granted_by: Option<Uuid>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

/// Security module: grants with city/boutique scope — C-1 contract evidence.
pub async fn list_role_bindings(pool: &PgPool) -> Result<Vec<RoleBindingRow>, AdminError> {
    let rows = sqlx::query(
        "SELECT b.id,b.user_id,COALESCE(u.display_name,u.mobile) AS user_label,b.role_key,c.name AS city_name,b.boutique_id,b.granted_by,b.created_at FROM role_bindings b JOIN users u ON u.id=b.user_id LEFT JOIN cities c ON c.id=b.city_id ORDER BY b.created_at DESC LIMIT 500",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| RoleBindingRow {
            id: r.get("id"),
            user_id: r.get("user_id"),
            user_label: r.get("user_label"),
            role_key: r.get("role_key"),
            city_name: r.get("city_name"),
            boutique_id: r.get("boutique_id"),
            granted_by: r.get("granted_by"),
            created_at: r.get("created_at"),
        })
        .collect())
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct RoleRow {
    pub key: String,
    pub description: String,
    pub permission_count: i64,
    pub member_count: i64,
    pub permission_keys: Vec<String>,
}

/// Security module: role catalog with permission/member counts.
pub async fn list_roles(pool: &PgPool) -> Result<Vec<RoleRow>, AdminError> {
    let rows = sqlx::query(
        "SELECT r.key,r.description,(SELECT count(*) FROM role_permissions WHERE role_key=r.key) AS permission_count,(SELECT count(*) FROM role_bindings WHERE role_key=r.key) AS member_count,(SELECT coalesce(array_agg(permission_key ORDER BY permission_key),'{}'::text[]) FROM role_permissions WHERE role_key=r.key) AS permission_keys FROM roles r ORDER BY r.key",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| RoleRow {
            key: r.get("key"),
            description: r.get("description"),
            permission_count: r.get("permission_count"),
            member_count: r.get("member_count"),
            permission_keys: r.get("permission_keys"),
        })
        .collect())
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct AuditEventRow {
    pub id: Uuid,
    pub actor_id: Option<Uuid>,
    pub event_type: String,
    pub aggregate_id: Option<Uuid>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

/// Security module: append-only audit trail — payload withheld (may carry sensitive fields).
pub async fn list_audit_events(
    pool: &PgPool,
    event_type: Option<&str>,
) -> Result<Vec<AuditEventRow>, AdminError> {
    let rows = sqlx::query(
        "SELECT id,actor_id,event_type,aggregate_id,created_at FROM audit_events WHERE ($1::text IS NULL OR event_type=$1) ORDER BY created_at DESC LIMIT 500",
    )
    .bind(event_type)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| AuditEventRow {
            id: r.get("id"),
            actor_id: r.get("actor_id"),
            event_type: r.get("event_type"),
            aggregate_id: r.get("aggregate_id"),
            created_at: r.get("created_at"),
        })
        .collect())
}

/// Inventory: create a size variant under a listing.
pub async fn create_variant(
    pool: &PgPool,
    listing: Uuid,
    size_label: &str,
    measurements: serde_json::Value,
    actor: Uuid,
) -> Result<Uuid, AdminError> {
    let listed: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM listings WHERE id=$1)")
        .bind(listing)
        .fetch_one(pool)
        .await?;
    if !listed {
        return Err(AdminError::NotFound);
    }
    let id: Uuid = match sqlx::query_scalar(
        "INSERT INTO variants (listing_id,size_label,measurements) VALUES ($1,$2,$3) RETURNING id",
    )
    .bind(listing)
    .bind(size_label)
    .bind(&measurements)
    .fetch_one(pool)
    .await
    {
        Ok(id) => id,
        Err(e)
            if e.as_database_error()
                .is_some_and(|d| d.is_unique_violation()) =>
        {
            return Err(AdminError::InvalidState);
        }
        Err(e) => return Err(e.into()),
    };
    sqlx::query("INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,'catalog.variant.create',$2,$3)")
        .bind(actor)
        .bind(id)
        .bind(serde_json::json!({"listing_id":listing,"size_label":size_label}))
        .execute(pool)
        .await?;
    Ok(id)
}

/// Inventory: admit a physical garment unit under a variant.
pub async fn create_unit(
    pool: &PgPool,
    variant: Uuid,
    serial: &str,
    actor: Uuid,
) -> Result<Uuid, AdminError> {
    let listed: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM variants WHERE id=$1)")
        .bind(variant)
        .fetch_one(pool)
        .await?;
    if !listed {
        return Err(AdminError::NotFound);
    }
    let id: Uuid = match sqlx::query_scalar(
        "INSERT INTO garment_units (variant_id,serial) VALUES ($1,$2) RETURNING id",
    )
    .bind(variant)
    .bind(serial)
    .fetch_one(pool)
    .await
    {
        Ok(id) => id,
        Err(e)
            if e.as_database_error()
                .is_some_and(|d| d.is_unique_violation()) =>
        {
            return Err(AdminError::InvalidState);
        }
        Err(e) => return Err(e.into()),
    };
    sqlx::query("INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,'catalog.unit.create',$2,$3)")
        .bind(actor)
        .bind(id)
        .bind(serde_json::json!({"variant_id":variant,"serial":serial}))
        .execute(pool)
        .await?;
    Ok(id)
}

const UNIT_READINESS: &[&str] = &[
    "AWAITING_COLLECTION",
    "CLEANING",
    "READY",
    "IN_USE",
    "INSPECTION",
    "REPAIR",
    "RETIRED",
];
const UNIT_CUSTODY: &[&str] = &[
    "OWNER",
    "COMPANY",
    "CLEANER",
    "STAFF_IN_TRANSIT",
    "CUSTOMER",
];

/// Inventory: admin readiness/custody override — allowlisted values only.
pub async fn update_unit(
    pool: &PgPool,
    unit: Uuid,
    readiness: Option<&str>,
    custody: Option<&str>,
    actor: Uuid,
) -> Result<(), AdminError> {
    if let Some(r) = readiness
        && !UNIT_READINESS.contains(&r)
    {
        return Err(AdminError::InvalidState);
    }
    if let Some(c) = custody
        && !UNIT_CUSTODY.contains(&c)
    {
        return Err(AdminError::InvalidState);
    }
    let changed = sqlx::query(
        "UPDATE garment_units SET readiness=COALESCE($2,readiness),custody=COALESCE($3,custody) WHERE id=$1",
    )
    .bind(unit)
    .bind(readiness)
    .bind(custody)
    .execute(pool)
    .await?
    .rows_affected();
    if changed == 0 {
        return Err(AdminError::NotFound);
    }
    sqlx::query("INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,'catalog.unit.override',$2,$3)")
        .bind(actor)
        .bind(unit)
        .bind(serde_json::json!({"readiness":readiness,"custody":custody}))
        .execute(pool)
        .await?;
    Ok(())
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct UnitOccupancyRow {
    pub kind: String,
    pub state: String,
    pub occupied_range: String,
    pub holder_type: String,
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct UnitDetail {
    pub id: Uuid,
    pub variant_id: Uuid,
    pub listing_id: Uuid,
    pub serial: String,
    pub custody: String,
    pub readiness: String,
    pub condition_revision: i32,
    pub occupancy: Vec<UnitOccupancyRow>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

/// Inventory: one unit with its variant/listing and active occupancy.
pub async fn get_unit_detail(pool: &PgPool, unit: Uuid) -> Result<Option<UnitDetail>, AdminError> {
    let row = sqlx::query(
        "SELECT u.id,u.variant_id,u.serial,u.custody,u.readiness,u.condition_revision,u.created_at,v.listing_id FROM garment_units u JOIN variants v ON v.id=u.variant_id WHERE u.id=$1",
    )
    .bind(unit)
    .fetch_optional(pool)
    .await?;
    let Some(r) = row else { return Ok(None) };
    let occupancy = sqlx::query(
        "SELECT kind,state,occupied_range::text AS occupied_range,holder_type FROM unit_occupancy WHERE unit_id=$1 AND state IN ('HELD','CONFIRMED','ACTIVE_BLOCK') ORDER BY lower(occupied_range)",
    )
    .bind(unit)
    .fetch_all(pool)
    .await?
    .iter()
    .map(|o| UnitOccupancyRow {
        kind: o.get("kind"),
        state: o.get("state"),
        occupied_range: o.get("occupied_range"),
        holder_type: o.get("holder_type"),
    })
    .collect();
    Ok(Some(UnitDetail {
        id: r.get("id"),
        variant_id: r.get("variant_id"),
        listing_id: r.get("listing_id"),
        serial: r.get("serial"),
        custody: r.get("custody"),
        readiness: r.get("readiness"),
        condition_revision: r.get("condition_revision"),
        occupancy,
        created_at: r.get("created_at"),
    }))
}

/// Catalog: listing publication-state transition — PAUSE/RESUME/SUSPEND
/// only; EXPIRED_DELISTED is owned by the commitment-expiry worker.
pub async fn set_listing_state(
    pool: &PgPool,
    listing: Uuid,
    action: &str,
    actor: Uuid,
) -> Result<String, AdminError> {
    // PUBLISH: company-owned DRAFT -> ACTIVE only. Partner listings reach
    // ACTIVE through the offer-acceptance flow, never via this action.
    if action == "PUBLISH" {
        let changed: String = sqlx::query_scalar(
            "UPDATE listings SET publication_state='ACTIVE' WHERE id=$1 AND ownership='COMPANY' AND publication_state='DRAFT' RETURNING publication_state",
        )
        .bind(listing)
        .fetch_optional(pool)
        .await?
        .unwrap_or_default();
        if changed.is_empty() {
            return Err(AdminError::InvalidState);
        }
        sqlx::query("INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,'catalog.listing_state',$2,$3)")
            .bind(actor)
            .bind(listing)
            .bind(serde_json::json!({"action":"PUBLISH","state":changed}))
            .execute(pool)
            .await?;
        return Ok(changed);
    }
    let target = match action {
        "PAUSE" => ("ACTIVE", "PAUSED"),
        "RESUME" => ("PAUSED", "ACTIVE"),
        "SUSPEND" => ("", "SUSPENDED"),
        _ => return Err(AdminError::InvalidState),
    };
    let changed: String = if target.0.is_empty() {
        sqlx::query_scalar(
            "UPDATE listings SET publication_state=$2 WHERE id=$1 AND publication_state<>'EXPIRED_DELISTED' RETURNING publication_state",
        )
        .bind(listing)
        .bind(target.1)
        .fetch_optional(pool)
        .await?
        .unwrap_or_default()
    } else {
        sqlx::query_scalar(
            "UPDATE listings SET publication_state=$2 WHERE id=$1 AND publication_state=$3 RETURNING publication_state",
        )
        .bind(listing)
        .bind(target.1)
        .bind(target.0)
        .fetch_optional(pool)
        .await?
        .unwrap_or_default()
    };
    if changed.is_empty() {
        return Err(AdminError::InvalidState);
    }
    sqlx::query("INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,'catalog.listing_state',$2,$3)")
        .bind(actor)
        .bind(listing)
        .bind(serde_json::json!({"action":action,"state":changed}))
        .execute(pool)
        .await?;
    Ok(changed)
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct ListingDetail {
    pub id: Uuid,
    pub application_id: Uuid,
    pub partner_profile_id: Uuid,
    pub partner_display_name: String,
    pub category_name: String,
    pub publication_state: String,
    pub rent_paise: Option<i64>,
    pub deposit_paise: Option<i64>,
    pub owner_share_bps: Option<i32>,
    pub commitment_end: Option<chrono::DateTime<chrono::Utc>>,
    pub variant_count: i64,
    pub unit_count: i64,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

/// Catalog: one listing with terms, commitment window and inventory rollup.
pub async fn get_listing_detail(
    pool: &PgPool,
    listing: Uuid,
) -> Result<Option<ListingDetail>, AdminError> {
    let row = sqlx::query(
        "SELECT l.id,l.application_id,l.partner_profile_id,l.publication_state,l.created_at,p.display_name,c.name AS category_name,t.rent_paise,t.deposit_paise,t.owner_share_bps,(SELECT max(lc.end_at) FROM listing_commitments lc WHERE lc.listing_id=l.id AND lc.state='ACTIVE') AS commitment_end,(SELECT count(*) FROM variants v WHERE v.listing_id=l.id) AS variant_count,(SELECT count(*) FROM garment_units u JOIN variants v ON v.id=u.variant_id WHERE v.listing_id=l.id) AS unit_count FROM listings l JOIN partner_profiles p ON p.id=l.partner_profile_id JOIN categories c ON c.id=l.category_id LEFT JOIN LATERAL (SELECT rent_paise,deposit_paise,owner_share_bps FROM listing_terms WHERE listing_id=l.id ORDER BY revision DESC LIMIT 1) t ON true WHERE l.id=$1",
    )
    .bind(listing)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|r| ListingDetail {
        id: r.get("id"),
        application_id: r.get("application_id"),
        partner_profile_id: r.get("partner_profile_id"),
        partner_display_name: r.get("display_name"),
        category_name: r.get("category_name"),
        publication_state: r.get("publication_state"),
        rent_paise: r.get("rent_paise"),
        deposit_paise: r.get("deposit_paise"),
        owner_share_bps: r.get("owner_share_bps"),
        commitment_end: r.get("commitment_end"),
        variant_count: r.get("variant_count"),
        unit_count: r.get("unit_count"),
        created_at: r.get("created_at"),
    }))
}

/// Taxonomy: create a category — rejects a self-parent and missing parent.
pub async fn create_category(
    pool: &PgPool,
    name: &str,
    parent: Option<Uuid>,
    measurement_rules: serde_json::Value,
    actor: Uuid,
) -> Result<Uuid, AdminError> {
    if let Some(p) = parent {
        let ok: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM categories WHERE id=$1)")
            .bind(p)
            .fetch_one(pool)
            .await?;
        if !ok {
            return Err(AdminError::NotFound);
        }
    }
    let id: Uuid = match sqlx::query_scalar(
        "INSERT INTO categories (name,parent_id,measurement_rules) VALUES ($1,$2,$3) RETURNING id",
    )
    .bind(name)
    .bind(parent)
    .bind(&measurement_rules)
    .fetch_one(pool)
    .await
    {
        Ok(id) => id,
        Err(e)
            if e.as_database_error()
                .is_some_and(|d| d.is_unique_violation()) =>
        {
            return Err(AdminError::InvalidState);
        }
        Err(e) => return Err(e.into()),
    };
    sqlx::query("INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,'catalog.category.create',$2,$3)")
        .bind(actor)
        .bind(id)
        .bind(serde_json::json!({"name":name}))
        .execute(pool)
        .await?;
    Ok(id)
}

/// Taxonomy: rename/re-parent a category or change its measurement rules.
/// Parent cycles are rejected.
pub async fn update_category(
    pool: &PgPool,
    id: Uuid,
    name: Option<&str>,
    parent: Option<Option<Uuid>>,
    measurement_rules: Option<serde_json::Value>,
    actor: Uuid,
) -> Result<(), AdminError> {
    if let Some(Some(p)) = parent {
        if p == id {
            return Err(AdminError::InvalidState);
        }
        let cycle: bool = sqlx::query_scalar(
            "WITH RECURSIVE anc AS (SELECT id,parent_id FROM categories WHERE id=$2 UNION ALL SELECT c.id,c.parent_id FROM categories c JOIN anc a ON c.id=a.parent_id) SELECT EXISTS(SELECT 1 FROM anc WHERE id=$1)",
        )
        .bind(id)
        .bind(p)
        .fetch_one(pool)
        .await?;
        if cycle {
            return Err(AdminError::InvalidState);
        }
    }
    let changed = sqlx::query(
        "UPDATE categories SET name=COALESCE($2,name),parent_id=CASE WHEN $3 THEN $4 ELSE parent_id END,measurement_rules=COALESCE($5,measurement_rules) WHERE id=$1",
    )
    .bind(id)
    .bind(name)
    .bind(parent.is_some())
    .bind(parent.flatten())
    .bind(&measurement_rules)
    .execute(pool)
    .await?
    .rows_affected();
    if changed == 0 {
        return Err(AdminError::NotFound);
    }
    sqlx::query("INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,'catalog.category.update',$2,$3)")
        .bind(actor)
        .bind(id)
        .bind(serde_json::json!({}))
        .execute(pool)
        .await?;
    Ok(())
}

/// Taxonomy: create a design under a category.
pub async fn create_design(
    pool: &PgPool,
    category: Uuid,
    name: &str,
    actor: Uuid,
) -> Result<Uuid, AdminError> {
    let ok: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM categories WHERE id=$1)")
        .bind(category)
        .fetch_one(pool)
        .await?;
    if !ok {
        return Err(AdminError::NotFound);
    }
    let id: Uuid = match sqlx::query_scalar(
        "INSERT INTO designs (category_id,name) VALUES ($1,$2) RETURNING id",
    )
    .bind(category)
    .bind(name)
    .fetch_one(pool)
    .await
    {
        Ok(id) => id,
        Err(e)
            if e.as_database_error()
                .is_some_and(|d| d.is_unique_violation()) =>
        {
            return Err(AdminError::InvalidState);
        }
        Err(e) => return Err(e.into()),
    };
    sqlx::query("INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,'catalog.design.create',$2,$3)")
        .bind(actor)
        .bind(id)
        .bind(serde_json::json!({"name":name}))
        .execute(pool)
        .await?;
    Ok(id)
}

/// Taxonomy: rename a design.
pub async fn update_design(
    pool: &PgPool,
    id: Uuid,
    name: &str,
    actor: Uuid,
) -> Result<(), AdminError> {
    let changed = sqlx::query("UPDATE designs SET name=$2 WHERE id=$1")
        .bind(id)
        .bind(name)
        .execute(pool)
        .await?
        .rows_affected();
    if changed == 0 {
        return Err(AdminError::NotFound);
    }
    sqlx::query("INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,'catalog.design.update',$2,$3)")
        .bind(actor)
        .bind(id)
        .bind(serde_json::json!({}))
        .execute(pool)
        .await?;
    Ok(())
}

// ---- Admin order detail (megaplan P1) ----

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct OrderDetailItem {
    pub id: Uuid,
    pub unit_serial: Option<String>,
    pub garment_name: Option<String>,
    pub size_label: Option<String>,
    pub rental_start: Option<chrono::DateTime<chrono::Utc>>,
    pub rental_end: Option<chrono::DateTime<chrono::Utc>>,
    pub rent_paise: i64,
    pub deposit_paise: i64,
    pub state: String,
    pub delivery_visit_id: Option<Uuid>,
    pub pickup_visit_id: Option<Uuid>,
}
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct OrderDetailVisit {
    pub id: Uuid,
    pub kind: String,
    pub state: String,
    pub slot_start: Option<chrono::DateTime<chrono::Utc>>,
    pub slot_end: Option<chrono::DateTime<chrono::Utc>>,
    pub city_name: Option<String>,
    pub item_refcount: i32,
}
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct OrderDetailPayment {
    pub id: Uuid,
    pub amount_paise: i64,
    pub state: String,
    pub provider: Option<String>,
    pub verified_by: Option<String>,
    pub captured_at: Option<chrono::DateTime<chrono::Utc>>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct OrderDetailTimelineEntry {
    pub at: chrono::DateTime<chrono::Utc>,
    pub summary: String,
}
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct AdminOrderDetail {
    pub id: Uuid,
    pub order_ref: String,
    pub state: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub user_id: Uuid,
    /// Masked customer mobile — middle digits replaced (PII minimisation).
    pub customer_mobile_masked: Option<String>,
    pub items: Vec<OrderDetailItem>,
    pub visits: Vec<OrderDetailVisit>,
    pub payments: Vec<OrderDetailPayment>,
    /// Safe, allowlisted summaries only — no raw audit payloads.
    pub timeline: Vec<OrderDetailTimelineEntry>,
}

fn mask_mobile(m: &str) -> String {
    // Keep country-code-ish prefix + first 2 subscriber digits + last 3.
    let chars: Vec<char> = m.chars().collect();
    if chars.len() <= 6 {
        return "•".repeat(chars.len().max(4));
    }
    let head: String = chars[..5].iter().collect();
    let tail: String = chars[chars.len() - 3..].iter().collect();
    format!("{head}•••••{tail}")
}

/// Admin booking detail — order + items + visits + payments + safe timeline.
/// PII: customer mobile masked; no address snapshots, documents, or raw
/// audit payloads. Authorization is enforced by the caller (order.view).
pub async fn admin_order_detail(
    pool: &PgPool,
    order_id: Uuid,
) -> Result<Option<AdminOrderDetail>, AdminError> {
    let order = sqlx::query(
        "SELECT o.id,o.order_ref,o.state,o.created_at,o.user_id,u.mobile AS customer_mobile \
         FROM orders o JOIN users u ON u.id=o.user_id WHERE o.id=$1",
    )
    .bind(order_id)
    .fetch_optional(pool)
    .await?;
    let Some(order) = order else { return Ok(None) };

    let item_rows = sqlx::query(
        "SELECT oi.id, oi.rent_paise, oi.deposit_paise, oi.state, oi.delivery_visit_id, oi.pickup_visit_id, \
         lower(oi.rental_range) AS rental_start, upper(oi.rental_range) AS rental_end, \
         gu.serial AS unit_serial, gu.readiness, \
         d.name AS garment_name, v.size_label \
         FROM order_items oi \
         LEFT JOIN garment_units gu ON gu.id=oi.unit_id \
         LEFT JOIN variants v ON v.id=gu.variant_id \
         LEFT JOIN listings l ON l.id=v.listing_id \
         LEFT JOIN designs d ON d.id=l.design_id \
         WHERE oi.order_id=$1 ORDER BY oi.id",
    )
    .bind(order_id)
    .fetch_all(pool)
    .await?;
    let items: Vec<OrderDetailItem> = item_rows
        .iter()
        .map(|r| OrderDetailItem {
            id: r.get("id"),
            unit_serial: r.get("unit_serial"),
            garment_name: r.get("garment_name"),
            size_label: r.get("size_label"),
            rental_start: r.get("rental_start"),
            rental_end: r.get("rental_end"),
            rent_paise: r.get("rent_paise"),
            deposit_paise: r.get("deposit_paise"),
            state: r.get("state"),
            delivery_visit_id: r.get("delivery_visit_id"),
            pickup_visit_id: r.get("pickup_visit_id"),
        })
        .collect();

    // Visits referenced by this order's items (delivery + pickup).
    let visit_ids: Vec<Uuid> = items
        .iter()
        .flat_map(|i| [i.delivery_visit_id, i.pickup_visit_id])
        .flatten()
        .collect();
    let mut visits = Vec::new();
    if !visit_ids.is_empty() {
        let rows = sqlx::query(
            "SELECT v.id,v.kind,v.state,lower(si.slot_range) AS slot_start,upper(si.slot_range) AS slot_end, \
             c.name AS city_name, v.item_refcount \
             FROM visits v JOIN slot_instances si ON si.id=v.slot_id \
             LEFT JOIN cities c ON c.id=si.city_id \
             WHERE v.id = ANY($1) ORDER BY slot_start",
        )
        .bind(&visit_ids)
        .fetch_all(pool)
        .await?;
        visits = rows
            .iter()
            .map(|r| OrderDetailVisit {
                id: r.get("id"),
                kind: r.get("kind"),
                state: r.get("state"),
                slot_start: r.get("slot_start"),
                slot_end: r.get("slot_end"),
                city_name: r.get("city_name"),
                item_refcount: r.get("item_refcount"),
            })
            .collect();
    }

    let payment_rows = sqlx::query(
        "SELECT id,amount_paise,state,provider_payment_id,verified_by,captured_at,created_at \
         FROM payments WHERE order_id=$1 ORDER BY created_at",
    )
    .bind(order_id)
    .fetch_all(pool)
    .await?;
    let payments: Vec<OrderDetailPayment> = payment_rows
        .iter()
        .map(|r| OrderDetailPayment {
            id: r.get("id"),
            amount_paise: r.get("amount_paise"),
            state: r.get("state"),
            provider: r
                .get::<Option<String>, _>("provider_payment_id")
                .map(|_| "configured".to_string()),
            verified_by: r.get("verified_by"),
            captured_at: r.get("captured_at"),
            created_at: r.get("created_at"),
        })
        .collect();

    // Safe timeline — typed columns only, allowlisted summaries.
    let mut timeline: Vec<OrderDetailTimelineEntry> = vec![OrderDetailTimelineEntry {
        at: order.get("created_at"),
        summary: format!("Order {} created", order.get::<String, _>("order_ref")),
    }];
    for p in &payments {
        timeline.push(OrderDetailTimelineEntry {
            at: p.captured_at.unwrap_or(p.created_at),
            summary: format!(
                "Payment {} — {}",
                &p.id.to_string()[..8],
                p.state.to_lowercase()
            ),
        });
    }
    for v in &visits {
        if let Some(st) = v.slot_start {
            timeline.push(OrderDetailTimelineEntry {
                at: st,
                summary: format!(
                    "{} visit {} — {}",
                    v.kind.to_lowercase(),
                    &v.id.to_string()[..8],
                    v.state.to_lowercase()
                ),
            });
        }
    }
    timeline.sort_by_key(|e| e.at);

    Ok(Some(AdminOrderDetail {
        id: order.get("id"),
        order_ref: order.get("order_ref"),
        state: order.get("state"),
        created_at: order.get("created_at"),
        user_id: order.get("user_id"),
        customer_mobile_masked: order
            .get::<Option<String>, _>("customer_mobile")
            .map(|m| mask_mobile(&m)),
        items,
        visits,
        payments,
        timeline,
    }))
}

// ---- Admin payment report (megaplan P2) ----

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct PaymentReportRow {
    pub id: Uuid,
    pub order_ref: Option<String>,
    pub user_id: Uuid,
    /// Masked customer mobile (middle digits hidden) — PII minimisation.
    pub customer_mobile_masked: Option<String>,
    pub amount_paise: i64,
    pub state: String,
    /// Provider name only when a provider ref exists — never raw provider IDs.
    pub provider: Option<String>,
    pub verified_by: Option<String>,
    pub captured_at: Option<chrono::DateTime<chrono::Utc>>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

/// Transaction-level payment report — server-verified payments only.
/// Filters: from/to (created_at), state, provider presence, order ref substring.
/// Returns up to `limit` rows (default 500, max 2000) for client-side CSV export.
/// One page of the payment report. `cursor` = (created_at,id) of the last
/// row from the previous page — keyset pagination, stable under inserts.
#[allow(clippy::too_many_arguments)]
pub async fn payment_report(
    pool: &PgPool,
    from: Option<chrono::DateTime<chrono::Utc>>,
    to: Option<chrono::DateTime<chrono::Utc>>,
    state: Option<&str>,
    provider_only: bool,
    order_ref: Option<&str>,
    cursor_at: Option<chrono::DateTime<chrono::Utc>>,
    cursor_id: Option<Uuid>,
    limit: i64,
) -> Result<Vec<PaymentReportRow>, AdminError> {
    let limit = limit.clamp(1, 2000);
    let rows = sqlx::query(
        "SELECT p.id,p.amount_paise,p.state,p.provider_payment_id,p.verified_by,p.captured_at,p.created_at, \
         o.order_ref,o.user_id,u.mobile AS customer_mobile \
         FROM payments p \
         JOIN orders o ON o.id=p.order_id \
         JOIN users u ON u.id=o.user_id \
         WHERE ($1::timestamptz IS NULL OR p.created_at >= $1) \
           AND ($2::timestamptz IS NULL OR p.created_at < $2) \
           AND ($3::text IS NULL OR p.state=$3) \
           AND (NOT $4 OR p.provider_payment_id IS NOT NULL) \
           AND ($5::text IS NULL OR o.order_ref ILIKE '%'||$5||'%') \
           AND ($6::timestamptz IS NULL OR (p.created_at,p.id) < ($6,$7)) \
         ORDER BY p.created_at DESC, p.id DESC LIMIT $8",
    )
    .bind(from)
    .bind(to)
    .bind(state)
    .bind(provider_only)
    .bind(order_ref)
    .bind(cursor_at)
    .bind(cursor_id)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| PaymentReportRow {
            id: r.get("id"),
            order_ref: r.get("order_ref"),
            user_id: r.get("user_id"),
            customer_mobile_masked: r
                .get::<Option<String>, _>("customer_mobile")
                .map(|m| mask_mobile(&m)),
            amount_paise: r.get("amount_paise"),
            state: r.get("state"),
            provider: r
                .get::<Option<String>, _>("provider_payment_id")
                .map(|_| "configured".to_string()),
            verified_by: r.get("verified_by"),
            captured_at: r.get("captured_at"),
            created_at: r.get("created_at"),
        })
        .collect())
}

// ---- Worker control plane (megaplan P3) ----

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct WorkerHeartbeatRow {
    pub worker_id: String,
    pub loop_kind: String,
    pub last_tick_at: chrono::DateTime<chrono::Utc>,
}
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct WorkerHealth {
    pub heartbeats: Vec<WorkerHeartbeatRow>,
    pub outbox_pending: i64,
    pub outbox_processing: i64,
    pub outbox_dead: i64,
    pub scheduled_pending: i64,
    pub oldest_pending_at: Option<chrono::DateTime<chrono::Utc>>,
    /// Sanitized provider metrics: command backlog by state + oldest
    /// unprocessed payment event age. Counts/ages only — never payloads.
    pub provider_commands_pending: i64,
    pub provider_commands_unknown: i64,
    pub payment_events_unprocessed: i64,
    /// Threshold alerts — stable codes an ops dashboard/alerter can key on.
    pub alerts: Vec<String>,
    pub controls: Vec<(String, bool)>,
}
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct WorkerQueueRow {
    pub id: Uuid,
    pub kind: String,
    pub state: String,
    pub attempts: i32,
    pub age_seconds: i64,
    pub last_error: Option<String>,
}

pub async fn worker_health(pool: &PgPool) -> Result<WorkerHealth, AdminError> {
    let heartbeats = sqlx::query_as::<_, (String, String, chrono::DateTime<chrono::Utc>)>(
        "SELECT worker_id,loop_kind,last_tick_at FROM worker_heartbeats ORDER BY last_tick_at DESC",
    )
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|(worker_id, loop_kind, last_tick_at)| WorkerHeartbeatRow {
        worker_id,
        loop_kind,
        last_tick_at,
    })
    .collect();
    let counts = sqlx::query(
        "SELECT state,count(*) AS n FROM outbox_events WHERE state IN ('PENDING','PROCESSING','DEAD') GROUP BY state",
    ).fetch_all(pool).await?;
    let mut pending = 0i64;
    let mut processing = 0i64;
    let mut dead = 0i64;
    for r in &counts {
        match r.get::<String, _>("state").as_str() {
            "PENDING" => pending = r.get("n"),
            "PROCESSING" => processing = r.get("n"),
            "DEAD" => dead = r.get("n"),
            _ => {}
        }
    }
    let oldest: Option<chrono::DateTime<chrono::Utc>> =
        sqlx::query_scalar("SELECT min(created_at) FROM outbox_events WHERE state='PENDING'")
            .fetch_one(pool)
            .await?;
    let sched_pending: i64 =
        sqlx::query_scalar("SELECT count(*) FROM scheduled_commands WHERE state='PENDING'")
            .fetch_one(pool)
            .await?;
    let controls = sqlx::query_as::<_, (String, bool)>(
        "SELECT scope,paused FROM worker_controls ORDER BY scope",
    )
    .fetch_all(pool)
    .await?;
    // Sanitized provider metrics — counts and ages only.
    let pc_pending: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM provider_commands WHERE state IN ('PENDING','SUBMITTING')",
    )
    .fetch_one(pool)
    .await?;
    let pc_unknown: i64 =
        sqlx::query_scalar("SELECT count(*) FROM provider_commands WHERE state='UNKNOWN'")
            .fetch_one(pool)
            .await?;
    let pe_unprocessed: i64 =
        sqlx::query_scalar("SELECT count(*) FROM provider_events WHERE status <> 'PROCESSED'")
            .fetch_one(pool)
            .await?;
    // Alert thresholds — counts/ages only; severity is ops policy, the
    // codes are stable for dashboards and alert rules.
    let mut alerts: Vec<String> = Vec::new();
    if dead > 0 {
        alerts.push("OUTBOX_DEAD_ITEMS".into());
    }
    if pending > 0
        && oldest
            .map(|t| chrono::Utc::now() - t > chrono::Duration::minutes(15))
            .unwrap_or(false)
    {
        alerts.push("OUTBOX_STUCK".into());
    }
    if pc_unknown > 0 {
        alerts.push("PROVIDER_OUTCOME_UNKNOWN".into());
    }
    if pc_pending > 100 {
        alerts.push("PROVIDER_COMMAND_BACKLOG".into());
    }
    if pe_unprocessed > 0 {
        alerts.push("PAYMENT_EVENTS_UNPROCESSED".into());
    }
    if sched_pending > 500 {
        alerts.push("SCHEDULED_BACKLOG".into());
    }
    Ok(WorkerHealth {
        heartbeats,
        outbox_pending: pending,
        outbox_processing: processing,
        outbox_dead: dead,
        scheduled_pending: sched_pending,
        oldest_pending_at: oldest,
        provider_commands_pending: pc_pending,
        provider_commands_unknown: pc_unknown,
        payment_events_unprocessed: pe_unprocessed,
        alerts,
        controls,
    })
}

pub async fn worker_queue(
    pool: &PgPool,
    state: Option<&str>,
    limit: i64,
) -> Result<Vec<WorkerQueueRow>, AdminError> {
    let rows = sqlx::query(
        "SELECT id,event_type AS kind,state,attempts,created_at,last_error FROM outbox_events \
         WHERE ($1::text IS NULL OR state=$1) ORDER BY created_at DESC LIMIT $2",
    )
    .bind(state)
    .bind(limit.clamp(1, 500))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| {
            let created: chrono::DateTime<chrono::Utc> = r.get("created_at");
            WorkerQueueRow {
                id: r.get("id"),
                kind: r.get("kind"),
                state: r.get("state"),
                attempts: r.get("attempts"),
                age_seconds: (chrono::Utc::now() - created).num_seconds().max(0),
                last_error: r.get("last_error"),
            }
        })
        .collect())
}

/// Pause/resume a worker scope. Returns false if scope unknown.
/// Same-row lock semantics: caller commits before reporting success.
pub async fn set_worker_control(
    pool: &PgPool,
    scope: &str,
    paused: bool,
    reason: Option<&str>,
    actor: Uuid,
) -> Result<bool, AdminError> {
    // Control update + audit event commit in ONE transaction — an audit
    // failure rolls back the pause/resume (review fix F2).
    let mut tx = pool.begin().await?;
    let n = sqlx::query(
        "UPDATE worker_controls SET paused=$2,reason=$3,actor=$4,updated_at=now() WHERE scope=$1",
    )
    .bind(scope)
    .bind(paused)
    .bind(reason.map(str::trim).filter(|r| !r.is_empty()))
    .bind(actor)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if n == 0 {
        tx.rollback().await?;
        return Ok(false);
    }
    sqlx::query("INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,$2,NULL,$3)")
        .bind(actor)
        .bind(if paused { "worker.pause" } else { "worker.resume" })
        .bind(serde_json::json!({"scope":scope,"reason":reason.map(str::trim)}))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(true)
}

/// Atomic pause-aware claim helper state check — used by worker loop.
pub async fn worker_scope_paused(pool: &PgPool, scope: &str) -> Result<bool, AdminError> {
    let p: Option<bool> = sqlx::query_scalar("SELECT paused FROM worker_controls WHERE scope=$1")
        .bind(scope)
        .fetch_optional(pool)
        .await?;
    Ok(p.unwrap_or(false))
}

/// Dead-letter retry: only DEAD rows with expired lease; concurrent/duplicate
/// retries fail the WHERE clause (0 rows). Returns true if retried.
/// Event kinds whose handlers may have external side effects — retrying
/// these needs per-kind idempotency review (megaplan P3 hardening).
const DLQ_RETRY_BLOCKED_PREFIXES: &[&str] = &[
    "payment.",
    "notification.",
    "payout.",
    "refund.",
    "settlement.",
];

/// Dead-letter retry outcome: Ok(true) retried, Ok(false) not eligible,
/// Err(()) blocked kind requiring manual resolution.
pub async fn retry_dead_letter(
    pool: &PgPool,
    id: Uuid,
    actor: Uuid,
    reason: &str,
) -> Result<Result<bool, ()>, AdminError> {
    let kind: Option<String> =
        sqlx::query_scalar("SELECT event_type FROM outbox_events WHERE id=$1")
            .bind(id)
            .fetch_optional(pool)
            .await?;
    let Some(kind) = kind else {
        return Ok(Ok(false));
    };
    if DLQ_RETRY_BLOCKED_PREFIXES
        .iter()
        .any(|p| kind.starts_with(p))
    {
        return Ok(Err(()));
    }
    let mut tx = pool.begin().await?;
    let n = sqlx::query(
        "UPDATE outbox_events SET state='PENDING',attempts=0,next_attempt_at=now(),lease_until=NULL,lease_token=NULL,last_error=NULL \
         WHERE id=$1 AND state='DEAD' AND (lease_until IS NULL OR lease_until < now())",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if n == 0 {
        tx.rollback().await?;
        return Ok(Ok(false));
    }
    // Mutation + audit commit atomically; reason persisted (trimmed).
    sqlx::query("INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,'worker.dlq_retry',$2,$3)")
        .bind(actor)
        .bind(id)
        .bind(serde_json::json!({"retried":true,"reason":reason.trim()}))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Ok(true))
}

// ---- Landing CMS (megaplan P4) ----

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct LandingSection {
    pub key: String,
    pub payload: serde_json::Value,
    pub status: String,
    pub version: i32,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct LandingSectionVersion {
    pub version: i32,
    pub payload: serde_json::Value,
    pub status: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

pub async fn landing_list(pool: &PgPool) -> Result<Vec<LandingSection>, AdminError> {
    let rows = sqlx::query(
        "SELECT key,payload,status,version,updated_at FROM landing_sections ORDER BY key",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| LandingSection {
            key: r.get("key"),
            payload: r.get("payload"),
            status: r.get("status"),
            version: r.get("version"),
            updated_at: r.get("updated_at"),
        })
        .collect())
}
pub async fn landing_get(pool: &PgPool, key: &str) -> Result<Option<LandingSection>, AdminError> {
    let r = sqlx::query(
        "SELECT key,payload,status,version,updated_at FROM landing_sections WHERE key=$1",
    )
    .bind(key)
    .fetch_optional(pool)
    .await?;
    Ok(r.map(|r| LandingSection {
        key: r.get("key"),
        payload: r.get("payload"),
        status: r.get("status"),
        version: r.get("version"),
        updated_at: r.get("updated_at"),
    }))
}
fn landing_payload_valid(key: &str, payload: &serde_json::Value) -> bool {
    let Some(obj) = payload.as_object() else {
        return false;
    };
    // CTA href policy: site-relative paths (single leading '/', never
    // protocol-relative '//' or backslash) or absolute https:// URLs only.
    // Rejects javascript:/data:/other schemes, control chars, and
    // malformed URLs. External hosts are limited to https per product
    // policy — no other absolute schemes are allowlisted.
    let safe_href = |v: Option<&serde_json::Value>| -> bool {
        let Some(h) = v.and_then(|x| x.as_str()) else {
            return true;
        };
        if h.is_empty()
            || h.chars()
                .any(|c| c.is_control() || c == '\\' || c.is_whitespace())
        {
            return false;
        }
        if let Some(rest) = h.strip_prefix('/') {
            // relative path: single leading '/' only — rejects
            // protocol-relative '//…' and '/\…' variants
            return !rest.is_empty() && !rest.starts_with('/') && !rest.starts_with('\\');
        }
        // absolute: https only, must parse as a valid URL
        if let Some(rest) = h.strip_prefix("https://") {
            return !rest.is_empty()
                && !rest.contains([' ', '\\'])
                && rest.split('/').next().is_some_and(|host| {
                    !host.is_empty()
                        && host
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':'))
                });
        }
        false
    };
    match key {
        "hero" => {
            obj.keys().all(|k| {
                ["heading", "subheading", "cta_label", "cta_href", "media_id"].contains(&k.as_str())
            }) && obj.get("heading").is_none_or(|v| v.is_string())
                && obj.get("subheading").is_none_or(|v| v.is_string())
                && obj.get("cta_label").is_none_or(|v| v.is_string())
                && safe_href(obj.get("cta_href"))
                && obj.get("media_id").is_none_or(|v| v.is_string())
        }
        "announcement" => {
            obj.keys().all(|k| k == "text") && obj.get("text").is_some_and(|v| v.is_string())
        }
        "featured_categories" => {
            obj.keys().all(|k| k == "ids")
                && obj.get("ids").is_some_and(|v| {
                    v.as_array()
                        .is_some_and(|a| a.iter().all(|x| x.is_string()))
                })
        }
        "showcase" => showcase_payload_valid(obj, safe_href),
        "dresses" => dresses_payload_valid(obj),
        _ => false,
    }
}

fn landing_text(value: Option<&serde_json::Value>, max: usize) -> bool {
    value
        .and_then(serde_json::Value::as_str)
        .is_some_and(|text| {
            let len = text.chars().count();
            (1..=max).contains(&len) && text.chars().all(|c| !c.is_control())
        })
}

fn landing_image_id(value: Option<&serde_json::Value>) -> bool {
    match value {
        None => true,
        Some(serde_json::Value::String(id)) => Uuid::parse_str(id).is_ok(),
        _ => false,
    }
}

fn showcase_slot<'a>(
    value: &'a serde_json::Value,
    allowed: &[&str],
) -> Option<&'a serde_json::Map<String, serde_json::Value>> {
    let obj = value.as_object()?;
    obj.keys()
        .all(|key| allowed.contains(&key.as_str()))
        .then_some(obj)
}

fn showcase_payload_valid(
    obj: &serde_json::Map<String, serde_json::Value>,
    safe_href: impl Fn(Option<&serde_json::Value>) -> bool,
) -> bool {
    if !obj
        .keys()
        .all(|key| ["slides", "tiles", "editorial"].contains(&key.as_str()))
    {
        return false;
    }
    let Some(slides) = obj.get("slides").and_then(serde_json::Value::as_array) else {
        return false;
    };
    let Some(tiles) = obj.get("tiles").and_then(serde_json::Value::as_array) else {
        return false;
    };
    let Some(editorial) = obj.get("editorial") else {
        return false;
    };
    let slide_ok = (1..=10).contains(&slides.len())
        && slides.iter().all(|slide| {
            let Some(slot) = showcase_slot(
                slide,
                &[
                    "image_id", "alt", "line_a", "line_b", "kicker", "href", "cta",
                ],
            ) else {
                return false;
            };
            landing_image_id(slot.get("image_id"))
                && landing_text(slot.get("alt"), 160)
                && landing_text(slot.get("line_a"), 40)
                && landing_text(slot.get("line_b"), 40)
                && landing_text(slot.get("kicker"), 48)
                && landing_text(slot.get("cta"), 32)
                && slot
                    .get("href")
                    .and_then(serde_json::Value::as_str)
                    .is_some()
                && safe_href(slot.get("href"))
        });
    let tile_ok = tiles.len() == 4
        && tiles.iter().all(|tile| {
            let Some(slot) = showcase_slot(tile, &["image_id", "label", "href"]) else {
                return false;
            };
            landing_image_id(slot.get("image_id"))
                && landing_text(slot.get("label"), 32)
                && slot
                    .get("href")
                    .and_then(serde_json::Value::as_str)
                    .is_some()
                && safe_href(slot.get("href"))
        });
    let Some(editorial) = showcase_slot(editorial, &["image_id", "alt"]) else {
        return false;
    };
    slide_ok
        && tile_ok
        && landing_image_id(editorial.get("image_id"))
        && landing_text(editorial.get("alt"), 160)
}

fn dress_paise(value: Option<&serde_json::Value>) -> bool {
    value
        .and_then(serde_json::Value::as_i64)
        .is_some_and(|paise| (1..=1_000_000_000).contains(&paise))
}

fn dress_id(value: Option<&serde_json::Value>) -> bool {
    value.and_then(serde_json::Value::as_str).is_some_and(|id| {
        let len = id.chars().count();
        (1..=40).contains(&len)
            && id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
            && !id.starts_with('-')
            && !id.ends_with('-')
    })
}

fn dresses_payload_valid(obj: &serde_json::Map<String, serde_json::Value>) -> bool {
    if !obj.keys().all(|key| key == "items") {
        return false;
    }
    let Some(items) = obj.get("items").and_then(serde_json::Value::as_array) else {
        return false;
    };
    let mut seen = std::collections::HashSet::new();
    let unique = items.iter().all(|item| {
        item.get("id")
            .and_then(serde_json::Value::as_str)
            .is_some_and(|id| seen.insert(id.to_string()))
    });
    (1..=40).contains(&items.len())
        && unique
        && items.iter().all(|item| {
            let Some(slot) = showcase_slot(
                item,
                &[
                    "id",
                    "name",
                    "category",
                    "group",
                    "colour",
                    "fabric",
                    "description",
                    "rent_paise",
                    "deposit_paise",
                    "image_id",
                    "audience",
                    "occasions",
                    "fresh",
                ],
            ) else {
                return false;
            };
            let audience = slot.get("audience").and_then(serde_json::Value::as_str);
            let occasions = slot.get("occasions").and_then(serde_json::Value::as_array);
            dress_id(slot.get("id"))
                && landing_text(slot.get("name"), 80)
                && landing_text(slot.get("category"), 40)
                && landing_text(slot.get("group"), 40)
                && landing_text(slot.get("colour"), 40)
                && landing_text(slot.get("fabric"), 80)
                && landing_text(slot.get("description"), 400)
                && dress_paise(slot.get("rent_paise"))
                && dress_paise(slot.get("deposit_paise"))
                && matches!(slot.get("image_id"), Some(serde_json::Value::String(id)) if Uuid::parse_str(id).is_ok())
                && matches!(audience, Some("women" | "men"))
                && slot.get("fresh").is_some_and(serde_json::Value::is_boolean)
                && occasions.is_some_and(|values| {
                    values.len() <= 8
                        && values.iter().all(|value| landing_text(Some(value), 32))
                })
        })
}

/// Save draft payload: one transaction — row lock, version compare, content
/// update and history snapshot commit or roll back together.
pub async fn landing_save(
    pool: &PgPool,
    key: &str,
    payload: &serde_json::Value,
    expected_version: i32,
    actor: Uuid,
) -> Result<Result<i32, ()>, AdminError> {
    if !landing_payload_valid(key, payload) {
        return Ok(Err(()));
    }
    let mut tx = pool.begin().await?;
    // Serialize per key — including first creation where FOR UPDATE would
    // lock nothing (no row yet). Advisory xact lock releases on commit.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind(key)
        .execute(&mut *tx)
        .await?;
    let cur: Option<i32> =
        sqlx::query_scalar("SELECT version FROM landing_sections WHERE key=$1 FOR UPDATE")
            .bind(key)
            .fetch_optional(&mut *tx)
            .await?;
    let cur_ver = cur.unwrap_or(0);
    if cur_ver != expected_version {
        tx.rollback().await?;
        return Ok(Err(()));
    }
    let new_ver = cur_ver + 1;
    sqlx::query(
        "INSERT INTO landing_sections (key,payload,status,version,updated_by,updated_at) VALUES ($1,$2,'draft',$3,$4,now()) \
         ON CONFLICT (key) DO UPDATE SET payload=$2,version=$3,updated_by=$4,updated_at=now()",
    ).bind(key).bind(payload).bind(new_ver).bind(actor).execute(&mut *tx).await?;
    sqlx::query("INSERT INTO landing_section_versions (section_key,version,payload,status,actor) VALUES ($1,$2,$3,'draft',$4)")
        .bind(key).bind(new_ver).bind(payload).bind(actor).execute(&mut *tx).await?;
    sqlx::query("INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,'content.save',NULL,$2)")
        .bind(actor).bind(serde_json::json!({"key":key,"version":new_ver})).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(Ok(new_ver))
}
pub async fn landing_set_status(
    pool: &PgPool,
    key: &str,
    status: &str,
    actor: Uuid,
) -> Result<bool, AdminError> {
    let mut tx = pool.begin().await?;
    let n = sqlx::query("UPDATE landing_sections SET status=$2,updated_by=$3,updated_at=now(),version=version+1 WHERE key=$1")
        .bind(key).bind(status).bind(actor).execute(&mut *tx).await?.rows_affected();
    if n == 0 {
        tx.rollback().await?;
        return Ok(false);
    }
    sqlx::query("INSERT INTO landing_section_versions (section_key,version,payload,status,actor) SELECT key,version,payload,$2,$3 FROM landing_sections WHERE key=$1")
        .bind(key).bind(status).bind(actor).execute(&mut *tx).await?;
    sqlx::query("INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,'content.status',NULL,$2)")
        .bind(actor).bind(serde_json::json!({"key":key,"status":status})).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(true)
}
pub async fn landing_versions(
    pool: &PgPool,
    key: &str,
) -> Result<Vec<LandingSectionVersion>, AdminError> {
    let rows = sqlx::query("SELECT version,payload,status,created_at FROM landing_section_versions WHERE section_key=$1 ORDER BY version DESC LIMIT 50").bind(key).fetch_all(pool).await?;
    Ok(rows
        .iter()
        .map(|r| LandingSectionVersion {
            version: r.get("version"),
            payload: r.get("payload"),
            status: r.get("status"),
            created_at: r.get("created_at"),
        })
        .collect())
}
pub async fn landing_rollback(
    pool: &PgPool,
    key: &str,
    version: i32,
    actor: Uuid,
    reason: &str,
) -> Result<bool, AdminError> {
    let mut tx = pool.begin().await?;
    let v = sqlx::query(
        "SELECT payload FROM landing_section_versions WHERE section_key=$1 AND version=$2",
    )
    .bind(key)
    .bind(version)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(v) = v else {
        tx.rollback().await?;
        return Ok(false);
    };
    let payload: serde_json::Value = v.get("payload");
    let n = sqlx::query("UPDATE landing_sections SET payload=$2,status='draft',version=version+1,updated_by=$3,updated_at=now() WHERE key=$1")
        .bind(key).bind(&payload).bind(actor).execute(&mut *tx).await?.rows_affected();
    if n == 0 {
        tx.rollback().await?;
        return Ok(false);
    }
    sqlx::query("INSERT INTO landing_section_versions (section_key,version,payload,status,actor) SELECT key,version,payload,'draft',$2 FROM landing_sections WHERE key=$1")
        .bind(key).bind(actor).execute(&mut *tx).await?;
    sqlx::query("INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,'content.rollback',NULL,$2)")
        .bind(actor).bind(serde_json::json!({"key":key,"version":version,"reason":reason.trim()})).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(true)
}
/// Public read — published sections only.
pub async fn landing_public(pool: &PgPool) -> Result<Vec<(String, serde_json::Value)>, AdminError> {
    let rows = sqlx::query(
        "SELECT key,payload FROM landing_sections WHERE status='published' ORDER BY key",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| (r.get("key"), r.get("payload")))
        .collect())
}

// ---- Unit calendar (megaplan P5) ----

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct UnitCalendarEntry {
    pub kind: String, // RESERVATION | BLOCK | CLEANING
    pub state: String,
    pub range_start: Option<chrono::DateTime<chrono::Utc>>,
    pub range_end: Option<chrono::DateTime<chrono::Utc>>,
    pub detail: Option<String>, // unit serial context / cleaner name
}

/// Unit availability calendar — occupancy (reservations+blocks) and
/// cleaning jobs overlapping [from,to). Read-only; order.view.
pub async fn unit_calendar(
    pool: &PgPool,
    unit_id: Uuid,
    from: chrono::DateTime<chrono::Utc>,
    to: chrono::DateTime<chrono::Utc>,
) -> Result<Vec<UnitCalendarEntry>, AdminError> {
    let mut out = Vec::new();
    let occ = sqlx::query(
        "SELECT kind,state,lower(occupied_range) AS rs,upper(occupied_range) AS re \
         FROM unit_occupancy WHERE unit_id=$1 AND occupied_range && tstzrange($2,$3) ORDER BY rs",
    )
    .bind(unit_id)
    .bind(from)
    .bind(to)
    .fetch_all(pool)
    .await?;
    for r in &occ {
        out.push(UnitCalendarEntry {
            kind: r.get("kind"),
            state: r.get("state"),
            range_start: r.get("rs"),
            range_end: r.get("re"),
            detail: None,
        });
    }
    let cl = sqlx::query(
        "SELECT cj.state, cj.dispatched_at, cj.returned_at, cj.cleaner_name \
         FROM cleaning_job_items cji JOIN cleaning_jobs cj ON cj.id=cji.job_id \
         WHERE cji.unit_id=$1 AND (cj.returned_at IS NULL OR cj.returned_at > $2) \
           AND (cj.dispatched_at IS NULL OR cj.dispatched_at < $3)",
    )
    .bind(unit_id)
    .bind(from)
    .bind(to)
    .fetch_all(pool)
    .await?;
    for r in &cl {
        out.push(UnitCalendarEntry {
            kind: "CLEANING".into(),
            state: r.get("state"),
            range_start: r.get("dispatched_at"),
            range_end: r.get("returned_at"),
            detail: r.get("cleaner_name"),
        });
    }
    out.sort_by_key(|e| e.range_start);
    Ok(out)
}

#[cfg(test)]
mod landing_payload_tests {
    use super::landing_payload_valid;

    fn showcase() -> serde_json::Value {
        serde_json::json!({
            "slides": [
                {"alt": "Ivory lehenga", "line_a": "The rental", "line_b": "edit", "kicker": "Occasion 2026", "href": "/collections/women", "cta": "Enquire now"},
                {"image_id": "11111111-1111-1111-1111-111111111111", "alt": "Ivory sherwani", "line_a": "Groom", "line_b": "and guest", "kicker": "Sherwani edit", "href": "/collections/men", "cta": "Explore"}
            ],
            "tiles": [
                {"label": "Lehenga", "href": "/collections/lehenga"},
                {"label": "Fusion wear", "href": "/collections/fusion"},
                {"label": "Sherwanis", "href": "/collections/sherwani"},
                {"label": "Sarees", "href": "https://outfixx.com/collections/saree"}
            ],
            "editorial": {"alt": "Folded ivory silk"}
        })
    }

    #[test]
    fn showcase_accepts_homepage_slots() {
        assert!(landing_payload_valid("showcase", &showcase()));
    }

    #[test]
    fn hero_shape_is_unchanged() {
        assert!(landing_payload_valid(
            "hero",
            &serde_json::json!({"heading": "Edit", "cta_href": "/collections/women"})
        ));
    }

    #[test]
    fn showcase_rejects_a_bad_link_or_extra_slot() {
        let mut bad = showcase();
        bad["slides"][0]["href"] = serde_json::json!("javascript:alert(1)");
        assert!(!landing_payload_valid("showcase", &bad));
        let mut extra = showcase();
        let sample = serde_json::json!({"alt":"x","line_a":"a","line_b":"b","kicker":"c","href":"/x","cta":"Go"});
        for _ in 0..9 {
            extra["slides"].as_array_mut().unwrap().push(sample.clone());
        }
        assert!(!landing_payload_valid("showcase", &extra));
        extra["slides"].as_array_mut().unwrap().pop();
        assert!(landing_payload_valid("showcase", &extra));
        assert!(!landing_payload_valid("unknown", &showcase()));
    }

    fn dress() -> serde_json::Value {
        serde_json::json!({
            "items": [{
                "id": "ivory",
                "name": "Ivory zari lehenga",
                "category": "Couture",
                "group": "Lehenga",
                "colour": "Ivory",
                "fabric": "Silk with gold zari",
                "description": "Ivory silk lehenga with gold zari.",
                "rent_paise": 480000,
                "deposit_paise": 2000000,
                "image_id": "11111111-1111-1111-1111-111111111111",
                "audience": "women",
                "occasions": ["Bridal"],
                "fresh": true
            }]
        })
    }

    #[test]
    fn dresses_accepts_a_published_piece() {
        assert!(landing_payload_valid("dresses", &dress()));
    }

    #[test]
    fn dresses_rejects_a_missing_photo_or_bad_audience() {
        let mut missing = dress();
        missing["items"][0]
            .as_object_mut()
            .unwrap()
            .remove("image_id");
        assert!(!landing_payload_valid("dresses", &missing));
        let mut audience = dress();
        audience["items"][0]["audience"] = serde_json::json!("unisex");
        assert!(!landing_payload_valid("dresses", &audience));
        assert!(!landing_payload_valid(
            "dresses",
            &serde_json::json!({"items": []})
        ));
        let mut duplicate = dress();
        duplicate["items"]
            .as_array_mut()
            .unwrap()
            .push(dress()["items"][0].clone());
        assert!(!landing_payload_valid("dresses", &duplicate));
    }
}
