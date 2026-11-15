use crate::crypto::sha256;
use sqlx::{PgPool, Row};
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
pub enum CatalogError {
    #[error("DATABASE_UNAVAILABLE")]
    Database(#[from] sqlx::Error),
    #[error("NOT_FOUND")]
    NotFound,
    #[error("FORBIDDEN")]
    Forbidden,
    #[error("INVALID_STATE")]
    InvalidState,
    #[error("VALIDATION_FAILED")]
    Validation,
    #[error("EVIDENCE_INSUFFICIENT")]
    Evidence,
    #[error("OFFER_EXPIRED")]
    OfferExpired,
}

/// Every referenced media id must be a FINALIZED asset of the expected
/// classification owned by the submitting user — never trust client input.
async fn media_owned_finalized(
    pool: &PgPool,
    user: Uuid,
    ids: &[Uuid],
    classifications: &[&str],
) -> Result<(), CatalogError> {
    let mut seen = std::collections::HashSet::new();
    for m in ids {
        if !seen.insert(*m) {
            return Err(CatalogError::Validation); // repeated id cannot fill two slots
        }
        let ok: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM media_assets WHERE id=$1 AND owner_user_id=$2 AND classification = ANY($3) AND state='FINALIZED')",
        )
        .bind(m)
        .bind(user)
        .bind(classifications)
        .fetch_one(pool)
        .await?;
        if !ok {
            return Err(CatalogError::Validation);
        }
    }
    Ok(())
}

pub async fn create_registration(
    pool: &PgPool,
    user: Uuid,
    kind: &str,
    boutique_name: Option<&str>,
    documents: &[Uuid],
) -> Result<Uuid, CatalogError> {
    media_owned_finalized(pool, user, documents, &["IDENTITY", "EVIDENCE"]).await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO registration_applications (applicant_user_id,type,boutique_name,documents,state) VALUES ($1,$2,$3,$4,'SUBMITTED') RETURNING id",
    )
    .bind(user)
    .bind(kind)
    .bind(boutique_name)
    .bind(serde_json::to_value(documents).unwrap_or_default())
    .fetch_one(pool)
    .await?;
    Ok(id)
}

/// Reviewer decision. APPROVED creates the partner profile (and boutique for
/// BOUTIQUE type, in APPROVED status per BR-09) in the same transaction.
pub async fn decide_registration(
    pool: &PgPool,
    application: Uuid,
    reviewer: Uuid,
    decision: &str,
    reason: Option<&str>,
) -> Result<Option<Uuid>, CatalogError> {
    let mut tx = pool.begin().await?;
    let changed = sqlx::query(
        "UPDATE registration_applications SET state=$2,decision_reason=$3,decided_at=now() WHERE id=$1 AND state IN ('SUBMITTED','NEEDS_INFORMATION') RETURNING applicant_user_id,type,boutique_name",
    )
    .bind(application)
    .bind(decision)
    .bind(reason)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(CatalogError::InvalidState)?;
    let mut partner: Option<Uuid> = None;
    if decision == "APPROVED" {
        let owner: Uuid = changed.get("applicant_user_id");
        let kind: String = changed.get("type");
        let name: String = changed
            .get::<Option<String>, _>("boutique_name")
            .unwrap_or_default();
        let profile: Uuid = sqlx::query_scalar(
            "INSERT INTO partner_profiles (type,owner_user_id,display_name) VALUES ($1,$2,$3) RETURNING id",
        )
        .bind(&kind)
        .bind(owner)
        .bind(&name)
        .fetch_one(&mut *tx)
        .await?;
        if kind == "BOUTIQUE" {
            sqlx::query(
                "INSERT INTO boutiques (partner_profile_id,city_id,status) VALUES ($1,(SELECT id FROM cities WHERE active LIMIT 1),'APPROVED')",
            )
            .bind(profile)
            .execute(&mut *tx)
            .await?;
        }
        sqlx::query("UPDATE registration_applications SET partner_profile_id=$2 WHERE id=$1")
            .bind(application)
            .bind(profile)
            .execute(&mut *tx)
            .await?;
        partner = Some(profile);
    }
    sqlx::query("INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,'partner.registration_decision',$2,$3)")
        .bind(reviewer)
        .bind(application)
        .bind(serde_json::json!({"decision":decision,"reason":reason}))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(partner)
}

