//! Admin analytics: live set-based reads over the OLTP schema. All ranges
//! and buckets are Asia/Kolkata; money is bigint paise (Option so the API
//! layer can null it out without changing the query).
//!
//! Bind convention for every query here: $1=window start, $2=window end,
//! $3=city uuid (or null), $4=unassigned-only flag, $5+=query extras.
use sqlx::{PgPool, Row};
use uuid::Uuid;

const IST_SECS: i64 = 5 * 3600 + 30 * 60;
const MAX_RANGE_DAYS: i64 = 366;
const DAY_BUCKET_DAYS: i64 = 92;

#[derive(Debug, thiserror::Error)]
pub enum AnalyticsError {
    #[error("DATABASE_UNAVAILABLE")]
    Database(#[from] sqlx::Error),
    #[error("INVALID_RANGE")]
    InvalidRange,
}

#[derive(Debug, Clone, Copy)]
pub enum Bucket {
    Day,
    Week,
}
impl Bucket {
    pub fn key(self) -> &'static str {
        match self {
            Bucket::Day => "day",
            Bucket::Week => "week",
        }
    }
    fn days(self) -> i64 {
        match self {
            Bucket::Day => 1,
            Bucket::Week => 7,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Window {
    pub start: chrono::DateTime<chrono::Utc>,
    pub end: chrono::DateTime<chrono::Utc>,
    pub bucket: Bucket,
}
impl Window {
    /// The immediately preceding window of equal length.
    pub fn previous(&self) -> Window {
        let len = self.end - self.start;
        Window {
            start: self.start - len,
            end: self.start,
            bucket: self.bucket,
        }
    }
}

/// `from`/`to` are IST calendar dates `YYYY-MM-DD`; the range is
/// `[from 00:00 IST, (to+1) 00:00 IST)` — `to` inclusive, max 366 days.
pub fn parse_window(from: &str, to: &str) -> Result<Window, AnalyticsError> {
    let f = chrono::NaiveDate::parse_from_str(from, "%Y-%m-%d")
        .map_err(|_| AnalyticsError::InvalidRange)?;
    let t = chrono::NaiveDate::parse_from_str(to, "%Y-%m-%d")
        .map_err(|_| AnalyticsError::InvalidRange)?;
    let days = (t - f).num_days() + 1;
    if t < f || days > MAX_RANGE_DAYS {
        return Err(AnalyticsError::InvalidRange);
    }
    let start = f.and_hms_opt(0, 0, 0).unwrap().and_utc() - chrono::Duration::seconds(IST_SECS);
    let end = t.and_hms_opt(0, 0, 0).unwrap().and_utc() + chrono::Duration::days(1)
        - chrono::Duration::seconds(IST_SECS);
    Ok(Window {
        start,
        end,
        bucket: if days <= DAY_BUCKET_DAYS {
            Bucket::Day
        } else {
            Bucket::Week
        },
    })
}

#[derive(Debug, Clone, Copy)]
pub enum CityFilter {
    All,
    City(Uuid),
    Unassigned,
}
/// Bind pair for the shared city predicate: (city uuid | null, unassigned flag).
fn city_args(city: &CityFilter) -> (Option<Uuid>, bool) {
    match city {
        CityFilter::All => (None, false),
        CityFilter::City(c) => (Some(*c), false),
        CityFilter::Unassigned => (None, true),
    }
}

/// Item→city join fragment (order_items → delivery visit → slot → city).
const ITEM_JOIN: &str = "LEFT JOIN visits v ON v.id=oi.delivery_visit_id LEFT JOIN slot_instances si ON si.id=v.slot_id";
/// City predicate over that join ($3=city, $4=unassigned).
const ITEM_PRED: &str = "(($3::uuid IS NOT NULL AND si.city_id=$3) OR ($4::bool AND si.city_id IS NULL) OR ($3::uuid IS NULL AND NOT $4::bool))";
/// Order-level: an order belongs to a city/unassigned if ANY of its items do.
const ORDER_PRED: &str = "EXISTS(SELECT 1 FROM order_items oi2 LEFT JOIN visits v2 ON v2.id=oi2.delivery_visit_id LEFT JOIN slot_instances si2 ON si2.id=v2.slot_id WHERE oi2.order_id=orders.id AND (($3::uuid IS NOT NULL AND si2.city_id=$3) OR ($4::bool AND si2.city_id IS NULL) OR ($3::uuid IS NULL AND NOT $4::bool)))";

/// Zero-filled IST bucket series as a SQL fragment:
/// `b` = bucket start (timestamptz, IST-aligned), label YYYY-MM-DD.
/// Uses binds $1,$2 (window), $5 (bucket key), $6 (step days).
const BUCKETS_CTE: &str = "buckets AS (SELECT generate_series($1::timestamptz, $2::timestamptz - interval '1 second', make_interval(days=>$6::int)) AS b)";
const BUCKET_LABEL: &str = "to_char(b.b AT TIME ZONE 'Asia/Kolkata','YYYY-MM-DD')";

fn bk(ts: &str) -> String {
    format!("date_trunc($5, {ts} AT TIME ZONE 'Asia/Kolkata')")
}

macro_rules! q {
    ($sql:expr, $w:expr, $c:expr, $u:expr) => {
        sqlx::query($sql)
            .bind($w.start)
            .bind($w.end)
            .bind($c)
            .bind($u)
    };
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct OverviewKpis {
    pub bookings: i64,
    pub items: i64,
    pub captured: Option<i64>,
    pub refunded: Option<i64>,
    pub refunds_pending_count: i64,
    pub refunds_pending: Option<i64>,
    pub net: Option<i64>,
    pub company_revenue: Option<i64>,
    pub aov: Option<i64>,
    pub cancellation_rate: Option<f64>,
    pub utilization_pct: Option<f64>,
}

#[derive(Debug, Clone, serde::Serialize, utoipa::ToSchema)]
pub struct RevenuePoint {
    pub bucket: String,
    pub captured: Option<i64>,
    pub refunded: Option<i64>,
    pub net: Option<i64>,
    pub rent: Option<i64>,
    pub deposit: Option<i64>,
    pub company_revenue: Option<i64>,
    pub payouts: Option<i64>,
}
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct RevenueReport {
    pub totals: RevenuePoint,
    pub series: Vec<RevenuePoint>,
}

#[derive(Debug, Clone, serde::Serialize, utoipa::ToSchema)]
pub struct BookingPoint {
    pub bucket: String,
    pub bookings: i64,
    pub items: i64,
    pub cancellations: i64,
}
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct KeyCount {
    pub key: String,
    pub count: i64,
}
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct BookingsReport {
    pub totals: BookingPoint,
    pub series: Vec<BookingPoint>,
    pub by_state: Vec<KeyCount>,
    pub by_category: Vec<KeyCount>,
    pub avg_lead_days: Option<f64>,
    pub avg_rental_days: Option<f64>,
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct SlotCapacity {
    pub kind: String,
    pub capacity: i64,
    pub confirmed: i64,
    pub pct: Option<f64>,
}
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct ListingRow {
    pub listing_id: Uuid,
    pub category: Option<String>,
    pub items: Option<i64>,
    pub rent: Option<i64>,
    pub created_at: Option<chrono::DateTime<chrono::Utc>>,
}
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct InventoryReport {
    pub utilization_pct: Option<f64>,
    pub readiness_mix: Vec<KeyCount>,
    pub custody_mix: Vec<KeyCount>,
    pub slot_capacity: Vec<SlotCapacity>,
    pub top_listings: Vec<ListingRow>,
    pub idle_listings: Vec<ListingRow>,
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct FunnelStage {
    pub key: String,
    pub label: String,
    pub count: i64,
    pub distinct_users: i64,
}
#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct FunnelReport {
    pub stages: Vec<FunnelStage>,
    pub hold_expiry_rate: Option<f64>,
    pub tryon_sessions: i64,
}

#[derive(Debug, serde::Serialize, utoipa::ToSchema)]
pub struct PartnerRow {
    pub partner_id: Uuid,
    pub display_name: String,
    pub kind: String,
    pub active_listings: i64,
    pub items_booked: i64,
    pub rent_gmv: Option<i64>,
    pub owner_share: Option<i64>,
    pub payouts_completed: Option<i64>,
    pub open_payable: Option<i64>,
}

pub async fn overview(
    pool: &PgPool,
    w: &Window,
    city: &CityFilter,
) -> Result<OverviewKpis, AnalyticsError> {
    let (c, u) = city_args(city);
    async fn n(
        pool: &PgPool,
        sql: &str,
        w: &Window,
        c: Option<Uuid>,
        u: bool,
    ) -> Result<i64, sqlx::Error> {
        sqlx::query_scalar(sql)
            .bind(w.start)
            .bind(w.end)
            .bind(c)
            .bind(u)
            .fetch_one(pool)
            .await
    }
    let bookings = n(
        pool,
        &format!(
            "SELECT count(*) FROM orders WHERE created_at>=$1 AND created_at<$2 AND {ORDER_PRED}"
        ),
        w,
        c,
        u,
    )
    .await?;
    let items = n(pool, &format!("SELECT count(*) FROM order_items oi JOIN orders ON orders.id=oi.order_id {ITEM_JOIN} WHERE orders.created_at>=$1 AND orders.created_at<$2 AND {ITEM_PRED}"), w, c, u).await?;
    let captured = n(pool, &format!("SELECT COALESCE(sum(p.amount_paise),0)::bigint FROM payments p JOIN orders ON orders.id=p.order_id WHERE p.state IN ('CAPTURED','REFUND_PENDING','REFUNDED') AND p.captured_at>=$1 AND p.captured_at<$2 AND p.verified_by IS NOT NULL AND {ORDER_PRED}"), w, c, u).await?;
    let captured_n = n(pool, &format!("SELECT count(*) FROM payments p JOIN orders ON orders.id=p.order_id WHERE p.state IN ('CAPTURED','REFUND_PENDING','REFUNDED') AND p.captured_at>=$1 AND p.captured_at<$2 AND p.verified_by IS NOT NULL AND {ORDER_PRED}"), w, c, u).await?;
    let refunded = n(pool, &format!("SELECT COALESCE(sum(r.amount_paise),0)::bigint FROM refund_requests r JOIN payments p ON p.id=r.payment_id JOIN orders ON orders.id=p.order_id WHERE r.state='COMPLETED' AND r.created_at>=$1 AND r.created_at<$2 AND {ORDER_PRED}"), w, c, u).await?;
    let pend = sqlx::query(&format!(
        "SELECT count(*)::bigint AS n, COALESCE(sum(r.amount_paise),0)::bigint AS s FROM refund_requests r JOIN payments p ON p.id=r.payment_id JOIN orders ON orders.id=p.order_id WHERE r.state IN ('RESERVED','EXECUTING','UNKNOWN') AND {ORDER_PRED}"
    ))
    .bind(w.start)
    .bind(w.end)
    .bind(c)
    .bind(u)
    .fetch_one(pool)
    .await?;
    let company = n(pool, &format!("SELECT COALESCE(sum(s.company_share_paise),0)::bigint FROM settlements s JOIN order_items oi ON oi.id=s.order_item_id {ITEM_JOIN} WHERE s.state<>'VOID' AND s.created_at>=$1 AND s.created_at<$2 AND {ITEM_PRED}"), w, c, u).await?;
    let cancels = n(pool, &format!("SELECT count(*) FROM cancellations cc JOIN order_items oi ON oi.id=cc.order_item_id {ITEM_JOIN} WHERE cc.created_at>=$1 AND cc.created_at<$2 AND {ITEM_PRED}"), w, c, u).await?;
    let util = utilization(pool, w, city).await?;
    Ok(OverviewKpis {
        bookings,
        items,
        captured: Some(captured),
        refunded: Some(refunded),
        refunds_pending_count: pend.get("n"),
        refunds_pending: Some(pend.get("s")),
        net: Some(captured - refunded),
        company_revenue: Some(company),
        aov: if captured_n > 0 {
            Some(captured / captured_n)
        } else {
            None
        },
        cancellation_rate: (items > 0).then_some(cancels as f64 / items as f64),
        utilization_pct: util,
    })
}

/// Utilization = Σ CONFIRMED RESERVATION occupancy ∩ window ÷
/// (eligible non-RETIRED units × window seconds). City view: units whose
/// confirmed occupancy's holder session's order has an item in that city.
async fn utilization(
    pool: &PgPool,
    w: &Window,
    city: &CityFilter,
) -> Result<Option<f64>, AnalyticsError> {
    let (c, u) = city_args(city);
    let unit_pred = if matches!(city, CityFilter::All) {
        "true".to_owned()
    } else {
        format!(
            "EXISTS(SELECT 1 FROM unit_occupancy o2 JOIN orders ON orders.checkout_session_id=o2.holder_id JOIN order_items oi ON oi.order_id=orders.id {ITEM_JOIN} WHERE o2.unit_id=gu.id AND o2.state='CONFIRMED' AND o2.kind='RESERVATION' AND {ITEM_PRED})"
        )
    };
    let row = sqlx::query(&format!(
        "SELECT
           (SELECT count(*) FROM garment_units gu WHERE gu.readiness<>'RETIRED' AND {unit_pred}) AS units,
           COALESCE((SELECT sum(EXTRACT(EPOCH FROM (upper(o.occupied_range * tstzrange($1::timestamptz,$2::timestamptz)) - lower(o.occupied_range * tstzrange($1::timestamptz,$2::timestamptz))))) FROM unit_occupancy o JOIN garment_units gu ON gu.id=o.unit_id WHERE o.state='CONFIRMED' AND o.kind='RESERVATION' AND o.occupied_range && tstzrange($1::timestamptz,$2::timestamptz) AND gu.readiness<>'RETIRED' AND {unit_pred}),0)::double precision AS occ_secs",
    ))
    .bind(w.start)
    .bind(w.end)
    .bind(c)
    .bind(u)
    .fetch_one(pool)
    .await?;
    let units: i64 = row.get("units");
    let secs: f64 = row.get("occ_secs");
    let window_secs = (w.end - w.start).num_seconds() as f64;
    Ok((units > 0 && window_secs > 0.0).then_some(secs / (units as f64 * window_secs)))
}

pub async fn revenue_series(
    pool: &PgPool,
    w: &Window,
    city: &CityFilter,
) -> Result<RevenueReport, AnalyticsError> {
    let (c, u) = city_args(city);
    let rows = sqlx::query(&format!(
        "WITH {BUCKETS_CTE}
         SELECT {BUCKET_LABEL} AS bucket,
           COALESCE(cap.s,0)::bigint AS captured, COALESCE(ref.s,0)::bigint AS refunded,
           COALESCE(al.rent,0)::bigint AS rent, COALESCE(al.dep,0)::bigint AS deposit,
           COALESCE(st.s,0)::bigint AS company, COALESCE(po.s,0)::bigint AS payouts
         FROM buckets b
         LEFT JOIN (SELECT {b1} AS bk, sum(p.amount_paise) AS s FROM payments p JOIN orders ON orders.id=p.order_id WHERE p.state IN ('CAPTURED','REFUND_PENDING','REFUNDED') AND p.verified_by IS NOT NULL AND p.captured_at>=$1 AND p.captured_at<$2 AND {ORDER_PRED} GROUP BY 1) cap ON cap.bk=(b.b AT TIME ZONE 'Asia/Kolkata')
         LEFT JOIN (SELECT {b2} AS bk, sum(r.amount_paise) AS s FROM refund_requests r JOIN payments p ON p.id=r.payment_id JOIN orders ON orders.id=p.order_id WHERE r.state='COMPLETED' AND r.created_at>=$1 AND r.created_at<$2 AND {ORDER_PRED} GROUP BY 1) ref ON ref.bk=(b.b AT TIME ZONE 'Asia/Kolkata')
         LEFT JOIN (SELECT {b1} AS bk, sum(pa.allocated_paise) FILTER (WHERE pa.component='RENT') AS rent, sum(pa.allocated_paise) FILTER (WHERE pa.component='DEPOSIT') AS dep FROM payment_allocations pa JOIN payments p ON p.id=pa.payment_id JOIN orders ON orders.id=p.order_id WHERE p.state IN ('CAPTURED','REFUND_PENDING','REFUNDED') AND p.verified_by IS NOT NULL AND p.captured_at>=$1 AND p.captured_at<$2 AND {ORDER_PRED} GROUP BY 1) al ON al.bk=(b.b AT TIME ZONE 'Asia/Kolkata')
         LEFT JOIN (SELECT {b3} AS bk, sum(s2.company_share_paise) AS s FROM settlements s2 JOIN order_items oi ON oi.id=s2.order_item_id {ITEM_JOIN} WHERE s2.state<>'VOID' AND s2.created_at>=$1 AND s2.created_at<$2 AND {ITEM_PRED} GROUP BY 1) st ON st.bk=(b.b AT TIME ZONE 'Asia/Kolkata')
         LEFT JOIN (SELECT {b4} AS bk, sum(p2.amount_paise) AS s FROM payouts p2 JOIN settlements s2 ON s2.id=p2.settlement_id JOIN order_items oi ON oi.id=s2.order_item_id {ITEM_JOIN} WHERE p2.state='COMPLETED' AND p2.created_at>=$1 AND p2.created_at<$2 AND {ITEM_PRED} GROUP BY 1) po ON po.bk=(b.b AT TIME ZONE 'Asia/Kolkata')
         ORDER BY b.b",
        b1 = bk("p.captured_at"),
        b2 = bk("r.created_at"),
        b3 = bk("s2.created_at"),
        b4 = bk("p2.created_at"),
    ))
    .bind(w.start)
    .bind(w.end)
    .bind(c)
    .bind(u)
    .bind(w.bucket.key())
    .bind(w.bucket.days())
    .fetch_all(pool)
    .await?;
    let mut series = Vec::with_capacity(rows.len());
    let mut totals = RevenuePoint {
        bucket: String::new(),
        captured: Some(0),
        refunded: Some(0),
        net: Some(0),
        rent: Some(0),
        deposit: Some(0),
        company_revenue: Some(0),
        payouts: Some(0),
    };
    for r in &rows {
        let p = RevenuePoint {
            bucket: r.get("bucket"),
            captured: Some(r.get("captured")),
            refunded: Some(r.get("refunded")),
            net: Some(r.get::<i64, _>("captured") - r.get::<i64, _>("refunded")),
            rent: Some(r.get("rent")),
            deposit: Some(r.get("deposit")),
            company_revenue: Some(r.get("company")),
            payouts: Some(r.get("payouts")),
        };
        *totals.captured.as_mut().unwrap() += p.captured.unwrap();
        *totals.refunded.as_mut().unwrap() += p.refunded.unwrap();
        *totals.net.as_mut().unwrap() += p.net.unwrap();
        *totals.rent.as_mut().unwrap() += p.rent.unwrap();
        *totals.deposit.as_mut().unwrap() += p.deposit.unwrap();
        *totals.company_revenue.as_mut().unwrap() += p.company_revenue.unwrap();
        *totals.payouts.as_mut().unwrap() += p.payouts.unwrap();
        series.push(p);
    }
    Ok(RevenueReport { totals, series })
}

pub async fn bookings_report(
    pool: &PgPool,
    w: &Window,
    city: &CityFilter,
) -> Result<BookingsReport, AnalyticsError> {
    let (c, u) = city_args(city);
    let rows = sqlx::query(&format!(
        "WITH {BUCKETS_CTE}
         SELECT {BUCKET_LABEL} AS bucket,
           COALESCE(ob.n,0)::bigint AS bookings, COALESCE(ib.n,0)::bigint AS items, COALESCE(cb.n,0)::bigint AS cancels
         FROM buckets b
         LEFT JOIN (SELECT {b1} AS bk, count(*) AS n FROM orders WHERE created_at>=$1 AND created_at<$2 AND {ORDER_PRED} GROUP BY 1) ob ON ob.bk=(b.b AT TIME ZONE 'Asia/Kolkata')
         LEFT JOIN (SELECT {b1} AS bk, count(*) AS n FROM order_items oi JOIN orders ON orders.id=oi.order_id {ITEM_JOIN} WHERE orders.created_at>=$1 AND orders.created_at<$2 AND {ITEM_PRED} GROUP BY 1) ib ON ib.bk=(b.b AT TIME ZONE 'Asia/Kolkata')
         LEFT JOIN (SELECT {b2} AS bk, count(*) AS n FROM cancellations cc JOIN order_items oi ON oi.id=cc.order_item_id {ITEM_JOIN} WHERE cc.created_at>=$1 AND cc.created_at<$2 AND {ITEM_PRED} GROUP BY 1) cb ON cb.bk=(b.b AT TIME ZONE 'Asia/Kolkata')
         ORDER BY b.b",
        b1 = bk("orders.created_at"),
        b2 = bk("cc.created_at"),
    ))
    .bind(w.start)
    .bind(w.end)
    .bind(c)
    .bind(u)
    .bind(w.bucket.key())
    .bind(w.bucket.days())
    .fetch_all(pool)
    .await?;
    let mut series = Vec::with_capacity(rows.len());
    let mut totals = BookingPoint {
        bucket: String::new(),
        bookings: 0,
        items: 0,
        cancellations: 0,
    };
    for r in &rows {
        let p = BookingPoint {
            bucket: r.get("bucket"),
            bookings: r.get("bookings"),
            items: r.get("items"),
            cancellations: r.get("cancels"),
        };
        totals.bookings += p.bookings;
        totals.items += p.items;
        totals.cancellations += p.cancellations;
        series.push(p);
    }
    let by_state: Vec<KeyCount> = q!(&format!(
        "SELECT state AS key, count(*)::bigint AS count FROM orders WHERE created_at>=$1 AND created_at<$2 AND {ORDER_PRED} GROUP BY state ORDER BY count DESC"
    ), w, c, u)
    .fetch_all(pool)
    .await?
    .iter()
    .map(|r| KeyCount { key: r.get("key"), count: r.get("count") })
    .collect();
    let by_category: Vec<KeyCount> = q!(&format!(
        "SELECT cat.name AS key, count(*)::bigint AS count FROM order_items oi JOIN orders ON orders.id=oi.order_id {ITEM_JOIN} JOIN garment_units gu ON gu.id=oi.unit_id JOIN variants vr ON vr.id=gu.variant_id JOIN listings l ON l.id=vr.listing_id JOIN categories cat ON cat.id=l.category_id WHERE orders.created_at>=$1 AND orders.created_at<$2 AND {ITEM_PRED} GROUP BY cat.name ORDER BY count DESC"
    ), w, c, u)
    .fetch_all(pool)
    .await?
    .iter()
    .map(|r| KeyCount { key: r.get("key"), count: r.get("count") })
    .collect();
    let avgs = q!(&format!(
        "SELECT (avg(EXTRACT(EPOCH FROM (lower(oi.rental_range)-orders.created_at)))/86400.0)::double precision AS lead, (avg(EXTRACT(EPOCH FROM (upper(oi.rental_range)-lower(oi.rental_range))))/86400.0)::double precision AS len FROM order_items oi JOIN orders ON orders.id=oi.order_id {ITEM_JOIN} WHERE orders.created_at>=$1 AND orders.created_at<$2 AND {ITEM_PRED}"
    ), w, c, u)
    .fetch_one(pool)
    .await?;
    Ok(BookingsReport {
        totals,
        series,
        by_state,
        by_category,
        avg_lead_days: avgs.get("lead"),
        avg_rental_days: avgs.get("len"),
    })
}

pub async fn inventory_report(
    pool: &PgPool,
    w: &Window,
    city: &CityFilter,
) -> Result<InventoryReport, AnalyticsError> {
    let (c, u) = city_args(city);
    let util = utilization(pool, w, city).await?;
    let mix = |col: &str| {
        let c = col.to_owned();
        let pool = pool.clone();
        async move {
            sqlx::query(&format!(
                "SELECT {c} AS key, count(*)::bigint AS count FROM garment_units GROUP BY {c} ORDER BY count DESC"
            ))
            .fetch_all(&pool)
            .await
            .map(|rows| {
                rows.iter()
                    .map(|r| KeyCount { key: r.get("key"), count: r.get("count") })
                    .collect::<Vec<KeyCount>>()
            })
        }
    };
    let readiness_mix = mix("readiness").await?;
    let custody_mix = mix("custody").await?;
    // Slot capacity city filter applies directly to slot_instances.city_id;
    // "unassigned" has no meaning here → empty set.
    let slot_capacity: Vec<SlotCapacity> = q!(
        "SELECT kind, sum(capacity)::bigint AS capacity, sum(confirmed_count)::bigint AS confirmed FROM slot_instances WHERE lower(slot_range)>=$1 AND lower(slot_range)<$2 AND (($3::uuid IS NOT NULL AND city_id=$3) OR (NOT $4::bool AND $3::uuid IS NULL)) GROUP BY kind ORDER BY kind",
        w, c, u
    )
    .fetch_all(pool)
    .await?
    .iter()
    .map(|r| {
        let cap: i64 = r.get("capacity");
        let conf: i64 = r.get("confirmed");
        SlotCapacity {
            kind: r.get("kind"),
            capacity: cap,
            confirmed: conf,
            pct: (cap > 0).then_some(conf as f64 / cap as f64),
        }
    })
    .collect();
    let top_listings: Vec<ListingRow> = q!(&format!(
        "SELECT l.id AS listing_id, cat.name AS category, count(*)::bigint AS items, sum(oi.rent_paise)::bigint AS rent FROM order_items oi JOIN orders ON orders.id=oi.order_id {ITEM_JOIN} JOIN garment_units gu ON gu.id=oi.unit_id JOIN variants vr ON vr.id=gu.variant_id JOIN listings l ON l.id=vr.listing_id LEFT JOIN categories cat ON cat.id=l.category_id WHERE orders.created_at>=$1 AND orders.created_at<$2 AND {ITEM_PRED} GROUP BY l.id,cat.name ORDER BY items DESC,rent DESC LIMIT 10"
    ), w, c, u)
    .fetch_all(pool)
    .await?
    .iter()
    .map(|r| ListingRow {
        listing_id: r.get("listing_id"),
        category: r.get("category"),
        items: Some(r.get("items")),
        rent: Some(r.get("rent")),
        created_at: None,
    })
    .collect();
    let idle_listings: Vec<ListingRow> = sqlx::query(
        "SELECT l.id AS listing_id, cat.name AS category, l.created_at FROM listings l LEFT JOIN categories cat ON cat.id=l.category_id WHERE l.publication_state='ACTIVE' AND NOT EXISTS(SELECT 1 FROM variants vr JOIN garment_units gu ON gu.variant_id=vr.id JOIN order_items oi ON oi.unit_id=gu.id JOIN orders o ON o.id=oi.order_id WHERE vr.listing_id=l.id AND o.created_at>=$1 AND o.created_at<$2) ORDER BY l.created_at LIMIT 20",
    )
    .bind(w.start)
    .bind(w.end)
    .fetch_all(pool)
    .await?
    .iter()
    .map(|r| ListingRow {
        listing_id: r.get("listing_id"),
        category: r.get("category"),
        items: Some(0),
        rent: None,
        created_at: Some(r.get("created_at")),
    })
    .collect();
    Ok(InventoryReport {
        utilization_pct: util,
        readiness_mix,
        custody_mix,
        slot_capacity,
        top_listings,
        idle_listings,
    })
}

pub async fn funnel_report(
    pool: &PgPool,
    w: &Window,
    city: &CityFilter,
) -> Result<FunnelReport, AnalyticsError> {
    let (c, u) = city_args(city);
    // Quote/hold city: first item's delivery slot.
    let quote_pred = "(($3::uuid IS NOT NULL AND (SELECT si.city_id FROM slot_instances si WHERE si.id=(q.items->0->>'delivery_slot_id')::uuid)=$3) OR ($4::bool AND (SELECT si.city_id FROM slot_instances si WHERE si.id=(q.items->0->>'delivery_slot_id')::uuid) IS NULL) OR ($3::uuid IS NULL AND NOT $4::bool))";
    let mut stages = Vec::new();
    async fn stage(
        pool: &PgPool,
        key: &str,
        label: &str,
        sql: &str,
        w: &Window,
        c: Option<Uuid>,
        u: bool,
    ) -> Result<FunnelStage, sqlx::Error> {
        let row = sqlx::query(sql)
            .bind(w.start)
            .bind(w.end)
            .bind(c)
            .bind(u)
            .fetch_one(pool)
            .await?;
        Ok(FunnelStage {
            key: key.to_owned(),
            label: label.to_owned(),
            count: row.get("n"),
            distinct_users: row.get("u"),
        })
    }
    stages.push(stage(pool, "quotes", "Quotes created",
        &format!("SELECT count(*)::bigint AS n, count(DISTINCT user_id)::bigint AS u FROM quotes q WHERE q.created_at>=$1 AND q.created_at<$2 AND {quote_pred}"),
        w, c, u).await?);
    stages.push(stage(pool, "holds", "Checkout holds",
        &format!("SELECT count(*)::bigint AS n, count(DISTINCT s.user_id)::bigint AS u FROM checkout_sessions s JOIN quotes q ON q.id=s.quote_id WHERE s.created_at>=$1 AND s.created_at<$2 AND {quote_pred}"),
        w, c, u).await?);
    stages.push(stage(pool, "payments", "Payment orders",
        &format!("SELECT count(*)::bigint AS n, count(DISTINCT s.user_id)::bigint AS u FROM payments p JOIN checkout_sessions s ON s.id=p.checkout_session_id JOIN quotes q ON q.id=s.quote_id WHERE p.created_at>=$1 AND p.created_at<$2 AND {quote_pred}"),
        w, c, u).await?);
    stages.push(stage(pool, "captured", "Payments captured",
        &format!("SELECT count(*)::bigint AS n, count(DISTINCT orders.user_id)::bigint AS u FROM payments p JOIN orders ON orders.id=p.order_id WHERE p.state IN ('CAPTURED','REFUND_PENDING','REFUNDED') AND p.verified_by IS NOT NULL AND p.captured_at>=$1 AND p.captured_at<$2 AND {ORDER_PRED}"),
        w, c, u).await?);
    stages.push(stage(pool, "orders", "Orders confirmed",
        &format!("SELECT count(*)::bigint AS n, count(DISTINCT orders.user_id)::bigint AS u FROM orders WHERE orders.created_at>=$1 AND orders.created_at<$2 AND {ORDER_PRED}"),
        w, c, u).await?);
    let holds = sqlx::query(&format!(
        "SELECT count(*)::bigint AS n, count(*) FILTER (WHERE s.state='EXPIRED')::bigint AS expired FROM checkout_sessions s JOIN quotes q ON q.id=s.quote_id WHERE s.created_at>=$1 AND s.created_at<$2 AND {quote_pred}"
    ))
    .bind(w.start)
    .bind(w.end)
    .bind(c)
    .bind(u)
    .fetch_one(pool)
    .await?;
    let hold_n: i64 = holds.get("n");
    let hold_exp: i64 = holds.get("expired");
    // Try-ons attribute to a city through their listing's booked items;
    // "unassigned" = try-on sessions with no listing.
    let tryons: i64 = sqlx::query_scalar(&format!(
        "SELECT count(*) FROM tryon_sessions t WHERE t.created_at>=$1 AND t.created_at<$2 AND (($3::uuid IS NOT NULL AND EXISTS(SELECT 1 FROM order_items oi JOIN orders ON orders.id=oi.order_id {ITEM_JOIN} JOIN garment_units gu ON gu.id=oi.unit_id JOIN variants vr ON vr.id=gu.variant_id WHERE vr.listing_id=t.listing_id AND {ITEM_PRED})) OR ($4::bool AND t.listing_id IS NULL) OR ($3::uuid IS NULL AND NOT $4::bool))"
    ))
    .bind(w.start)
    .bind(w.end)
    .bind(c)
    .bind(u)
    .fetch_one(pool)
    .await?;
    Ok(FunnelReport {
        stages,
        hold_expiry_rate: (hold_n > 0).then_some(hold_exp as f64 / hold_n as f64),
        tryon_sessions: tryons,
    })
}

pub async fn partner_report(
    pool: &PgPool,
    w: &Window,
    city: &CityFilter,
    partner_type: Option<&str>,
) -> Result<Vec<PartnerRow>, AnalyticsError> {
    let (c, u) = city_args(city);
    let rows = sqlx::query(&format!(
        "SELECT pp.id AS partner_id, pp.display_name, pp.type AS kind,
           (SELECT count(*) FROM listings l WHERE l.partner_profile_id=pp.id AND l.publication_state='ACTIVE')::bigint AS active_listings,
           COALESCE(ib.items,0)::bigint AS items_booked, COALESCE(ib.rent,0)::bigint AS rent_gmv,
           COALESCE(st.owner_share,0)::bigint AS owner_share, COALESCE(po.s,0)::bigint AS payouts_completed,
           COALESCE(op.s,0)::bigint AS open_payable
         FROM partner_profiles pp
         LEFT JOIN (SELECT l.partner_profile_id AS ppid, count(*) AS items, sum(oi.rent_paise) AS rent FROM order_items oi JOIN orders ON orders.id=oi.order_id {ITEM_JOIN} JOIN garment_units gu ON gu.id=oi.unit_id JOIN variants vr ON vr.id=gu.variant_id JOIN listings l ON l.id=vr.listing_id WHERE orders.created_at>=$1 AND orders.created_at<$2 AND {ITEM_PRED} GROUP BY l.partner_profile_id) ib ON ib.ppid=pp.id
         LEFT JOIN (SELECT s.owner_id AS ppid, sum(s.owner_share_paise) AS owner_share FROM settlements s JOIN order_items oi ON oi.id=s.order_item_id {ITEM_JOIN} WHERE s.state<>'VOID' AND s.created_at>=$1 AND s.created_at<$2 AND {ITEM_PRED} GROUP BY s.owner_id) st ON st.ppid=pp.id
         LEFT JOIN (SELECT p.owner_id AS ppid, sum(p.amount_paise) AS s FROM payouts p JOIN settlements s ON s.id=p.settlement_id JOIN order_items oi ON oi.id=s.order_item_id {ITEM_JOIN} WHERE p.state='COMPLETED' AND p.created_at>=$1 AND p.created_at<$2 AND {ITEM_PRED} GROUP BY p.owner_id) po ON po.ppid=pp.id
         LEFT JOIN (SELECT s.owner_id AS ppid, sum(s.owner_payable_paise) AS s FROM settlements s JOIN order_items oi ON oi.id=s.order_item_id {ITEM_JOIN} WHERE s.state='OPEN' AND {ITEM_PRED} GROUP BY s.owner_id) op ON op.ppid=pp.id
         WHERE ($5::text IS NULL OR pp.type=$5)
         ORDER BY rent_gmv DESC, pp.display_name LIMIT 200"
    ))
    .bind(w.start)
    .bind(w.end)
    .bind(c)
    .bind(u)
    .bind(partner_type)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .iter()
        .map(|r| PartnerRow {
            partner_id: r.get("partner_id"),
            display_name: r.get("display_name"),
            kind: r.get("kind"),
            active_listings: r.get("active_listings"),
            items_booked: r.get("items_booked"),
            rent_gmv: Some(r.get("rent_gmv")),
            owner_share: Some(r.get("owner_share")),
            payouts_completed: Some(r.get("payouts_completed")),
            open_payable: Some(r.get("open_payable")),
        })
        .collect())
}
