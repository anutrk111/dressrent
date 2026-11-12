//! Staff account lifecycle: create/promote, edit, password reset,
//! suspend/reactivate and role grants — all escalation-checked.
//! Every mutation is one transaction: row lock, guards, effect and audit
//! event commit or roll back together. Payloads never contain passwords.
use crate::identity;
use serde_json::json;
use sqlx::{PgPool, Postgres, Row, Transaction};
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
pub enum UserAdminError {
    #[error("DATABASE_UNAVAILABLE")]
    Database(#[from] sqlx::Error),
    #[error("FORBIDDEN")]
    Forbidden,
    #[error("ROLE_ESCALATION")]
    Escalation,
    #[error("NOT_FOUND")]
    NotFound,
    #[error("MOBILE_EXISTS_CONFIRM_REQUIRED")]
    MobileExistsConfirmRequired { display_name: Option<String> },
    #[error("USER_ALREADY_STAFF")]
    AlreadyStaff,
    #[error("LOGIN_ID_TAKEN")]
    LoginIdTaken,
    #[error("INVALID_MOBILE")]
    InvalidMobile,
    #[error("INVALID_LOGIN_ID")]
    InvalidLoginId,
    #[error("WEAK_PASSWORD")]
    WeakPassword,
    #[error("UNKNOWN_ROLE")]
    UnknownRole,
    #[error("UNKNOWN_CITY")]
    UnknownCity,
    #[error("SELF_ACTION")]
    SelfAction,
    #[error("LAST_USER_MANAGER")]
    LastUserManager,
}

#[derive(Debug)]
pub struct Grant {
    pub role_key: String,
    pub city_id: Option<Uuid>,
}

#[derive(Debug)]
pub struct NewUser {
    pub mobile: String,
    pub display_name: Option<String>,
    pub login_id: String,
    pub temp_password: String,
    pub grants: Vec<Grant>,
    pub confirm_existing: bool,
}

pub struct CreatedUser {
    pub user_id: Uuid,
    pub promoted: bool,
}

pub enum StatusAction {
    Suspend,
    Reactivate,
}

/// E.164 shape (`+` plus 8–15 digits) so the value matches what the owner
/// types at OTP login — mobile is stored verbatim, never normalised.
fn validate_mobile(raw: &str) -> Result<String, UserAdminError> {
    let m = raw.trim();
    let digits = m.strip_prefix('+').unwrap_or("");
    let ok = (8..=15).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit());
    if ok {
        Ok(m.to_owned())
    } else {
        Err(UserAdminError::InvalidMobile)
    }
}

/// hash_password policy plus: length cap and never equal to the login id
/// (case-insensitive). Returns the Argon2id hash.
fn password_hash_for(login_id: &str, password: &str) -> Result<String, UserAdminError> {
    if password.chars().count() > 128 || password.eq_ignore_ascii_case(login_id) {
        return Err(UserAdminError::WeakPassword);
    }
    identity::hash_password(password).map_err(|_| UserAdminError::WeakPassword)
}

/// Same SQL as access::has_permission, evaluated inside the transaction so
/// guards see the same snapshot as the mutation they protect.
async fn has_perm(
    tx: &mut Transaction<'_, Postgres>,
    user: Uuid,
    permission: &str,
    city: Option<Uuid>,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM role_bindings rb JOIN role_permissions rp ON rp.role_key=rb.role_key WHERE rb.user_id=$1 AND rp.permission_key=$2 AND (rb.city_id IS NULL OR rb.city_id=$3) AND rb.boutique_id IS NULL)",
    )
    .bind(user)
    .bind(permission)
    .bind(city)
    .fetch_one(&mut **tx)
    .await
}