/// SUPPLIER_APPLICATION identity submission (BR-08). Customer purpose is not
/// available before P5 and is rejected by the API layer.
pub async fn submit_supplier_identity(
    pool: &PgPool,
    user: Uuid,
    media: Uuid,
) -> Result<Uuid, CatalogError> {
    let ok: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM media_assets WHERE id=$1 AND owner_user_id=$2 AND classification='IDENTITY' AND state='FINALIZED')",
    )
    .bind(media)
    .bind(user)
    .fetch_one(pool)
    .await?;
    if !ok {
        return Err(CatalogError::Validation);
    }
    sqlx::query_scalar(
        "INSERT INTO identity_submissions (user_id,purpose,revision,media_id) VALUES ($1,'SUPPLIER_APPLICATION',(SELECT COALESCE(max(revision),0)+1 FROM identity_submissions WHERE user_id=$1 AND purpose='SUPPLIER_APPLICATION'),$2) RETURNING id",
    )
    .bind(user)
    .bind(media)
    .fetch_one(pool)
    .await
    .map_err(CatalogError::Database)
}

pub async fn decide_identity(
    pool: &PgPool,
    submission: Uuid,
    reviewer: Uuid,
    decision: &str,
    reason: Option<&str>,
) -> Result<(), CatalogError> {
    let mut tx = pool.begin().await?;
    let changed = sqlx::query(
        "UPDATE identity_submissions SET status=$2 WHERE id=$1 AND purpose='SUPPLIER_APPLICATION' AND status='PENDING_REVIEW'",
    )
    .bind(submission)
    .bind(decision)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if changed != 1 {
        return Err(CatalogError::InvalidState);
    }
    sqlx::query(
        "INSERT INTO verification_decisions (submission_id,reviewer_user_id,decision,reason) VALUES ($1,$2,$3,$4)",
    )
    .bind(submission)
    .bind(reviewer)
    .bind(decision)
    .bind(reason)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn partner_eligible(
    pool: &PgPool,
    partner: Uuid,
    user: Uuid,
) -> Result<bool, CatalogError> {
    let row = sqlx::query("SELECT type,owner_user_id,status FROM partner_profiles WHERE id=$1")
        .bind(partner)
        .fetch_optional(pool)
        .await?
        .ok_or(CatalogError::NotFound)?;
    let kind: String = row.get("type");
    match kind.as_str() {
        "COMPANY" => Ok(row.get::<String, _>("status") == "ACTIVE"),
        "INDIVIDUAL" => {
            // BR-08: approved supplier identity required.
            if row.get::<Option<Uuid>, _>("owner_user_id") != Some(user) {
                return Ok(false);
            }
            let approved: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM identity_submissions WHERE user_id=$1 AND purpose='SUPPLIER_APPLICATION' AND status='APPROVED')",
            )
            .bind(user)
            .fetch_one(pool)
            .await?;
            Ok(approved)
        }
        "BOUTIQUE" => {
            let approved: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM boutiques WHERE partner_profile_id=$1 AND status='APPROVED')",
            )
            .bind(partner)
            .fetch_one(pool)
            .await?;
            if !approved {
                return Ok(false);
            }
            if row.get::<Option<Uuid>, _>("owner_user_id") == Some(user) {
                return Ok(true);
            }
            // Boutique staff may draft with the listing.draft membership scope.
            let scopes: Vec<String> = sqlx::query_scalar(
                "SELECT scopes FROM boutique_memberships m JOIN boutiques b ON b.id=m.boutique_id WHERE b.partner_profile_id=$1 AND m.user_id=$2 AND m.revoked_at IS NULL",
            )
            .bind(partner)
            .bind(user)
            .fetch_optional(pool)
            .await?
            .unwrap_or_default();
            Ok(scopes.iter().any(|s| s == "listing.draft"))
        }
        _ => Ok(false),
    }
}

