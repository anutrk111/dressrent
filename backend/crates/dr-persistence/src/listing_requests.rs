use sqlx::{PgPool, Row};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct ListingRequestRow {
    pub id: Uuid,
    pub user_id: Option<Uuid>,
    pub name: String,
    pub phone: String,
    pub city: String,
    pub outfit: String,
    pub size: String,
    pub note: String,
    pub email: Option<String>,
    pub photo_media_id: Option<Uuid>,
    pub photo_ready: bool,
}

pub struct NewListingRequest<'a> {
    pub user_id: Uuid,
    pub name: &'a str,
    pub phone: &'a str,
    pub city: &'a str,
    pub outfit: &'a str,
    pub size: &'a str,
    pub note: &'a str,
    pub email: &'a str,
    pub photo_media_id: Option<Uuid>,
}

pub async fn insert_listing_request(
    pool: &PgPool,
    request: NewListingRequest<'_>,
) -> Result<Uuid, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO listing_requests (user_id, owner_name, phone, city, outfit, size_label, note, email, photo_media_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
         RETURNING id",
    )
    .bind(request.user_id)
    .bind(request.name)
    .bind(request.phone)
    .bind(request.city)
    .bind(request.outfit)
    .bind(request.size)
    .bind(request.note)
    .bind(request.email)
    .bind(request.photo_media_id)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE users SET display_name=$2
         WHERE id=$1 AND (display_name IS NULL OR btrim(display_name)='')",
    )
    .bind(request.user_id)
    .bind(request.name)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(id)
}

pub async fn list_listing_requests(pool: &PgPool) -> Result<Vec<ListingRequestRow>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT r.id, r.user_id, r.owner_name, r.phone, r.city, r.outfit, r.size_label, r.note, r.email, r.photo_media_id,
                (m.state = 'FINALIZED') AS photo_ready
         FROM listing_requests r
         LEFT JOIN media_assets m ON m.id = r.photo_media_id
         ORDER BY r.created_at DESC",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| ListingRequestRow {
            id: row.get("id"),
            user_id: row.get("user_id"),
            name: row.get("owner_name"),
            phone: row.get("phone"),
            city: row.get("city"),
            outfit: row.get("outfit"),
            size: row.get("size_label"),
            note: row.get("note"),
            email: row.get("email"),
            photo_media_id: row.get("photo_media_id"),
            photo_ready: row.get::<Option<bool>, _>("photo_ready").unwrap_or(false),
        })
        .collect())
}
