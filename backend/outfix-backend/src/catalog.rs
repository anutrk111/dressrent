use crate::error::{ApiError, ApiResult};
use crate::models::{CatalogQuery, Category, Outfit, OutfitImage, ProductDetail};
use axum::{
    extract::{Path, Query, State},
    Json,
};
use chrono::Utc;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

const OUTFIT_COLS: &str = "o.id,o.name,o.slug,o.sku_code,o.description,o.fabric,o.color_primary,o.gender,
    o.rental_price_4day_paise,o.rental_price_8day_paise,o.retail_price_paise,o.security_deposit_paise,
    o.is_featured,o.status,o.category_id,c.name AS category_name,c.slug AS category_slug,o.designer_id";

fn outfit_from_row(r: sqlx::postgres::PgRow) -> Outfit {
    Outfit {
        id: r.get("id"),
        name: r.get("name"),
        slug: r.get("slug"),
        sku_code: r.get("sku_code"),
        description: r.get("description"),
        fabric: r.get("fabric"),
        color_primary: r.get("color_primary"),
        gender: r.get("gender"),
        rental_price_4day_paise: r.get("rental_price_4day_paise"),
        rental_price_8day_paise: r.get("rental_price_8day_paise"),
        retail_price_paise: r.get("retail_price_paise"),
        security_deposit_paise: r.get("security_deposit_paise"),
        is_featured: r.get("is_featured"),
        status: r.get("status"),
        category_id: r.get("category_id"),
        category_name: r.get("category_name"),
        category_slug: r.get("category_slug"),
        designer_id: r.get("designer_id"),
    }
}

use sqlx::Row;

pub async fn categories(State(pool): State<PgPool>) -> ApiResult<Json<serde_json::Value>> {
    let rows: Vec<Category> = sqlx::query_as(
        "SELECT id,name,slug,category_type,icon_url,banner_url,display_badge,display_order
         FROM categories WHERE is_active ORDER BY display_order,name",
    )
    .fetch_all(&pool)
    .await?;
    Ok(Json(json!({"categories": rows})))
}

pub async fn catalog(
    State(pool): State<PgPool>,
    Query(q): Query<CatalogQuery>,
) -> ApiResult<Json<serde_json::Value>> {
    let mut sql = format!(
        "SELECT {OUTFIT_COLS} FROM outfits o JOIN categories c ON c.id=o.category_id
         WHERE o.status='PUBLISHED'"
    );
    let mut binds: Vec<String> = Vec::new();
    let mut push = |cond: &str, val: String| {
        sql.push_str(&format!(" AND {cond}"));
        binds.push(val);
    };
    if let Some(c) = &q.category {
        push("(c.slug=$X OR c.name=$X)", c.clone());
    }
    if let Some(s) = &q.size {
        push("EXISTS(SELECT 1 FROM inventory_units iu WHERE iu.outfit_id=o.id AND iu.size_label=$X AND iu.lifecycle_status='AVAILABLE')", s.clone());
    }
    if let Some(color) = &q.color {
        push("lower(o.color_primary)=lower($X)", color.clone());
    }
    if let Some(needle) = &q.q {
        push(
            "(o.name ILIKE '%'||$X||'%' OR o.description ILIKE '%'||$X||'%')",
            needle.clone(),
        );
    }
    if let Some(maxp) = q.max_price_paise {
        sql.push_str(&format!(" AND o.rental_price_4day_paise<={maxp}"));
    }
    if q.featured == Some(true) {
        sql.push_str(" AND o.is_featured");
    }
    let order_by = match q.sort.as_deref() {
        Some("price_asc") => "o.rental_price_4day_paise ASC,o.is_featured DESC",
        Some("price_desc") => "o.rental_price_4day_paise DESC,o.is_featured DESC",
        Some("name") => "o.name ASC",
        _ => "o.is_featured DESC,o.created_at DESC",
    };
    sql.push_str(&format!(" ORDER BY {order_by} LIMIT 200"));

    // Replace $X placeholders sequentially with $1..$n via simple rebuild
    let mut final_sql = String::new();
    let mut idx = 0usize;
    let mut chars = sql.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '$' && chars.peek() == Some(&'X') {
            chars.next();
            idx += 1;
            final_sql.push_str(&format!("${idx}"));
        } else {
            final_sql.push(ch);
        }
    }

    let mut query = sqlx::query(&final_sql);
    for b in &binds {
        query = query.bind(b.as_str());
    }
    let rows = query.fetch_all(&pool).await?;
    let outfits: Vec<Outfit> = rows.into_iter().map(outfit_from_row).collect();

    // Attach thumbnail + available sizes per outfit
    let mut out = Vec::new();
    for o in outfits {
        let thumb: Option<String> = sqlx::query_scalar(
            "SELECT image_url FROM outfit_images WHERE outfit_id=$1 ORDER BY sort_order LIMIT 1",
        )
        .bind(o.id)
        .fetch_optional(&pool)
        .await?
        .flatten();
        let sizes: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT size_label FROM inventory_units WHERE outfit_id=$1 AND lifecycle_status='AVAILABLE' ORDER BY size_label",
        )
        .bind(o.id)
        .fetch_all(&pool)
        .await?;
        out.push(json!({
            "id": o.id, "name": o.name, "slug": o.slug, "sku_code": o.sku_code,
            "description": o.description, "fabric": o.fabric, "color_primary": o.color_primary,
            "gender": o.gender,
            "rental_price_4day_paise": o.rental_price_4day_paise,
            "rental_price_8day_paise": o.rental_price_8day_paise,
            "retail_price_paise": o.retail_price_paise,
            "security_deposit_paise": o.security_deposit_paise,
            "is_featured": o.is_featured, "category_name": o.category_name,
            "category_slug": o.category_slug, "thumbnail": thumb, "available_sizes": sizes,
        }));
    }
    Ok(Json(json!({"products": out, "count": out.len()})))
}