pub async fn submit_listing_application(
    pool: &PgPool,
    partner: Uuid,
    user: Uuid,
    category: Uuid,
    evidence: &[Uuid],
) -> Result<Uuid, CatalogError> {
    if !partner_eligible(pool, partner, user).await? {
        return Err(CatalogError::Forbidden);
    }
    let required: i64 = sqlx::query_scalar(
        "SELECT COALESCE((measurement_rules->>'required_photos')::bigint,0) FROM categories WHERE id=$1",
    )
    .bind(category)
    .fetch_optional(pool)
    .await?
    .ok_or(CatalogError::NotFound)?;
    if evidence.len() < required as usize {
        return Err(CatalogError::Evidence);
    }
    // Every evidence photo must be a finalized EVIDENCE-classified asset
    // owned by the submitter.
    let ok: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM media_assets WHERE id = ANY($1) AND owner_user_id=$2 AND state='FINALIZED' AND classification='EVIDENCE'",
    )
    .bind(evidence)
    .bind(user)
    .fetch_one(pool)
    .await?;
    if ok != evidence.len() as i64 {
        return Err(CatalogError::Evidence);
    }
    sqlx::query_scalar(
        "INSERT INTO listing_applications (partner_profile_id,category_id,submitted_by,evidence,state) VALUES ($1,$2,$3,$4,'VALUATION_PENDING') RETURNING id",
    )
    .bind(partner)
    .bind(category)
    .bind(user)
    .bind(serde_json::to_value(evidence).unwrap_or_default())
    .fetch_one(pool)
    .await
    .map_err(CatalogError::Database)
}

/// Reviewer evidence decision: request clearer photos (NEEDS_INFORMATION) or
/// accept into valuation (VALUATION_PENDING). AT-02.
pub async fn decide_evidence(
    pool: &PgPool,
    application: Uuid,
    reviewer: Uuid,
    decision: &str,
    reason: Option<&str>,
) -> Result<(), CatalogError> {
    let next = match decision {
        "NEEDS_INFORMATION" => "NEEDS_INFORMATION",
        "ACCEPTED" => "VALUATION_PENDING",
        _ => return Err(CatalogError::Validation),
    };
    let mut tx = pool.begin().await?;
    let changed = sqlx::query(
        "UPDATE listing_applications SET state=$2 WHERE id=$1 AND state IN ('VALUATION_PENDING','NEEDS_INFORMATION')",
    )
    .bind(application)
    .bind(next)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if changed != 1 {
        return Err(CatalogError::InvalidState);
    }
    sqlx::query("INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,'catalog.evidence_decision',$2,$3)")
        .bind(reviewer)
        .bind(application)
        .bind(serde_json::json!({"decision":decision,"reason":reason}))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// Owner resubmits replacement evidence after NEEDS_INFORMATION.
pub async fn resubmit_evidence(
    pool: &PgPool,
    application: Uuid,
    user: Uuid,
    evidence: &[Uuid],
) -> Result<(), CatalogError> {
    let required: i64 = sqlx::query_scalar(
        "SELECT COALESCE((c.measurement_rules->>'required_photos')::bigint,0) FROM listing_applications a JOIN categories c ON c.id=a.category_id JOIN partner_profiles p ON p.id=a.partner_profile_id WHERE a.id=$1 AND (p.owner_user_id=$2 OR EXISTS(SELECT 1 FROM boutique_memberships b WHERE b.boutique_id=(SELECT boutiques.id FROM boutiques WHERE boutiques.partner_profile_id=p.id) AND b.user_id=$2 AND b.revoked_at IS NULL))",
    )
    .bind(application)
    .bind(user)
    .fetch_optional(pool)
    .await?
    .ok_or(CatalogError::NotFound)?;
    if evidence.len() < required as usize {
        return Err(CatalogError::Evidence);
    }
    media_owned_finalized(pool, user, evidence, &["EVIDENCE"]).await?;
    // submitted_by alone is stale: a boutique member could have been revoked
    // since the original submission. Revalidate the actor is still the owner
    // or an active member of this application's partner at mutation time.
    let changed = sqlx::query(
        "UPDATE listing_applications a SET evidence=$2,revision=revision+1,state='VALUATION_PENDING' FROM partner_profiles p WHERE a.id=$1 AND a.state='NEEDS_INFORMATION' AND p.id=a.partner_profile_id AND (p.owner_user_id=$3 OR EXISTS(SELECT 1 FROM boutique_memberships b WHERE b.boutique_id=(SELECT boutiques.id FROM boutiques WHERE boutiques.partner_profile_id=p.id) AND b.user_id=$3 AND b.revoked_at IS NULL))",
    )
    .bind(application)
    .bind(serde_json::to_value(evidence).unwrap_or_default())
    .bind(user)
    .execute(pool)
    .await?
    .rows_affected();
    match changed {
        1 => Ok(()),
        _ => Err(CatalogError::InvalidState),
    }
}

pub async fn create_valuation(
    pool: &PgPool,
    application: Uuid,
    reviewer: Uuid,
    valuation_paise: i64,
    media: &[Uuid],
) -> Result<Uuid, CatalogError> {
    let mut tx = pool.begin().await?;
    let state: String =
        sqlx::query_scalar("SELECT state FROM listing_applications WHERE id=$1 FOR UPDATE")
            .bind(application)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(CatalogError::NotFound)?;
    if state != "VALUATION_PENDING" {
        return Err(CatalogError::InvalidState);
    }
    let report: Uuid = sqlx::query_scalar(
        "INSERT INTO condition_reports (application_id,media) VALUES ($1,$2) RETURNING id",
    )
    .bind(application)
    .bind(serde_json::to_value(media).unwrap_or_default())
    .fetch_one(&mut *tx)
    .await?;
    let version: i32 = sqlx::query_scalar(
        "SELECT COALESCE(max(version),0)+1 FROM valuation_reports WHERE application_id=$1",
    )
    .bind(application)
    .fetch_one(&mut *tx)
    .await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO valuation_reports (application_id,version,valuation_paise,condition_report_id,created_by) VALUES ($1,$2,$3,$4,$5) RETURNING id",
    )
    .bind(application)
    .bind(version)
    .bind(valuation_paise)
    .bind(report)
    .bind(reviewer)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query("INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,'catalog.valuation',$2,$3)")
        .bind(reviewer)
        .bind(application)
        .bind(serde_json::json!({"version":version,"valuation_paise":valuation_paise}))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(id)
}

