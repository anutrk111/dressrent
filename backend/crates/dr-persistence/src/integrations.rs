//! integration_configs rows: every mutation is one transaction that also
//! writes its audit_events row. Audit payloads never carry secret values,
//! URLs or provider responses.
use serde_json::{Value, json};
use sqlx::{PgPool, Row};
use std::collections::BTreeMap;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct StoredConfig {
    pub id: Uuid,
    pub category: String,
    pub provider: String,
    pub environment: String,
    pub settings: BTreeMap<String, String>,
    pub secret_hints: BTreeMap<String, String>,
    pub secret_ciphertext: Option<Vec<u8>>,
    pub secret_nonce: Option<Vec<u8>>,
    pub key_id: Option<String>,
    pub status: String,
    pub enabled: bool,
    pub revision: i64,
    pub verified_revision: Option<i64>,
    pub last_test_at: Option<chrono::DateTime<chrono::Utc>>,
    pub last_test_code: Option<String>,
    pub last_test_message: Option<String>,
    pub testing_started_at: Option<chrono::DateTime<chrono::Utc>>,
    pub created_by: Option<Uuid>,
    pub updated_by: Option<Uuid>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

fn map_row(row: &sqlx::postgres::PgRow) -> StoredConfig {
    StoredConfig {
        id: row.get("id"),
        category: row.get("category"),
        provider: row.get("provider"),
        environment: row.get("environment"),
        settings: serde_json::from_value(row.get::<Value, _>("settings")).unwrap_or_default(),
        secret_hints: serde_json::from_value(row.get::<Value, _>("secret_hints"))
            .unwrap_or_default(),
        secret_ciphertext: row.get("secret_ciphertext"),
        secret_nonce: row.get("secret_nonce"),
        key_id: row.get("key_id"),
        status: row.get("status"),
        enabled: row.get("enabled"),
        revision: row.get("revision"),
        verified_revision: row.get("verified_revision"),
        last_test_at: row.get("last_test_at"),
        last_test_code: row.get("last_test_code"),
        last_test_message: row.get("last_test_message"),
        testing_started_at: row.get("testing_started_at"),
        created_by: row.get("created_by"),
        updated_by: row.get("updated_by"),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    }
}

const COLUMNS: &str = "id,category,provider,environment,settings,secret_hints,secret_ciphertext,secret_nonce,key_id,status,enabled,revision,verified_revision,last_test_at,last_test_code,last_test_message,testing_started_at,created_by,updated_by,created_at,updated_at";

pub async fn list(pool: &PgPool) -> Result<Vec<StoredConfig>, sqlx::Error> {
    let rows = sqlx::query(&format!("SELECT {COLUMNS} FROM integration_configs"))
        .fetch_all(pool)
        .await?;
    Ok(rows.iter().map(map_row).collect())
}

pub async fn get(pool: &PgPool, category: &str) -> Result<Option<StoredConfig>, sqlx::Error> {
    let row = sqlx::query(&format!(
        "SELECT {COLUMNS} FROM integration_configs WHERE category=$1"
    ))
    .bind(category)
    .fetch_optional(pool)
    .await?;
    Ok(row.as_ref().map(map_row))
}

#[derive(Debug)]
pub enum ConfigError<E> {
    NotConfigured,
    RevisionConflict,
    TestInProgress,
    InvalidState,
    NotVerified,
    LiveConfirmationRequired,
    MockNotAllowed,
    Stale,
    Build(E),
    Database(sqlx::Error),
}
impl<E> From<sqlx::Error> for ConfigError<E> {
    fn from(e: sqlx::Error) -> Self {
        ConfigError::Database(e)
    }
}

/// Everything a mutation writes; produced by the `build` closure so
/// decryption/validation/encryption failures abort before any write.
pub struct PreparedConfig {
    pub provider: String,
    pub environment: String,
    pub settings: BTreeMap<String, String>,
    pub secret_hints: BTreeMap<String, String>,
    pub secret_ciphertext: Option<Vec<u8>>,
    pub secret_nonce: Option<Vec<u8>>,
    pub key_id: Option<String>,
    pub changed_settings: Vec<String>,
    pub secrets_replaced: Vec<String>,
    pub secrets_removed: Vec<String>,
}

pub async fn upsert<E>(
    pool: &PgPool,
    category: &str,
    actor: Uuid,
    expected_revision: Option<i64>,
    build: impl FnOnce(Option<&StoredConfig>) -> Result<PreparedConfig, E>,
) -> Result<StoredConfig, ConfigError<E>> {
    let mut tx = pool.begin().await?;
    let row = sqlx::query(&format!(
        "SELECT {COLUMNS} FROM integration_configs WHERE category=$1 FOR UPDATE"
    ))
    .bind(category)
    .fetch_optional(&mut *tx)
    .await?;
    let existing = row.as_ref().map(map_row);
    if expected_revision.is_some() && expected_revision != existing.as_ref().map(|r| r.revision) {
        return Err(ConfigError::RevisionConflict);
    }
    let prepared = build(existing.as_ref()).map_err(ConfigError::Build)?;
    let settings = serde_json::to_value(&prepared.settings).unwrap_or_default();
    let hints = serde_json::to_value(&prepared.secret_hints).unwrap_or_default();
    let (id, revision, event) = match &existing {
        Some(old) => {
            sqlx::query(
                "UPDATE integration_configs SET provider=$2,environment=$3,settings=$4,secret_hints=$5,secret_ciphertext=$6,secret_nonce=$7,key_id=$8,status='CONFIGURED_UNTESTED',enabled=false,revision=revision+1,verified_revision=NULL,last_test_at=NULL,last_test_code=NULL,last_test_message=NULL,testing_started_at=NULL,updated_by=$9,updated_at=now() WHERE category=$1",
            )
            .bind(category)
            .bind(&prepared.provider)
            .bind(&prepared.environment)
            .bind(&settings)
            .bind(&hints)
            .bind(&prepared.secret_ciphertext)
            .bind(&prepared.secret_nonce)
            .bind(&prepared.key_id)
            .bind(actor)
            .execute(&mut *tx)
            .await?;
            (old.id, old.revision + 1, "integrations.update")
        }
        None => {
            let id: Uuid = sqlx::query_scalar(
                "INSERT INTO integration_configs (category,provider,environment,settings,secret_hints,secret_ciphertext,secret_nonce,key_id,status,created_by,updated_by) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,'CONFIGURED_UNTESTED',$9,$9) RETURNING id",
            )
            .bind(category)
            .bind(&prepared.provider)
            .bind(&prepared.environment)
            .bind(&settings)
            .bind(&hints)
            .bind(&prepared.secret_ciphertext)
            .bind(&prepared.secret_nonce)
            .bind(&prepared.key_id)
            .bind(actor)
            .fetch_one(&mut *tx)
            .await?;
            (id, 1, "integrations.create")
        }
    };
    sqlx::query(
        "INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,$2,$3,$4)",
    )
    .bind(actor)
    .bind(event)
    .bind(id)
    .bind(json!({
        "category": category,
        "provider": prepared.provider,
        "environment": prepared.environment,
        "revision": revision,
        "changed_settings": prepared.changed_settings,
        "secrets_replaced": prepared.secrets_replaced,
        "secrets_removed": prepared.secrets_removed,
        "status": "CONFIGURED_UNTESTED",
    }))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    get(pool, category).await?.ok_or(ConfigError::NotConfigured)
}

pub async fn delete(pool: &PgPool, category: &str, actor: Uuid) -> Result<(), ConfigError<()>> {
    let mut tx = pool.begin().await?;
    let row = sqlx::query(&format!(
        "SELECT {COLUMNS} FROM integration_configs WHERE category=$1 FOR UPDATE"
    ))
    .bind(category)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(existing) = row.as_ref().map(map_row) else {
        return Err(ConfigError::NotConfigured);
    };
    sqlx::query("DELETE FROM integration_configs WHERE category=$1")
        .bind(category)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,'integrations.delete',$2,$3)",
    )
    .bind(actor)
    .bind(existing.id)
    .bind(json!({
        "category": category,
        "provider": existing.provider,
        "environment": existing.environment,
        "revision": existing.revision,
    }))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Mark the row TESTING. A second test within 60s of testing_started_at is
