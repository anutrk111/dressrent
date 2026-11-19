use chrono::NaiveDate;
use sqlx::{PgPool, Row};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct DressBookingRow {
    pub id: Uuid,
    pub dress_id: String,
    pub name: String,
    pub size: String,
    pub qty: i32,
    pub start_date: String,
    pub end_date: String,
    pub source: String,
}

pub async fn insert_dress_booking(
    pool: &PgPool,
    dress_id: &str,
    name: &str,
    size: &str,
    qty: i32,
    start: NaiveDate,
    end: NaiveDate,
    source: &str,
) -> Result<Uuid, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO dress_bookings (dress_id, name, size_label, qty, start_date, end_date, source)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         RETURNING id",
    )
    .bind(dress_id)
    .bind(name)
    .bind(size)
    .bind(qty)
    .bind(start)
    .bind(end)
    .bind(source)
    .fetch_one(pool)
    .await
}

pub async fn list_dress_bookings(pool: &PgPool) -> Result<Vec<DressBookingRow>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT id, dress_id, name, size_label, qty, start_date::text, end_date::text, source
         FROM dress_bookings
         ORDER BY start_date, created_at",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| DressBookingRow {
            id: row.get("id"),
            dress_id: row.get("dress_id"),
            name: row.get("name"),
            size: row.get("size_label"),
            qty: row.get("qty"),
            start_date: row.get("start_date"),
            end_date: row.get("end_date"),
            source: row.get("source"),
        })
        .collect())
}