pub struct OfferParams {
    pub rent_paise: i64,
    pub deposit_paise: i64,
    pub owner_share_bps: i32,
    pub daily_late_paise: i64,
    pub min_commitment_days: i32,
    pub agreement_id: Uuid,
    pub ttl_secs: i64,
}

pub async fn create_offer(
    pool: &PgPool,
    application: Uuid,
    params: &OfferParams,
) -> Result<Uuid, CatalogError> {
    let mut tx = pool.begin().await?;
    let state: String =
        sqlx::query_scalar("SELECT state FROM listing_applications WHERE id=$1 FOR UPDATE")
            .bind(application)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(CatalogError::NotFound)?;
    if !matches!(state.as_str(), "VALUATION_PENDING" | "OFFERED") {
        return Err(CatalogError::InvalidState);
    }
    sqlx::query("UPDATE offers SET state='SUPERSEDED' WHERE application_id=$1 AND state='OPEN'")
        .bind(application)
        .execute(&mut *tx)
        .await?;
    let version: i32 =
        sqlx::query_scalar("SELECT COALESCE(max(version),0)+1 FROM offers WHERE application_id=$1")
            .bind(application)
            .fetch_one(&mut *tx)
            .await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO offers (application_id,version,rent_paise,deposit_paise,owner_share_bps,daily_late_paise,min_commitment_days,agreement_id,expires_at) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,now()+make_interval(secs=>$9)) RETURNING id",
    )
    .bind(application)
    .bind(version)
    .bind(params.rent_paise)
    .bind(params.deposit_paise)
    .bind(params.owner_share_bps)
    .bind(params.daily_late_paise)
    .bind(params.min_commitment_days)
    .bind(params.agreement_id)
    .bind(params.ttl_secs)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query("UPDATE listing_applications SET state='OFFERED' WHERE id=$1")
        .bind(application)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(id)
}