/// rejected; a stale TESTING row can be retested.
pub async fn begin_test(
    pool: &PgPool,
    category: &str,
    actor: Uuid,
) -> Result<StoredConfig, ConfigError<()>> {
    let mut tx = pool.begin().await?;
    let row = sqlx::query(&format!(
        "SELECT {COLUMNS} FROM integration_configs WHERE category=$1 FOR UPDATE"
    ))
    .bind(category)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(existing) = row.as_ref().map(map_row) else {
        return Err(ConfigError::NotConfigured);
    };
    if existing.status == "TESTING"
        && existing
            .testing_started_at
            .is_some_and(|t| t > chrono::Utc::now() - chrono::Duration::seconds(60))
    {
        return Err(ConfigError::TestInProgress);
    }
    sqlx::query(
        "UPDATE integration_configs SET status='TESTING',testing_started_at=now(),updated_at=now() WHERE category=$1",
    )
    .bind(category)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,'integrations.test_started',$2,$3)",
    )
    .bind(actor)
    .bind(existing.id)
    .bind(json!({
        "category": category,
        "provider": existing.provider,
        "environment": existing.environment,
        "revision": existing.revision,
    }))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    get(pool, category).await?.ok_or(ConfigError::NotConfigured)
}

/// Apply a probe outcome. If the row changed since the test started the
/// result is stale: the row is left untouched and the audit records it.
pub async fn finish_test(
    pool: &PgPool,
    category: &str,
    actor: Uuid,
    revision_at_start: i64,
    outcome_status: &str,
    outcome_code: &str,
    outcome_message: &str,
) -> Result<StoredConfig, ConfigError<()>> {
    let mut tx = pool.begin().await?;
    let row = sqlx::query(&format!(
        "SELECT {COLUMNS} FROM integration_configs WHERE category=$1 FOR UPDATE"
    ))
    .bind(category)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(existing) = row.as_ref().map(map_row) else {
        return Err(ConfigError::NotConfigured);
    };
    let stale = existing.revision != revision_at_start;
    if stale {
        sqlx::query(
            "INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,'integrations.test',$2,$3)",
        )
        .bind(actor)
        .bind(existing.id)
        .bind(json!({
            "category": category,
            "provider": existing.provider,
            "environment": existing.environment,
            "revision": existing.revision,
            "result_code": outcome_code,
            "stale": true,
        }))
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        return Err(ConfigError::Stale);
    }
    // An enabled row that fails verification can no longer satisfy the
    // enabled-state CHECKs; it is disabled rather than left inconsistent.
    // CONNECTION_VERIFIED (probe-only) counts as a pass for this purpose —
    // it just never sets verified_revision (real flow verification only).
    let auto_disabled = existing.enabled
        && !matches!(
            outcome_status,
            "VERIFIED" | "CONNECTION_VERIFIED" | "FLOW_VERIFIED"
        );
    sqlx::query(
        "UPDATE integration_configs SET status=$2,last_test_at=now(),last_test_code=$3,last_test_message=$4,verified_revision=$5,testing_started_at=NULL,enabled=enabled AND NOT $6,updated_at=now() WHERE category=$1",
    )
    .bind(category)
    .bind(outcome_status)
    .bind(outcome_code)
    .bind(outcome_message)
    .bind(if matches!(outcome_status, "VERIFIED" | "FLOW_VERIFIED") {
        Some(existing.revision)
    } else {
        None
    })
    .bind(auto_disabled)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,'integrations.test',$2,$3)",
    )
    .bind(actor)
    .bind(existing.id)
    .bind(json!({
        "category": category,
        "provider": existing.provider,
        "environment": existing.environment,
        "revision": existing.revision,
        "status": outcome_status,
        "result_code": outcome_code,
        "auto_disabled": auto_disabled,
    }))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    get(pool, category).await?.ok_or(ConfigError::NotConfigured)
}

