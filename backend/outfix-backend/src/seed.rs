use serde::Deserialize;
use sqlx::PgPool;
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Deserialize)]
#[allow(dead_code)]
struct SeedCategory {
    id: String,
    name: String,
    slug: String,
    #[serde(rename = "categoryType")]
    category_type: Option<String>,
    icon_url: Option<String>,
    #[serde(rename = "iconColor")]
    icon_color: Option<String>,
    #[serde(rename = "displayOrder")]
    display_order: Option<i32>,
}

#[derive(Deserialize)]
#[allow(dead_code)]
struct SeedProduct {
    id: String,
    name: String,
    #[serde(rename = "fullName")]
    full_name: Option<String>,
    slug: String,
    #[serde(rename = "sku")]
    sku: Option<String>,
    brand: Option<String>,
    #[serde(rename = "categoryId")]
    category_id: String,
    #[serde(rename = "categorySlug")]
    category_slug: Option<String>,
    description: Option<String>,
    fabric: Option<String>,
    material: Option<String>,
    color: Option<String>,
    #[serde(rename = "colorHexCode")]
    color_hex: Option<String>,
    mrp: Option<i64>,
    #[serde(rename = "rentalPrice")]
    rental_price: Option<i64>,
    #[serde(rename = "securityAmount")]
    security_amount: Option<i64>,
    #[serde(rename = "isAvailable")]
    is_available: Option<serde_json::Value>,
    #[serde(rename = "imageUrls")]
    image_urls: Option<Vec<String>>,
    #[serde(rename = "availableSizes")]
    available_sizes: Option<Vec<SeedSize>>,
    sizes: Option<Vec<SeedSize>>,
    #[serde(rename = "deliveryThresholdDays")]
    delivery_threshold_days: Option<i32>,
}

#[derive(Deserialize, Clone)]
#[allow(dead_code)]
struct SeedSize {
    name: String,
    inventory: Option<i32>,
    #[serde(rename = "type")]
    size_type: Option<String>,
}

fn read_seed(name: &str) -> serde_json::Value {
    let path = format!("{}/seed-data/{name}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read seed file {path}: {e}"));
    serde_json::from_str(&text).expect("seed json parse")
}