pub async fn product_detail(
    State(pool): State<PgPool>,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<ProductDetail>> {
    let row = sqlx::query(&format!(
        "SELECT {OUTFIT_COLS} FROM outfits o JOIN categories c ON c.id=o.category_id WHERE o.id=$1"
    ))
    .bind(id)
    .fetch_optional(&pool)
    .await?
    .ok_or_else(ApiError::not_found)?;
    let outfit = outfit_from_row(row);
    let images: Vec<OutfitImage> = sqlx::query_as(
        "SELECT image_url,sort_order,is_thumbnail FROM outfit_images WHERE outfit_id=$1 ORDER BY sort_order",
    )
    .bind(id)
    .fetch_all(&pool)
    .await?;
    let available_sizes: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT size_label FROM inventory_units WHERE outfit_id=$1 AND lifecycle_status='AVAILABLE' ORDER BY size_label",
    )
    .bind(id)
    .fetch_all(&pool)
    .await?;
    Ok(Json(ProductDetail {
        outfit,
        images,
        available_sizes,
        occasions: vec![],
    }))
}

pub async fn product_reviews(
    State(pool): State<PgPool>,
    Path(slug): Path<String>,
) -> ApiResult<Json<serde_json::Value>> {
    let outfit_id: Option<Uuid> = sqlx::query_scalar("SELECT id FROM outfits WHERE slug=$1")
        .bind(&slug)
        .fetch_optional(&pool)
        .await?;
    let outfit_id = outfit_id.ok_or_else(ApiError::not_found)?;
    let rows = sqlx::query(
        "SELECT rating,review_title,review_body,occasion_type,fit_feedback,created_at
         FROM reviews WHERE outfit_id=$1 AND is_published ORDER BY created_at DESC LIMIT 50",
    )
    .bind(outfit_id)
    .fetch_all(&pool)
    .await?;
    let avg: Option<f64> = sqlx::query_scalar(
        "SELECT avg(rating)::float FROM reviews WHERE outfit_id=$1 AND is_published",
    )
    .bind(outfit_id)
    .fetch_one(&pool)
    .await?;
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM reviews WHERE outfit_id=$1 AND is_published")
            .bind(outfit_id)
            .fetch_one(&pool)
            .await?;
    let items: Vec<serde_json::Value> = rows.iter().map(|r| json!({
        "rating": r.get::<i32,_>("rating"), "title": r.get::<Option<String>,_>("review_title"),
        "body": r.get::<Option<String>,_>("review_body"), "occasion": r.get::<Option<String>,_>("occasion_type"),
        "fit": r.get::<Option<String>,_>("fit_feedback"), "at": r.get::<chrono::DateTime<Utc>,_>("created_at"),
    })).collect();
    Ok(Json(
        json!({"reviews": items, "avg_rating": avg, "count": count}),
    ))
}

pub async fn product_by_slug(
    State(pool): State<PgPool>,
    Path(slug): Path<String>,
) -> ApiResult<Json<ProductDetail>> {
    let id: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM outfits WHERE slug=$1 AND status='PUBLISHED'")
            .bind(&slug)
            .fetch_optional(&pool)
            .await?;
    match id {
        Some(id) => product_detail(State(pool), Path(id)).await,
        None => Err(ApiError::not_found()),
    }
}