pub async fn set_enabled(
    pool: &PgPool,
    category: &str,
    actor: Uuid,
    enabled: bool,
    confirm_live: bool,
    release_env: bool,
) -> Result<StoredConfig, ConfigError<()>> {
    let mut tx = pool.begin().await?;
    let row = sqlx::query(&format!(
        "SELECT {COLUMNS} FROM integration_configs WHERE category=$1 FOR UPDATE"
    ))
    .bind(category)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(existing) = row.as_ref().map(map_row) else {
        return Err(ConfigError::NotConfigured);
    };
    if enabled {
        if release_env && existing.provider == "mock" {
            return Err(ConfigError::MockNotAllowed);
        }
        if matches!(existing.status.as_str(), "ERROR" | "TESTING") {
            return Err(ConfigError::InvalidState);
        }
        if existing.environment == "LIVE" {
            if !confirm_live {
                return Err(ConfigError::LiveConfirmationRequired);
            }
            if existing.status != "VERIFIED"
                || existing.verified_revision != Some(existing.revision)
            {
                return Err(ConfigError::NotVerified);
            }
        }
    }
    sqlx::query("UPDATE integration_configs SET enabled=$2,updated_at=now() WHERE category=$1")
        .bind(category)
        .bind(enabled)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,$2,$3,$4)",
    )
    .bind(actor)
    .bind(if enabled {
        "integrations.enable"
    } else {
        "integrations.disable"
    })
    .bind(existing.id)
    .bind(json!({
        "category": category,
        "provider": existing.provider,
        "environment": existing.environment,
        "revision": existing.revision,
        "status": existing.status,
    }))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    get(pool, category).await?.ok_or(ConfigError::NotConfigured)
}

