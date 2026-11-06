use sqlx::PgPool;
use uuid::Uuid;

/// Role-permission check composed with city and boutique scope. A binding with
/// NULL scope fields is global. Server-side authorization only.
pub async fn has_permission(
    pool: &PgPool,
    user: Uuid,
    permission: &str,
    city: Option<Uuid>,
    boutique: Option<Uuid>,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM role_bindings rb JOIN role_permissions rp ON rp.role_key=rb.role_key WHERE rb.user_id=$1 AND rp.permission_key=$2 AND (rb.city_id IS NULL OR rb.city_id=$3) AND (rb.boutique_id IS NULL OR rb.boutique_id=$4))",
    )
    .bind(user)
    .bind(permission)
    .bind(city)
    .bind(boutique)
    .fetch_one(pool)
    .await
}

/// Active (not revoked) membership scopes for a user inside one boutique.
pub async fn membership_scopes(
    pool: &PgPool,
    user: Uuid,
    boutique: Uuid,
) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT scopes FROM boutique_memberships WHERE user_id=$1 AND boutique_id=$2 AND revoked_at IS NULL",
    )
    .bind(user)
    .bind(boutique)
    .fetch_optional(pool)
    .await
    .map(|row: Option<Vec<String>>| row.unwrap_or_default())
}

pub async fn is_boutique_owner(
    pool: &PgPool,
    user: Uuid,
    boutique: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM boutiques b JOIN partner_profiles p ON p.id=b.partner_profile_id WHERE b.id=$1 AND p.owner_user_id=$2)",
    )
    .bind(boutique)
    .bind(user)
    .fetch_one(pool)
    .await
}

pub async fn effective_permissions(pool: &PgPool, user: Uuid) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT DISTINCT rp.permission_key FROM role_bindings rb JOIN role_permissions rp ON rp.role_key=rb.role_key WHERE rb.user_id=$1",
    )
    .bind(user)
    .fetch_all(pool)
    .await
}

/// Grant membership scopes, or revoke when `scopes` is empty. Old actions
/// remain attributable: revocation updates revoked_at, never deletes.
pub async fn assign_membership(
    pool: &PgPool,
    boutique: Uuid,
    user: Uuid,
    scopes: &[String],
    granted_by: Uuid,
) -> Result<Uuid, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let id: Uuid = if scopes.is_empty() {
        sqlx::query_scalar(
            "UPDATE boutique_memberships SET revoked_at=now() WHERE boutique_id=$1 AND user_id=$2 AND revoked_at IS NULL RETURNING id",
        )
        .bind(boutique)
        .bind(user)
        .fetch_optional(&mut *tx)
        .await?
        .unwrap_or_default()
    } else {
        sqlx::query_scalar(
            "INSERT INTO boutique_memberships (boutique_id,user_id,scopes,granted_by) VALUES ($1,$2,$3,$4) ON CONFLICT (boutique_id,user_id) DO UPDATE SET scopes=EXCLUDED.scopes,granted_by=EXCLUDED.granted_by,revoked_at=NULL RETURNING id",
        )
        .bind(boutique)
        .bind(user)
        .bind(scopes)
        .bind(granted_by)
        .fetch_one(&mut *tx)
        .await?
    };
    sqlx::query("INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,'access.membership',$2,$3)")
        .bind(granted_by)
        .bind(if id.is_nil() { Uuid::new_v4() } else { id })
        .bind(serde_json::json!({"boutique_id":boutique,"member_user_id":user,"scopes":scopes}))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(id)
}