/// Checkbox acceptance (BR-15): stores actor, server timestamp, and hashes of
/// the exact offer and agreement rows. Only the supplier owner may accept.
pub async fn accept_offer(pool: &PgPool, offer: Uuid, actor: Uuid) -> Result<(), CatalogError> {
    let mut tx = pool.begin().await?;
    let row = sqlx::query(
        "SELECT o.id,o.application_id,o.rent_paise,o.deposit_paise,o.owner_share_bps,o.daily_late_paise,o.min_commitment_days,o.agreement_id,o.expires_at,o.state,la.partner_profile_id FROM offers o JOIN listing_applications la ON la.id=o.application_id WHERE o.id=$1 FOR UPDATE",
    )
    .bind(offer)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(CatalogError::NotFound)?;
    if row.get::<String, _>("state") != "OPEN" {
        return Err(CatalogError::InvalidState);
    }
    if row.get::<chrono::DateTime<chrono::Utc>, _>("expires_at") <= chrono::Utc::now() {
        sqlx::query("UPDATE offers SET state='EXPIRED' WHERE id=$1")
            .bind(offer)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        return Err(CatalogError::OfferExpired);
    }
    let partner: Uuid = row.get("partner_profile_id");
    let owner: Option<Uuid> =
        sqlx::query_scalar("SELECT owner_user_id FROM partner_profiles WHERE id=$1")
            .bind(partner)
            .fetch_one(&mut *tx)
            .await?;
    if owner != Some(actor) {
        return Err(CatalogError::Forbidden);
    }
    let offer_hash = sha256(
        serde_json::to_vec(&serde_json::json!({
            "offer_id": offer,
            "rent_paise": row.get::<i64, _>("rent_paise"),
            "deposit_paise": row.get::<i64, _>("deposit_paise"),
            "owner_share_bps": row.get::<i32, _>("owner_share_bps"),
            "daily_late_paise": row.get::<i64, _>("daily_late_paise"),
            "min_commitment_days": row.get::<i32, _>("min_commitment_days"),
            "agreement_id": row.get::<Uuid, _>("agreement_id"),
        }))
        .unwrap_or_default()
        .as_slice(),
    );
    let agreement_hash: Vec<u8> =
        sqlx::query_scalar("SELECT body_hash FROM agreement_versions WHERE id=$1")
            .bind(row.get::<Uuid, _>("agreement_id"))
            .fetch_one(&mut *tx)
            .await?;
    sqlx::query(
        "INSERT INTO offer_acceptances (offer_id,actor_user_id,offer_hash,agreement_hash) VALUES ($1,$2,$3,$4)",
    )
    .bind(offer)
    .bind(actor)
    .bind(&offer_hash[..])
    .bind(&agreement_hash)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE offers SET state='ACCEPTED' WHERE id=$1")
        .bind(offer)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE listing_applications SET state='APPROVAL_PENDING' WHERE id=$1")
        .bind(row.get::<Uuid, _>("application_id"))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// Publication gate (BR-10): requires an accepted, unexpired offer. Creates
/// the ACTIVE listing, terms revision 1 and a one-calendar-month commitment
/// (O-02 PROPOSED) in one transaction.
pub async fn publication_decision(
    pool: &PgPool,
    application: Uuid,
    reviewer: Uuid,
    approve: bool,
    reason: Option<&str>,
) -> Result<Option<Uuid>, CatalogError> {
    let mut tx = pool.begin().await?;
    let row = sqlx::query(
        "SELECT state,partner_profile_id,category_id FROM listing_applications WHERE id=$1 FOR UPDATE",
    )
    .bind(application)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(CatalogError::NotFound)?;
    if row.get::<String, _>("state") != "APPROVAL_PENDING" {
        return Err(CatalogError::InvalidState);
    }
    if !approve {
        sqlx::query("UPDATE listing_applications SET state='REJECTED' WHERE id=$1")
            .bind(application)
            .execute(&mut *tx)
            .await?;
        let payload = serde_json::json!({"approve":false,"reason":reason});
        sqlx::query("INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,'catalog.publication',$2,$3)")
            .bind(reviewer)
            .bind(application)
            .bind(payload)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        return Ok(None);
    }
    let offer = sqlx::query(
        "SELECT id,rent_paise,deposit_paise,owner_share_bps,daily_late_paise,min_commitment_days,agreement_id,expires_at FROM offers WHERE application_id=$1 AND state='ACCEPTED' ORDER BY version DESC LIMIT 1",
    )
    .bind(application)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(CatalogError::InvalidState)?;
    if offer.get::<chrono::DateTime<chrono::Utc>, _>("expires_at") <= chrono::Utc::now() {
        return Err(CatalogError::OfferExpired);
    }
    let listing: Uuid = sqlx::query_scalar(
        "INSERT INTO listings (application_id,partner_profile_id,category_id) VALUES ($1,$2,$3) RETURNING id",
    )
    .bind(application)
    .bind(row.get::<Uuid, _>("partner_profile_id"))
    .bind(row.get::<Uuid, _>("category_id"))
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO listing_terms (listing_id,revision,rent_paise,deposit_paise,owner_share_bps,daily_late_paise,agreement_id) VALUES ($1,1,$2,$3,$4,$5,$6)",
    )
    .bind(listing)
    .bind(offer.get::<i64, _>("rent_paise"))
    .bind(offer.get::<i64, _>("deposit_paise"))
    .bind(offer.get::<i32, _>("owner_share_bps"))
    .bind(offer.get::<i64, _>("daily_late_paise"))
    .bind(offer.get::<Uuid, _>("agreement_id"))
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO listing_commitments (listing_id,term_no,start_at,end_at,accepted_offer_id) VALUES ($1,1,now(),now()+make_interval(days=>$2),$3)",
    )
    .bind(listing)
    .bind(offer.get::<i32, _>("min_commitment_days"))
    .bind(offer.get::<Uuid, _>("id"))
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE listing_applications SET state='APPROVED' WHERE id=$1")
        .bind(application)
        .execute(&mut *tx)
        .await?;
    let payload = serde_json::json!({"approve":true});
    sqlx::query("INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,'catalog.publication',$2,$3)")
        .bind(reviewer)
        .bind(listing)
        .bind(payload)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Some(listing))
}

