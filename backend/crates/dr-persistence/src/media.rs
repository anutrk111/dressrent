use sqlx::{PgPool, Row};
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
pub enum MediaError {
    #[error("DATABASE_UNAVAILABLE")]
    Database(#[from] sqlx::Error),
    #[error("MEDIA_NOT_FOUND")]
    NotFound,
    #[error("MEDIA_STATE_INVALID")]
    BadState,
}

pub struct MediaAsset {
    pub id: Uuid,
    pub owner: Uuid,
    pub storage_key: String,
    pub classification: String,
    pub state: String,
}

const ALLOWED_MIME: &[&str] = &["image/jpeg", "image/png", "image/webp"];
pub const MAX_UPLOAD_BYTES: usize = 10 * 1024 * 1024;

pub fn purpose_classification(purpose: &str) -> Option<&'static str> {
    match purpose {
        "IDENTITY_DOCUMENT" => Some("IDENTITY"),
        "LISTING_EVIDENCE" | "TRANSFER_EVIDENCE" | "INSPECTION_EVIDENCE" => Some("EVIDENCE"),
        "PROFILE" | "TRYON_INPUT" => Some("PRIVATE"),
        "CATALOG_PUBLIC" => Some("PUBLIC"),
        _ => None,
    }
}

pub fn mime_allowed(mime: &str) -> bool {
    ALLOWED_MIME.contains(&mime)
}

/// Magic-byte sniffing; image re-encode is deferred to the real storage adapter.
pub fn sniff_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if bytes.starts_with(&[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]) {
        Some("image/png")
    } else if bytes.len() > 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

pub async fn create_asset(
    pool: &PgPool,
    owner: Uuid,
    purpose: &str,
    classification: &str,
    declared_mime: &str,
) -> Result<MediaAsset, MediaError> {
    let storage_key = format!(
        "{}/{}/{}",
        classification.to_lowercase(),
        Uuid::new_v4(),
        Uuid::new_v4()
    );
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO media_assets (owner_user_id,purpose,storage_key,classification,declared_mime) VALUES ($1,$2,$3,$4,$5) RETURNING id",
    )
    .bind(owner)
    .bind(purpose)
    .bind(&storage_key)
    .bind(classification)
    .bind(declared_mime)
    .fetch_one(pool)
    .await?;
    Ok(MediaAsset {
        id,
        owner,
        storage_key,
        classification: classification.into(),
        state: "PENDING_UPLOAD".into(),
    })
}

pub async fn get_asset(pool: &PgPool, id: Uuid) -> Result<MediaAsset, MediaError> {
    let row = sqlx::query(
        "SELECT owner_user_id,storage_key,classification,state FROM media_assets WHERE id=$1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or(MediaError::NotFound)?;
    Ok(MediaAsset {
        id,
        owner: row.get("owner_user_id"),
        storage_key: row.get("storage_key"),
        classification: row.get("classification"),
        state: row.get("state"),
    })
}

/// Outcome of a won upload claim: fencing token + the immutable per-attempt
/// storage key the claimant must write to and commit.
pub struct UploadClaim {
    pub token: Uuid,
    pub attempt_key: String,
}

/// Atomically claim the upload slot. Returns the fencing token and attempt
/// key on success; None if another claimant holds it.
/// Reclaims stale UPLOADING claims older than 10 minutes (crash recovery).
/// The attempt key is unique per claim, so a superseded claimant can never
/// overwrite bytes referenced by the asset.
pub async fn claim_upload(pool: &PgPool, id: Uuid) -> Result<Option<UploadClaim>, MediaError> {
    let token = Uuid::new_v4();
    let row = sqlx::query(
        "UPDATE media_assets SET state='UPLOADING',upload_claimed_at=now(),upload_claim_token=$2          WHERE id=$1 AND (state='PENDING_UPLOAD' OR (state='UPLOADING' AND upload_claimed_at < now() - interval '10 minutes'))          RETURNING storage_key",
    )
    .bind(id)
    .bind(token)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|r| {
        let base: String = r.get("storage_key");
        UploadClaim {
            token,
            attempt_key: format!("{base}/{token}"),
        }
    }))
}

/// Release a claim after a failed storage write — token-guarded so a stale
/// claimant cannot release a newer claim.
pub async fn release_upload_claim(pool: &PgPool, id: Uuid, token: Uuid) -> Result<(), MediaError> {
    sqlx::query(
        "UPDATE media_assets SET state='PENDING_UPLOAD',upload_claimed_at=NULL,upload_claim_token=NULL          WHERE id=$1 AND state='UPLOADING' AND upload_claim_token=$2",
    )
    .bind(id)
    .bind(token)
    .execute(pool)
    .await?;
    Ok(())
}

/// Commit an upload: only the current claim token may transition
/// UPLOADING -> UPLOADED, and the asset's storage_key is atomically
/// repointed to this attempt's immutable key.
pub async fn mark_uploaded(
    pool: &PgPool,
    id: Uuid,
    token: Uuid,
    attempt_key: &str,
    detected_mime: &str,
    size: i64,
) -> Result<(), MediaError> {
    let changed = sqlx::query(
        "UPDATE media_assets SET state='UPLOADED',detected_mime=$3,size_bytes=$4,storage_key=$5,          upload_claimed_at=NULL,upload_claim_token=NULL          WHERE id=$1 AND state='UPLOADING' AND upload_claim_token=$2",
    )
    .bind(id)
    .bind(token)
    .bind(detected_mime)
    .bind(size)
    .bind(attempt_key)
    .execute(pool)
    .await?
    .rows_affected();
    match changed {
        1 => Ok(()),
        _ => Err(MediaError::BadState),
    }
}

pub async fn finalize(pool: &PgPool, id: Uuid) -> Result<(), MediaError> {
    // Idempotent: a lost response or retry on an already-FINALIZED asset is
    // a success, not a conflict — finalization is a one-way transition.
    let changed = sqlx::query(
        "UPDATE media_assets SET state='FINALIZED',finalized_at=now() WHERE id=$1 AND state='UPLOADED'",
    )
    .bind(id)
    .execute(pool)
    .await?
    .rows_affected();
    if changed == 1 {
        return Ok(());
    }
    let already: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM media_assets WHERE id=$1 AND state='FINALIZED')",
    )
    .bind(id)
    .fetch_one(pool)
    .await?;
    if already {
        Ok(())
    } else {
        Err(MediaError::BadState)
    }
}
