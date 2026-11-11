use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

// ---------- catalog ----------

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Category {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    #[sqlx(rename = "category_type")]
    pub category_type: String,
    pub icon_url: Option<String>,
    pub banner_url: Option<String>,
    pub display_badge: Option<String>,
    pub display_order: i32,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Outfit {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub sku_code: String,
    pub description: Option<String>,
    pub fabric: Option<String>,
    pub color_primary: Option<String>,
    pub gender: String,
    pub rental_price_4day_paise: i64,
    pub rental_price_8day_paise: i64,
    pub retail_price_paise: i64,
    pub security_deposit_paise: i64,
    pub is_featured: bool,
    pub status: String,
    pub category_id: Uuid,
    pub category_name: Option<String>,
    pub category_slug: Option<String>,
    #[serde(skip)]
    pub designer_id: Option<Uuid>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct OutfitImage {
    pub image_url: String,
    pub sort_order: i32,
    pub is_thumbnail: bool,
}

#[derive(Debug, Serialize)]
pub struct ProductDetail {
    #[serde(flatten)]
    pub outfit: Outfit,
    pub images: Vec<OutfitImage>,
    pub available_sizes: Vec<String>,
    pub occasions: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct CatalogQuery {
    pub category: Option<String>,
    pub size: Option<String>,
    pub color: Option<String>,
    pub q: Option<String>,
    pub max_price_paise: Option<i64>,
    pub sort: Option<String>,
    pub featured: Option<bool>,
}

// ---------- orders ----------

#[derive(Debug, Deserialize)]
pub struct OrderItemIn {
    pub outfit_id: Uuid,
    pub size: String,
    pub quantity: Option<i32>,
}

#[derive(Debug, Deserialize)]
pub struct CreateOrder {
    pub customer_name: String,
    pub phone: String,
    pub email: Option<String>,
    pub address: String,
    pub city: String,
    pub state: Option<String>,
    pub pincode: Option<String>,
    pub event_date: NaiveDate,
    pub rental_days: i32,
    pub items: Vec<OrderItemIn>,
    pub payment_method: Option<String>,
    pub coupon_code: Option<String>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct OrderRow {
    pub id: Uuid,
    pub order_number: String,
    pub customer_name: Option<String>,
    pub phone: Option<String>,
    pub subtotal_rental_paise: i64,
    pub security_deposit_total_paise: i64,
    pub discount_paise: i64,
    pub delivery_fee_paise: i64,
    pub grand_total_paise: i64,
    pub payment_method: String,
    pub payment_status: String,
    pub order_status: String,
    pub address: Option<String>,
    pub city: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct BookingRow {
    pub id: Uuid,
    pub outfit_id: Uuid,
    pub outfit_name: String,
    pub size_label: String,
    pub event_date: NaiveDate,
    pub dispatch_date: NaiveDate,
    pub delivery_date: NaiveDate,
    pub return_pickup_date: NaiveDate,
    pub booking_status: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize)]
pub struct OrderDetail {
    #[serde(flatten)]
    pub order: OrderRow,
    pub items: Vec<BookingRow>,
    pub deposits: Vec<DepositRow>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct DepositRow {
    pub id: Uuid,
    pub order_id: Uuid,
    pub booking_id: Uuid,
    pub amount_held_paise: i64,
    pub damage_deductions_paise: i64,
    pub late_delay_deductions_paise: i64,
    pub amount_refunded_paise: i64,
    pub deduction_reason: Option<String>,
    pub refund_status: String,
    pub refund_mode: Option<String>,
    pub refunded_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

// ---------- admin ----------

#[derive(Debug, Deserialize)]
pub struct AdminLogin {
    pub login_id: String,
    pub password: String,
}

#[derive(Debug, Serialize)]
pub struct AdminLoginResponse {
    pub token: String,
    pub expires_at: i64,
}

#[derive(Debug, Deserialize)]
pub struct AdminProductIn {
    pub name: String,
    pub category_slug: String,
    pub sku_code: Option<String>,
    pub description: Option<String>,
    pub fabric: Option<String>,
    pub color_primary: Option<String>,
    pub gender: Option<String>,
    pub rental_price_4day_paise: i64,
    pub rental_price_8day_paise: Option<i64>,
    pub retail_price_paise: i64,
    pub security_deposit_paise: i64,
    pub is_featured: Option<bool>,
    pub image_urls: Vec<String>,
    pub sizes: Vec<AdminSizeIn>,
    pub occasions: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
pub struct AdminSizeIn {
    pub size_label: String,
    pub inventory: Option<i32>,
}

#[derive(Debug, Deserialize)]
pub struct StatusUpdate {
    pub status: String,
}

#[derive(Debug, Deserialize)]
pub struct DepositSettle {
    pub refund_status: String, // FULL_REFUND | PARTIAL_REFUND | FORFEITED
    pub damage_deductions_paise: Option<i64>,
    pub late_delay_deductions_paise: Option<i64>,
    pub deduction_reason: Option<String>,
    pub refund_mode: Option<String>,
    pub deductions: Option<Vec<DeductionLine>>,
}

#[derive(Debug, Deserialize)]
pub struct DeductionLine {
    pub kind: String, // "damage" | "late"
    pub amount_paise: i64,
    pub label: Option<String>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct DashboardKpis {
    pub active_rentals: i64,
    pub orders_total: i64,
    pub revenue_paise: i64,
    pub deposits_held_paise: i64,
    pub pending_pickups: i64,
    pub published_products: i64,
    pub inventory_units: i64,
}