/// Lazy expiry (AT-05): request-time check marks elapsed commitments EXPIRED
/// and delists, so a late job cannot admit expired listings.
pub async fn expire_commitments(pool: &PgPool) -> Result<u64, CatalogError> {
    let mut tx = pool.begin().await?;
    sqlx::query(
        "UPDATE listing_commitments SET state='EXPIRED' WHERE state='ACTIVE' AND end_at<=now()",
    )
    .execute(&mut *tx)
    .await?;
    let changed = sqlx::query(
        "UPDATE listings SET publication_state='EXPIRED_DELISTED' WHERE publication_state='ACTIVE' AND NOT EXISTS(SELECT 1 FROM listing_commitments WHERE listing_id=listings.id AND state='ACTIVE')",
    )
    .execute(&mut *tx)
    .await?
    .rows_affected();
    tx.commit().await?;
    Ok(changed)
}

/// Supplier owner renews: old commitment expires and a new one-month term is
/// recorded with linkage to the prior accepted offer (BR-17).
pub async fn renew_commitment(
    pool: &PgPool,
    listing: Uuid,
    actor: Uuid,
) -> Result<(), CatalogError> {
    let mut tx = pool.begin().await?;
    let row = sqlx::query(
        "SELECT c.id,c.term_no,c.accepted_offer_id,l.partner_profile_id FROM listing_commitments c JOIN listings l ON l.id=c.listing_id WHERE c.listing_id=$1 ORDER BY c.term_no DESC LIMIT 1 FOR UPDATE",
    )
    .bind(listing)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        return Err(CatalogError::InvalidState);
    };
    let owner: Option<Uuid> =
        sqlx::query_scalar("SELECT owner_user_id FROM partner_profiles WHERE id=$1")
            .bind(row.get::<Uuid, _>("partner_profile_id"))
            .fetch_one(&mut *tx)
            .await?;
    if owner != Some(actor) {
        return Err(CatalogError::Forbidden);
    }
    sqlx::query("INSERT INTO renewal_requests (commitment_id,actor_user_id,decided_at) VALUES ($1,$2,now())")
        .bind(row.get::<Uuid, _>("id"))
        .bind(actor)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE listing_commitments SET state='EXPIRED',end_at=now() WHERE id=$1")
        .bind(row.get::<Uuid, _>("id"))
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO listing_commitments (listing_id,term_no,start_at,end_at,accepted_offer_id) VALUES ($1,$2,now(),now()+interval '1 month',$3)",
    )
    .bind(listing)
    .bind(row.get::<i32, _>("term_no") + 1)
    .bind(row.get::<Uuid, _>("accepted_offer_id"))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Public catalog: ACTIVE listings whose commitment covers now.