/// True iff the actor personally holds every permission the role grants in
/// the requested city scope — granting can never escalate the grantee past
/// the grantor.
async fn can_grant(
    tx: &mut Transaction<'_, Postgres>,
    actor: Uuid,
    role_key: &str,
    city: Option<Uuid>,
) -> Result<bool, sqlx::Error> {
    let perms: Vec<String> =
        sqlx::query_scalar("SELECT permission_key FROM role_permissions WHERE role_key=$1")
            .bind(role_key)
            .fetch_all(&mut **tx)
            .await?;
    for p in perms {
        if !has_perm(tx, actor, &p, city).await? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The actor must outrank the target: only an is_admin may touch an is_admin,
/// and the actor must be able to grant every binding the target already has.
async fn actor_dominates(
    tx: &mut Transaction<'_, Postgres>,
    actor: Uuid,
    target_is_admin: bool,
    target: Uuid,
) -> Result<bool, sqlx::Error> {
    if target_is_admin {
        let actor_is_admin: bool = sqlx::query_scalar("SELECT is_admin FROM users WHERE id=$1")
            .bind(actor)
            .fetch_one(&mut **tx)
            .await?;
        if !actor_is_admin {
            return Ok(false);
        }
    }
    let bindings: Vec<(String, Option<Uuid>)> =
        sqlx::query("SELECT role_key,city_id FROM role_bindings WHERE user_id=$1")
            .bind(target)
            .fetch_all(&mut **tx)
            .await?
            .iter()
            .map(|r| (r.get("role_key"), r.get("city_id")))
            .collect();
    for (role, city) in bindings {
        if !can_grant(tx, actor, &role, city).await? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Serialised last-manager guard: under the users.manage advisory lock, at
/// least one ACTIVE holder of the permission must remain after the change.
async fn assert_not_last_user_manager(
    tx: &mut Transaction<'_, Postgres>,
    exclude_user: Option<Uuid>,
    exclude_binding: Option<Uuid>,
) -> Result<(), UserAdminError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('users.manage'))")
        .execute(&mut **tx)
        .await?;
    let remaining: i64 = sqlx::query_scalar(
        "SELECT count(DISTINCT rb.user_id) FROM role_bindings rb
         JOIN role_permissions rp ON rp.role_key=rb.role_key AND rp.permission_key='users.manage'
         JOIN users u ON u.id=rb.user_id AND u.status='ACTIVE'
         WHERE rb.user_id IS DISTINCT FROM $1 AND rb.id IS DISTINCT FROM $2",
    )
    .bind(exclude_user)
    .bind(exclude_binding)
    .fetch_one(&mut **tx)
    .await?;
    if remaining == 0 {
        return Err(UserAdminError::LastUserManager);
    }
    Ok(())
}

fn is_login_conflict(e: &sqlx::Error) -> bool {
    match e {
        sqlx::Error::Database(dbe) => {
            dbe.is_unique_violation() && dbe.constraint().is_some_and(|c| c.contains("login_id"))
        }
        _ => false,
    }
}

async fn role_exists(tx: &mut Transaction<'_, Postgres>, role: &str) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM roles WHERE key=$1)")
        .bind(role)
        .fetch_one(&mut **tx)
        .await
}

async fn city_exists(tx: &mut Transaction<'_, Postgres>, city: Uuid) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM cities WHERE id=$1)")
        .bind(city)
        .fetch_one(&mut **tx)
        .await
}

async fn audit(
    tx: &mut Transaction<'_, Postgres>,
    actor: Uuid,
    event: &str,
    aggregate: Uuid,
    payload: serde_json::Value,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO audit_events (actor_id,event_type,aggregate_id,payload) VALUES ($1,$2,$3,$4)",
    )
    .bind(actor)
    .bind(event)
    .bind(aggregate)
    .bind(payload)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Create a staff account, or promote an existing customer mobile after an
/// explicit confirm. `is_admin` is never set here.
pub async fn create_user(
    pool: &PgPool,
    actor: Uuid,
    new: NewUser,
) -> Result<CreatedUser, UserAdminError> {
    let mobile = validate_mobile(&new.mobile)?;
    let login =
        identity::normalize_login_id(&new.login_id).ok_or(UserAdminError::InvalidLoginId)?;
    let hash = password_hash_for(&login, &new.temp_password)?;
    if new.grants.is_empty() {
        return Err(UserAdminError::Forbidden);
    }

    let mut tx = pool.begin().await?;
    for g in &new.grants {
        if !role_exists(&mut tx, &g.role_key).await? {
            return Err(UserAdminError::UnknownRole);
        }
        if let Some(c) = g.city_id
            && !city_exists(&mut tx, c).await?
        {
            return Err(UserAdminError::UnknownCity);
        }
        if !can_grant(&mut tx, actor, &g.role_key, g.city_id).await? {
            return Err(UserAdminError::Escalation);
        }
    }

    // Serialise per-mobile so concurrent creates cannot both pass the
    // exists-check and double-insert.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind(format!("user-mobile:{mobile}"))
        .execute(&mut *tx)
        .await?;

    let existing = sqlx::query(
        "SELECT id,display_name,is_admin,login_id,EXISTS(SELECT 1 FROM role_bindings rb WHERE rb.user_id=users.id) AS has_bindings FROM users WHERE mobile=$1 FOR UPDATE",
    )
    .bind(&mobile)
    .fetch_optional(&mut *tx)
    .await?;

    let (user_id, promoted) = match existing {
        Some(row) => {
            let staff = row.get::<bool, _>("is_admin")
                || row.get::<Option<String>, _>("login_id").is_some()
                || row.get::<bool, _>("has_bindings");
            if staff {
                return Err(UserAdminError::AlreadyStaff);
            }
            if !new.confirm_existing {
                return Err(UserAdminError::MobileExistsConfirmRequired {
                    display_name: row.get("display_name"),
                });
            }
            let id: Uuid = row.get("id");
            sqlx::query(
                "UPDATE users SET display_name=COALESCE($2,display_name),login_id=$3,password_hash=$4,password_updated_at=now(),password_must_change=true WHERE id=$1",
            )
            .bind(id)
            .bind(&new.display_name)
            .bind(&login)
            .bind(&hash)
            .execute(&mut *tx)
            .await
            .map_err(|e| {
                if is_login_conflict(&e) {
                    UserAdminError::LoginIdTaken
                } else {
                    UserAdminError::Database(e)
                }
            })?;
            (id, true)
        }
        None => {
            let id: Uuid = sqlx::query_scalar(
                "INSERT INTO users (mobile,display_name,login_id,password_hash,password_updated_at,password_must_change) VALUES ($1,$2,$3,$4,now(),true) RETURNING id",
            )
            .bind(&mobile)
            .bind(&new.display_name)
            .bind(&login)
            .bind(&hash)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| {
                if is_login_conflict(&e) {
                    UserAdminError::LoginIdTaken
                } else {
                    UserAdminError::Database(e)
                }
            })?;
            (id, false)
        }
    };

    for g in &new.grants {
        sqlx::query(
            "INSERT INTO role_bindings (user_id,role_key,city_id,granted_by) VALUES ($1,$2,$3,$4) ON CONFLICT DO NOTHING",
        )
        .bind(user_id)
        .bind(&g.role_key)
        .bind(g.city_id)
        .bind(actor)
        .execute(&mut *tx)
        .await?;
    }
    let roles: Vec<&str> = new.grants.iter().map(|g| g.role_key.as_str()).collect();
    audit(
        &mut tx,
        actor,
        if promoted {
            "user.promoted"
        } else {
            "user.created"
        },
        user_id,
        json!({"target":user_id,"roles":roles}),
    )
    .await?;
    tx.commit().await?;
    Ok(CreatedUser { user_id, promoted })
}

pub async fn update_user(
    pool: &PgPool,
    actor: Uuid,
    target: Uuid,
    display_name: Option<String>,
    login_id: Option<String>,
) -> Result<(), UserAdminError> {
    let login = match &login_id {
        Some(raw) => Some(identity::normalize_login_id(raw).ok_or(UserAdminError::InvalidLoginId)?),
        None => None,
    };
    let mut tx = pool.begin().await?;
    let row = sqlx::query("SELECT is_admin FROM users WHERE id=$1 FOR UPDATE")
        .bind(target)
        .fetch_optional(&mut *tx)
        .await?;
    let Some(row) = row else {
        return Err(UserAdminError::NotFound);
    };
    if !actor_dominates(&mut tx, actor, row.get("is_admin"), target).await? {
        return Err(UserAdminError::Forbidden);
    }
    let mut fields = Vec::new();
    if display_name.is_some() {
        fields.push("display_name");
    }
    if login.is_some() {
        fields.push("login_id");
    }
    if !fields.is_empty() {
        sqlx::query(
            "UPDATE users SET display_name=COALESCE($2,display_name),login_id=COALESCE($3,login_id) WHERE id=$1",
        )
        .bind(target)
        .bind(&display_name)
        .bind(&login)
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            if is_login_conflict(&e) {
                UserAdminError::LoginIdTaken
            } else {
                UserAdminError::Database(e)
            }
        })?;
    }
    audit(
        &mut tx,
        actor,
        "user.updated",
        target,
        json!({"target":target,"fields":fields}),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Admin-set temporary password: forces a change on next login, clears the
/// login's lockout counter and kills every session of the target.
pub async fn reset_password(
    pool: &PgPool,
    actor: Uuid,
    target: Uuid,
    temp_password: &str,
) -> Result<(), UserAdminError> {
    if actor == target {
        return Err(UserAdminError::SelfAction);
    }
    let mut tx = pool.begin().await?;
    let row = sqlx::query("SELECT is_admin,login_id FROM users WHERE id=$1 FOR UPDATE")
        .bind(target)
        .fetch_optional(&mut *tx)
        .await?;
    let Some(row) = row else {
        return Err(UserAdminError::NotFound);
    };
    if !actor_dominates(&mut tx, actor, row.get("is_admin"), target).await? {
        return Err(UserAdminError::Forbidden);
    }
    let login: Option<String> = row.get("login_id");
    let hash = password_hash_for(login.as_deref().unwrap_or(""), temp_password)?;
    sqlx::query(
        "UPDATE users SET password_hash=$2,password_updated_at=now(),password_must_change=true WHERE id=$1",
    )
    .bind(target)
    .bind(&hash)
    .execute(&mut *tx)
    .await?;
    if let Some(l) = &login {
        sqlx::query("DELETE FROM password_login_attempts WHERE login_id=$1")
            .bind(l)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query(
        "UPDATE sessions SET revoked_at=now(),revoke_reason='PASSWORD_RESET' WHERE user_id=$1 AND revoked_at IS NULL",
    )
    .bind(target)
    .execute(&mut *tx)
    .await?;
    audit(
        &mut tx,
        actor,
        "user.password_reset",
        target,
        json!({"target":target}),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn set_status(
    pool: &PgPool,
    actor: Uuid,
    target: Uuid,
    action: StatusAction,
    reason: Option<String>,
) -> Result<(), UserAdminError> {
    let mut tx = pool.begin().await?;
    let row = sqlx::query("SELECT is_admin,status FROM users WHERE id=$1 FOR UPDATE")
        .bind(target)
        .fetch_optional(&mut *tx)
        .await?;
    let Some(row) = row else {
        return Err(UserAdminError::NotFound);
    };
    if !actor_dominates(&mut tx, actor, row.get("is_admin"), target).await? {
        return Err(UserAdminError::Forbidden);
    }
    match action {
        StatusAction::Suspend => {
            if actor == target {
                return Err(UserAdminError::SelfAction);
            }
            assert_not_last_user_manager(&mut tx, Some(target), None).await?;
            sqlx::query("UPDATE users SET status='SUSPENDED' WHERE id=$1")
                .bind(target)
                .execute(&mut *tx)
                .await?;
            sqlx::query(
                "UPDATE sessions SET revoked_at=now(),revoke_reason='SUSPENDED' WHERE user_id=$1 AND revoked_at IS NULL",
            )
            .bind(target)
            .execute(&mut *tx)
            .await?;
            audit(
                &mut tx,
                actor,
                "user.suspended",
                target,
                json!({"target":target,"reason":reason}),
            )
            .await?;
        }
        StatusAction::Reactivate => {
            sqlx::query("UPDATE users SET status='ACTIVE' WHERE id=$1")
                .bind(target)
                .execute(&mut *tx)
                .await?;
            audit(
                &mut tx,
                actor,
                "user.reactivated",
                target,
                json!({"target":target}),
            )
            .await?;
        }
    }
    tx.commit().await?;
    Ok(())
}

/// Grant one role binding; the actor must hold every permission it confers.
pub async fn grant_role(
    pool: &PgPool,
    actor: Uuid,
    target: Uuid,
    role_key: &str,
    city: Option<Uuid>,
    reason: Option<&str>,
) -> Result<Uuid, UserAdminError> {
    let mut tx = pool.begin().await?;
    if !role_exists(&mut tx, role_key).await? {
        return Err(UserAdminError::UnknownRole);
    }
    if let Some(c) = city
        && !city_exists(&mut tx, c).await?
    {
        return Err(UserAdminError::UnknownCity);
    }
    let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users WHERE id=$1)")
        .bind(target)
        .fetch_one(&mut *tx)
        .await?;
    if !exists {
        return Err(UserAdminError::NotFound);
    }
    if !can_grant(&mut tx, actor, role_key, city).await? {
        return Err(UserAdminError::Escalation);
    }
    let binding: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO role_bindings (user_id,role_key,city_id,granted_by) VALUES ($1,$2,$3,$4) ON CONFLICT DO NOTHING RETURNING id",
    )
    .bind(target)
    .bind(role_key)
    .bind(city)
    .bind(actor)
    .fetch_optional(&mut *tx)
    .await?;
    let binding = match binding {
        Some(id) => id,
        None => sqlx::query_scalar(
            "SELECT id FROM role_bindings WHERE user_id=$1 AND role_key=$2 AND city_id IS NOT DISTINCT FROM $3 AND boutique_id IS NULL",
        )
        .bind(target)
        .bind(role_key)
        .bind(city)
        .fetch_one(&mut *tx)
        .await?,
    };
    audit(
        &mut tx,
        actor,
        "role.granted",
        binding,
        json!({"target":target,"role_key":role_key,"city_id":city,"binding_id":binding,"reason":reason}),
    )
    .await?;
    tx.commit().await?;
    Ok(binding)
}

/// Revoke one binding by id. An actor cannot strip their own users.manage
/// grant, and the last ACTIVE manager can never be removed.
pub async fn revoke_binding(
    pool: &PgPool,
    actor: Uuid,
    binding_id: Uuid,
    reason: Option<&str>,
) -> Result<(), UserAdminError> {
    let mut tx = pool.begin().await?;
    let row =
        sqlx::query("SELECT user_id,role_key,city_id FROM role_bindings WHERE id=$1 FOR UPDATE")
            .bind(binding_id)
            .fetch_optional(&mut *tx)
            .await?;
    let Some(row) = row else {
        return Err(UserAdminError::NotFound);
    };
    let user: Uuid = row.get("user_id");
    let role: String = row.get("role_key");
    let city: Option<Uuid> = row.get("city_id");
    // The actor must outrank the target, not merely the grant: a non-is_admin
    // holder of ADMIN must not be able to strip a super admin's binding.
    let target = sqlx::query("SELECT is_admin FROM users WHERE id=$1 FOR UPDATE")
        .bind(user)
        .fetch_optional(&mut *tx)
        .await?;
    let Some(target) = target else {
        return Err(UserAdminError::NotFound);
    };
    if !actor_dominates(&mut tx, actor, target.get("is_admin"), user).await? {
        return Err(UserAdminError::Forbidden);
    }
    if !can_grant(&mut tx, actor, &role, city).await? {
        return Err(UserAdminError::Escalation);
    }
    if user == actor {
        let carries_manage: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM role_permissions WHERE role_key=$1 AND permission_key='users.manage')",
        )
        .bind(&role)
        .fetch_one(&mut *tx)
        .await?;
        if carries_manage {
            return Err(UserAdminError::SelfAction);
        }
    }
    assert_not_last_user_manager(&mut tx, None, Some(binding_id)).await?;
    sqlx::query("DELETE FROM role_bindings WHERE id=$1")
        .bind(binding_id)
        .execute(&mut *tx)
        .await?;
    audit(
        &mut tx,
        actor,
        "role.revoked",
        binding_id,
        json!({"target":user,"role_key":role,"city_id":city,"binding_id":binding_id,"reason":reason}),
    )
    .await?;
    tx.commit().await?;
    Ok(())
}