fn slugify(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

pub async fn seed_if_empty(pool: &PgPool) -> Result<(), sqlx::Error> {
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM outfits")
        .fetch_one(pool)
        .await?;
    if count > 0 {
        return Ok(());
    }
    tracing::info!("seeding outfix catalog");

    // categories
    let cats: Vec<SeedCategory> =
        serde_json::from_value(read_seed("categories.json")).expect("categories");
    let mut cat_map: HashMap<String, Uuid> = HashMap::new();
    for (i, c) in cats.iter().enumerate() {
        let slug = if i == 0 || cats[..i].iter().all(|p| p.slug != c.slug) {
            c.slug.clone()
        } else {
            format!("{}-{}", c.slug, i)
        };
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO categories (name,slug,category_type,icon_url,display_order)
             VALUES ($1,$2,$3,$4,$5)
             ON CONFLICT (slug) DO UPDATE SET name=EXCLUDED.name RETURNING id",
        )
        .bind(&c.name)
        .bind(&slug)
        .bind(c.category_type.clone().unwrap_or_else(|| "DRESS".into()))
        .bind(&c.icon_url)
        .bind(c.display_order.unwrap_or(i as i32))
        .fetch_one(pool)
        .await?;
        cat_map.insert(c.id.clone(), id);
        // also map by slug for products that only carry categorySlug
        cat_map.insert(format!("slug:{}", slug), id);
    }

    // cities (config.json: `cities` is a string list; operatingCities is objects)
    let cfg = read_seed("config.json");
    let mut cities: Vec<String> = cfg
        .get("cities")
        .and_then(|c| c.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    if cities.is_empty() {
        cities = cfg
            .get("operatingCities")
            .and_then(|c| c.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.get("name").and_then(|n| n.as_str()).map(String::from))
                    .collect()
            })
            .unwrap_or_default();
    }
    if cities.is_empty() {
        cities = vec!["New Delhi".into(), "Mumbai".into(), "Bangalore".into()];
    }
    for city in &cities {
        sqlx::query(
            "INSERT INTO operating_cities (name,state) VALUES ($1,'India') ON CONFLICT DO NOTHING",
        )
        .bind(city)
        .execute(pool)
        .await?;
    }

    // products
    let products: Vec<SeedProduct> =
        serde_json::from_value(read_seed("products.json")).expect("products");
    let mut n = 0usize;
    for p in &products {
        let cat_id = cat_map
            .get(&p.category_id)
            .or_else(|| {
                p.category_slug
                    .as_ref()
                    .and_then(|s| cat_map.get(&format!("slug:{s}")))
            })
            .copied();
        let Some(cat_id) = cat_id else {
            tracing::warn!(product = %p.name, "skipping product with unknown category");
            continue;
        };
        let rent4 = p.rental_price.unwrap_or(0);
        let rent8 = (rent4 as f64 * 1.5).round() as i64;
        let retail = p.mrp.unwrap_or(rent4 * 30);
        let deposit = p
            .security_amount
            .unwrap_or((retail as f64 * 0.2).round() as i64)
            .max(50_000);
        let base_slug = if p.slug.is_empty() {
            slugify(&p.name)
        } else {
            p.slug.clone()
        };
        let slug = format!("{}-{}", base_slug, &p.id[p.id.len().saturating_sub(6)..]);
        let sku = p
            .sku
            .clone()
            .unwrap_or_else(|| format!("OUT-{}", &p.id[p.id.len().saturating_sub(6)..]));
        // Specimen demo: publish the full extracted catalog regardless of the
        // source app's stock flag (14/16 were flagged unavailable in the snapshot).
        let _ = p.is_available;
        let status = "PUBLISHED";

        let oid: Option<Uuid> = sqlx::query_scalar(
            "INSERT INTO outfits (category_id,name,slug,sku_code,description,fabric,color_primary,
                color_hex,gender,rental_price_4day_paise,rental_price_8day_paise,retail_price_paise,
                security_deposit_paise,is_featured,status)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,'WOMEN',$9,$10,$11,$12,$13,$14)
             ON CONFLICT (slug) DO NOTHING RETURNING id",
        )
        .bind(cat_id)
        .bind(if let Some(f) = &p.full_name {
            f.as_str()
        } else {
            p.name.as_str()
        })
        .bind(&slug)
        .bind(&sku)
        .bind(&p.description)
        .bind(p.fabric.clone().or(p.material.clone()))
        .bind(&p.color)
        .bind(&p.color_hex)
        .bind(rent4)
        .bind(rent8)
        .bind(retail)
        .bind(deposit)
        .bind(n < 4) // first few featured
        .bind(status)
        .fetch_optional(pool)
        .await?;
        let Some(oid) = oid else { continue };

        if let Some(imgs) = &p.image_urls {
            for (i, url) in imgs.iter().enumerate() {
                // rewrite CDN urls to local assets when a matching local file exists is
                // handled at seed-copy time; keep original url otherwise
                sqlx::query(
                    "INSERT INTO outfit_images (outfit_id,image_url,sort_order,is_thumbnail) VALUES ($1,$2,$3,$4)",
                )
                .bind(oid)
                .bind(url)
                .bind(i as i32)
                .bind(i == 0)
                .execute(pool)
                .await?;
            }
        }

        // sizes -> inventory units (1 unit per listed size with inventory>0)
        let size_list: Vec<SeedSize> = p
            .available_sizes
            .clone()
            .or_else(|| p.sizes.clone())
            .unwrap_or_default();
        for s in &size_list {
            let count = s.inventory.unwrap_or(1).max(1);
            for k in 0..count {
                sqlx::query(
                    "INSERT INTO inventory_units (outfit_id,barcode_sku,size_label,lifecycle_status)
                     VALUES ($1,$2,$3,'AVAILABLE')",
                )
                .bind(oid)
                .bind(format!("{sku}-{}", k + 1))
                .bind(&s.name)
                .execute(pool)
                .await?;
            }
        }
        if size_list.is_empty() {
            // fallback: one FREE SIZE unit so the product is rentable
            sqlx::query(
                "INSERT INTO inventory_units (outfit_id,barcode_sku,size_label,lifecycle_status)
                 VALUES ($1,$2,'FREE SIZE','AVAILABLE')",
            )
            .bind(oid)
            .bind(&sku)
            .execute(pool)
            .await?;
        }
        n += 1;
    }
    tracing::info!(products = n, "seed complete");
    Ok(())
}