pub async fn catalog(pool: &PgPool) -> Result<Vec<(Uuid, String, i64, i64)>, CatalogError> {
    expire_commitments(pool).await?;
    sqlx::query(
        "SELECT l.id,c.name,t.rent_paise,t.deposit_paise FROM listings l JOIN categories c ON c.id=l.category_id JOIN listing_terms t ON t.listing_id=l.id AND t.revision=1 WHERE l.publication_state='ACTIVE' AND EXISTS(SELECT 1 FROM listing_commitments lc WHERE lc.listing_id=l.id AND lc.state='ACTIVE' AND lc.end_at>now()) ORDER BY l.created_at",
    )
    .fetch_all(pool)
    .await
    .map(|rows| {
        rows.iter()
            .map(|r| {
                (
                    r.get("id"),
                    r.get("name"),
                    r.get("rent_paise"),
                    r.get("deposit_paise"),
                )
            })
            .collect()
    })
    .map_err(CatalogError::Database)
}

/// Public listing detail for the customer site (docs/06): the ACTIVE
/// listing's latest accepted terms, its variants/units and the commitment
/// horizon that bounds bookable dates.
#[derive(Debug, serde::Serialize)]
pub struct ListingDetail {
    pub category: String,
    pub rent_paise: i64,
    pub deposit_paise: i64,
    pub term_revision: i32,
    pub commitment_end: Option<chrono::DateTime<chrono::Utc>>,
    pub units: Vec<ListingUnit>,
}
#[derive(Debug, serde::Serialize)]
pub struct ListingUnit {
    pub unit_id: Uuid,
    pub size_label: String,
}

pub async fn listing_detail(
    pool: &PgPool,
    listing: Uuid,
) -> Result<Option<ListingDetail>, CatalogError> {
    let row = sqlx::query(
        "SELECT c.name AS category,t.rent_paise,t.deposit_paise,t.revision,(SELECT max(lc.end_at) FROM listing_commitments lc WHERE lc.listing_id=l.id AND lc.state='ACTIVE' AND lc.end_at>now()) AS commitment_end FROM listings l JOIN categories c ON c.id=l.category_id JOIN listing_terms t ON t.listing_id=l.id WHERE l.id=$1 AND l.publication_state='ACTIVE' ORDER BY t.revision DESC LIMIT 1",
    )
    .bind(listing)
    .fetch_optional(pool)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let units = sqlx::query(
        "SELECT u.id,v.size_label FROM garment_units u JOIN variants v ON v.id=u.variant_id WHERE v.listing_id=$1 ORDER BY v.size_label,u.serial",
    )
    .bind(listing)
    .fetch_all(pool)
    .await?;
    Ok(Some(ListingDetail {
        category: row.get("category"),
        rent_paise: row.get("rent_paise"),
        deposit_paise: row.get("deposit_paise"),
        term_revision: row.get("revision"),
        commitment_end: row.get("commitment_end"),
        units: units
            .iter()
            .map(|u| ListingUnit {
                unit_id: u.get("id"),
                size_label: u.get("size_label"),
            })
            .collect(),
    }))
}

/// P6 company-owned listing intake: creates a DRAFT listing with
/// ownership='COMPANY', no partner_profile_id/application_id. Publication
/// requires a separate review transition (publication_state DRAFT -> ACTIVE
/// via admin approval) — this function never publishes directly.
pub async fn create_company_listing(
    pool: &PgPool,
    category_id: Uuid,
    design_id: Option<Uuid>,
    intake_reference: Option<&str>,
    actor: Uuid,
) -> Result<Uuid, CatalogError> {
    let mut tx = pool.begin().await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO listings (ownership,partner_profile_id,application_id,category_id,design_id,publication_state,custody_note,intake_reference) VALUES ('COMPANY',NULL,NULL,$1,$2,'DRAFT',$3,$4) RETURNING id",
    )
    .bind(category_id)
    .bind(design_id)
    .bind(intake_reference)
    .bind(intake_reference)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,'catalog.company_listing_intake',$2,$3)",
    )
    .bind(actor)
    .bind(id)
    .bind(serde_json::json!({"category_id":category_id,"design_id":design_id,"intake_reference":intake_reference}))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(id)
}