/// Re-encrypt every row still sealed under a non-current key, in one
/// transaction with a single audit row listing the rotated key ids.
pub async fn rotate_key<E>(
    pool: &PgPool,
    current_key_id: &str,
    reencrypt: impl Fn(&StoredConfig) -> Result<(Vec<u8>, Vec<u8>, String), E>,
) -> Result<u32, ConfigError<E>> {
    let mut tx = pool.begin().await?;
    let rows = sqlx::query(&format!(
        "SELECT {COLUMNS} FROM integration_configs WHERE key_id IS NOT NULL AND key_id<>$1 FOR UPDATE"
    ))
    .bind(current_key_id)
    .fetch_all(&mut *tx)
    .await?;
    let mut from_ids = Vec::new();
    let mut count = 0u32;
    for row in &rows {
        let stored = map_row(row);
        let (nonce, ciphertext, key_id) = reencrypt(&stored).map_err(ConfigError::Build)?;
        sqlx::query(
            "UPDATE integration_configs SET secret_nonce=$2,secret_ciphertext=$3,key_id=$4 WHERE id=$1",
        )
        .bind(stored.id)
        .bind(nonce)
        .bind(ciphertext)
        .bind(&key_id)
        .execute(&mut *tx)
        .await?;
        if !from_ids.contains(&stored.key_id.clone().unwrap_or_default()) {
            from_ids.push(stored.key_id.clone().unwrap_or_default());
        }
        count += 1;
    }
    if count > 0 {
        sqlx::query(
            "INSERT INTO audit_events (event_type,aggregate_id,payload) VALUES ('integrations.key_rotated',$1,$2)",
        )
        .bind(rows.first().map(|r| r.get::<Uuid, _>("id")).unwrap_or_default())
        .bind(json!({
            "from_key_ids": from_ids,
            "to_key_id": current_key_id,
            "count": count,
        }))
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(count)
}
