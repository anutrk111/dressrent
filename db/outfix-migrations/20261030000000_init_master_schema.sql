-- ============================================================================
-- Flyrobe Fashion Rental Platform — Master PostgreSQL Schema
-- Modular Monolith Production Migration
-- ============================================================================

-- Enable UUID extension and btree_gist for non-overlapping rental calendar reservations
CREATE EXTENSION IF NOT EXISTS "uuid-ossp";
CREATE EXTENSION IF NOT EXISTS "btree_gist";

-- ============================================================================
-- 1. AUTHENTICATION & USERS (Module 14 & 1)
-- ============================================================================
CREATE TABLE IF NOT EXISTS users (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    email VARCHAR(180) UNIQUE NOT NULL,
    phone VARCHAR(20) UNIQUE NOT NULL,
    password_hash VARCHAR(255) NOT NULL,
    full_name VARCHAR(150) NOT NULL,
    role VARCHAR(30) NOT NULL DEFAULT 'CUSTOMER', -- 'CUSTOMER', 'SUPER_ADMIN', 'STORE_MANAGER', 'WAREHOUSE_STAFF', 'TAILOR', 'LOGISTICS_AGENT'
    wallet_balance_paise BIGINT NOT NULL DEFAULT 0,
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE IF NOT EXISTS user_addresses (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    recipient_name VARCHAR(150) NOT NULL,
    phone VARCHAR(20) NOT NULL,
    address_type VARCHAR(20) NOT NULL DEFAULT 'HOME', -- 'HOME', 'OFFICE', 'HOTEL'
    street_address TEXT NOT NULL,
    landmark VARCHAR(150),
    city VARCHAR(100) NOT NULL,
    state VARCHAR(100) NOT NULL,
    pincode VARCHAR(10) NOT NULL,
    is_default BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- ============================================================================
-- 2. CUSTOMER KYC & FRAUD PREVENTION (Module 11)
-- ============================================================================
CREATE TABLE IF NOT EXISTS customer_kyc (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    user_id UUID UNIQUE NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    id_type VARCHAR(50) NOT NULL, -- 'AADHAAR', 'PASSPORT', 'VOTER_ID', 'DRIVING_LICENSE'
    id_number_masked VARCHAR(50) NOT NULL,
    document_front_url TEXT NOT NULL,
    document_back_url TEXT,
    selfie_url TEXT,
    kyc_status VARCHAR(30) NOT NULL DEFAULT 'PENDING', -- 'PENDING', 'VERIFIED', 'REJECTED'
    verified_by UUID REFERENCES users(id),
    verification_notes TEXT,
    verified_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- ============================================================================
-- 3. DESIGNERS & CONSIGNMENT ROYALTIES (Module 9)
-- ============================================================================
CREATE TABLE IF NOT EXISTS designers (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    name VARCHAR(150) UNIQUE NOT NULL,
    slug VARCHAR(150) UNIQUE NOT NULL,
    bio TEXT,
    logo_url TEXT,
    banner_url TEXT,
    brand_tier VARCHAR(50) NOT NULL DEFAULT 'PREMIUM', -- 'HAUTE_COUTURE', 'PREMIUM', 'POPUP'
    royalty_commission_pct NUMERIC(5,2) NOT NULL DEFAULT 40.00, -- Consignment payout % to designer (e.g. 40.00%)
    bank_account_number VARCHAR(50),
    bank_ifsc VARCHAR(20),
    gstin VARCHAR(30),
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE IF NOT EXISTS designer_payout_ledger (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    designer_id UUID NOT NULL REFERENCES designers(id) ON DELETE RESTRICT,
    rental_order_id UUID,
    rental_revenue_paise BIGINT NOT NULL,
    royalty_pct NUMERIC(5,2) NOT NULL,
    payout_due_paise BIGINT NOT NULL,
    payout_status VARCHAR(30) NOT NULL DEFAULT 'UNSETTLED', -- 'UNSETTLED', 'PROCESSING', 'PAID'
    payout_batch_ref VARCHAR(100),
    paid_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- ============================================================================
-- 4. TAXONOMY & CATEGORIES (Module 1)
-- ============================================================================
CREATE TABLE IF NOT EXISTS categories (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    parent_id UUID REFERENCES categories(id) ON DELETE SET NULL,
    name VARCHAR(100) NOT NULL,
    slug VARCHAR(100) UNIQUE NOT NULL,
    category_type VARCHAR(30) NOT NULL DEFAULT 'DRESS', -- 'DRESS', 'ACCESSORY', 'FOOTWEAR'
    icon_url TEXT,
    banner_url TEXT,
    display_badge VARCHAR(30), -- 'TRENDING', 'WEDDING_SPECIAL', 'NEW'
    display_order INT NOT NULL DEFAULT 0,
    is_active BOOLEAN NOT NULL DEFAULT TRUE
);

-- ============================================================================
-- 5. MASTER CATALOG & OUTFITS (Module 1)
-- ============================================================================
CREATE TABLE IF NOT EXISTS outfits (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    designer_id UUID REFERENCES designers(id) ON DELETE SET NULL,
    category_id UUID NOT NULL REFERENCES categories(id) ON DELETE RESTRICT,
    name VARCHAR(255) NOT NULL,
    slug VARCHAR(255) UNIQUE NOT NULL,
    sku_code VARCHAR(100) UNIQUE NOT NULL,
    description TEXT,
    fabric VARCHAR(100),
    work_type VARCHAR(150),
    color_primary VARCHAR(50),
    color_hex VARCHAR(10),
    gender VARCHAR(10) NOT NULL DEFAULT 'WOMEN', -- 'WOMEN', 'MEN', 'UNISEX'
    rental_price_4day_paise BIGINT NOT NULL, -- in Paise (e.g. 249900 = ₹2,499)
    rental_price_8day_paise BIGINT NOT NULL, -- in Paise (e.g. 374900 = ₹3,749)
    retail_price_paise BIGINT NOT NULL,      -- Full retail replacement value
    security_deposit_paise BIGINT NOT NULL,  -- Refundable deposit
    requires_kyc BOOLEAN NOT NULL DEFAULT FALSE, -- Auto-set true if retail > ₹50,000
    is_featured BOOLEAN NOT NULL DEFAULT FALSE,
    status VARCHAR(20) NOT NULL DEFAULT 'PUBLISHED', -- 'DRAFT', 'PUBLISHED', 'ARCHIVED'
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE TABLE IF NOT EXISTS outfit_images (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    outfit_id UUID NOT NULL REFERENCES outfits(id) ON DELETE CASCADE,
    image_url TEXT NOT NULL,
    sort_order INT NOT NULL DEFAULT 0,
    is_thumbnail BOOLEAN NOT NULL DEFAULT FALSE
);

-- ============================================================================
-- 6. WMS & PHYSICAL INVENTORY TRACKING (Module 2)
-- ============================================================================
CREATE TABLE IF NOT EXISTS inventory_units (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    outfit_id UUID NOT NULL REFERENCES outfits(id) ON DELETE CASCADE,
    barcode_sku VARCHAR(100) UNIQUE NOT NULL, -- e.g. "R23", "FLY-LEH-001"
    size_label VARCHAR(20) NOT NULL,          -- 'XS', 'S', 'M', 'L', 'XL', 'FREE_SIZE'
    
    -- Warehouse Physical Location Tagging (Discovered in APK: rinventory__warehouse_stack_id)
    warehouse_stack_id VARCHAR(50) NOT NULL DEFAULT 'UNASSIGNED', -- e.g. "Rack-B5", "Shelf-18"
    warehouse_bin VARCHAR(50),
    
    -- Base Garment Specifications
    garment_bust_inches NUMERIC(4,1),
    garment_waist_inches NUMERIC(4,1),
    garment_hip_inches NUMERIC(4,1),
    garment_length_inches NUMERIC(4,1),
    alteration_margin_inches NUMERIC(4,1) NOT NULL DEFAULT 2.0,
    
    -- Physical Lifecycle Tracking
    current_condition_score INT NOT NULL DEFAULT 10, -- 1 to 10 scale
    total_rentals_count INT NOT NULL DEFAULT 0,
    max_rental_lifecycle INT NOT NULL DEFAULT 25,
    lifecycle_status VARCHAR(30) NOT NULL DEFAULT 'AVAILABLE', -- 'AVAILABLE', 'RESERVED', 'IN_TRANSIT', 'WITH_CUSTOMER', 'RETURN_QC', 'DRY_CLEANING', 'ALTERATION', 'RETIRED'
    
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Turnaround Log (Soiled -> Washing -> Steam Press -> QC -> Back to Rack)
CREATE TABLE IF NOT EXISTS laundry_qc_logs (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    inventory_unit_id UUID NOT NULL REFERENCES inventory_units(id) ON DELETE CASCADE,
    inspector_id UUID REFERENCES users(id),
    incoming_condition_score INT NOT NULL,
    outgoing_condition_score INT NOT NULL,
    dry_clean_partner VARCHAR(100),
    stain_detected BOOLEAN NOT NULL DEFAULT FALSE,
    damage_notes TEXT,
    passed_sanitization BOOLEAN NOT NULL DEFAULT TRUE,
    restocked_to_stack_id VARCHAR(50) NOT NULL,
    logged_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- ============================================================================
-- 7. CALENDAR & AVAILABILITY ENGINE WITH DATERANGE GIST (Module 3)
-- ============================================================================
CREATE TABLE IF NOT EXISTS rental_bookings (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    inventory_unit_id UUID NOT NULL REFERENCES inventory_units(id) ON DELETE RESTRICT,
    order_id UUID NOT NULL, -- references orders(id)
    user_id UUID NOT NULL REFERENCES users(id),
    
    -- Dates (Includes Pre-buffer for dispatch & transit, Post-buffer for dry-cleaning)
    rental_duration_days INT NOT NULL DEFAULT 4,
    event_date DATE NOT NULL,
    dispatch_date DATE NOT NULL,          -- 2 days before event
    delivery_date DATE NOT NULL,          -- 1 day before event
    return_pickup_date DATE NOT NULL,     -- 1 day after event ends
    dry_clean_release_date DATE NOT NULL, -- 3 days after return pickup
    
    -- GiST Exclusion Date Range: guarantees zero overlapping bookings at the database engine level!
    booking_date_range DATERANGE NOT NULL,
    
    booking_status VARCHAR(30) NOT NULL DEFAULT 'CONFIRMED', -- 'PENDING_PAYMENT', 'CONFIRMED', 'DISPATCHED', 'DELIVERED', 'RETURNED', 'COMPLETED', 'CANCELLED'
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    
    -- Exclude overlapping active reservations for the same physical garment
    CONSTRAINT no_overlapping_rentals EXCLUDE USING gist (
        inventory_unit_id WITH =,
        booking_date_range WITH &&
    ) WHERE (booking_status NOT IN ('CANCELLED', 'REFUNDED'))
);

-- ============================================================================
-- 8. CUSTOM ALTERATIONS & TAILOR QUEUE (Module 4)
-- ============================================================================
CREATE TABLE IF NOT EXISTS alteration_work_orders (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    booking_id UUID NOT NULL REFERENCES rental_bookings(id) ON DELETE CASCADE,
    inventory_unit_id UUID NOT NULL REFERENCES inventory_units(id),
    tailor_user_id UUID REFERENCES users(id),
    
    -- Target Customer Fit Measurements
    target_bust_inches NUMERIC(4,1) NOT NULL,
    target_waist_inches NUMERIC(4,1) NOT NULL,
    target_hip_inches NUMERIC(4,1) NOT NULL,
    target_length_inches NUMERIC(4,1) NOT NULL,
    customer_notes TEXT,
    
    status VARCHAR(30) NOT NULL DEFAULT 'QUEUED', -- 'QUEUED', 'IN_PROGRESS', 'QC_VERIFICATION', 'COMPLETED', 'RESET_TO_BASE'
    deadline_date DATE NOT NULL,
    tailor_work_notes TEXT,
    completed_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- ============================================================================
-- 9. ORDERS & PAYMENT FULFILLMENT (Module 6)
-- ============================================================================
CREATE TABLE IF NOT EXISTS orders (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    order_number VARCHAR(50) UNIQUE NOT NULL, -- e.g. "FLY-2026-89421"
    customer_id UUID NOT NULL REFERENCES users(id),
    shipping_address_id UUID NOT NULL REFERENCES user_addresses(id),
    
    -- Commercial Totals (All in integer Paise)
    subtotal_rental_paise BIGINT NOT NULL,
    security_deposit_total_paise BIGINT NOT NULL,
    discount_paise BIGINT NOT NULL DEFAULT 0,
    delivery_fee_paise BIGINT NOT NULL DEFAULT 0,
    grand_total_paise BIGINT NOT NULL,
    
    -- Payment Gateway Attributes
    payment_method VARCHAR(30) NOT NULL, -- 'RAZORPAY', 'SIMPL_PAYLATER', 'UPI_QR', 'WALLET'
    payment_gateway_ref VARCHAR(100),
    payment_status VARCHAR(30) NOT NULL DEFAULT 'PENDING', -- 'PENDING', 'PAID', 'FAILED', 'REFUNDED'
    order_status VARCHAR(30) NOT NULL DEFAULT 'CONFIRMED', -- 'CONFIRMED', 'PROCESSING', 'DISPATCHED', 'DELIVERED', 'RETURNED', 'CLOSED', 'CANCELLED'
    
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Foreign key link back to orders
ALTER TABLE rental_bookings
    ADD CONSTRAINT fk_rental_bookings_order FOREIGN KEY (order_id) REFERENCES orders(id) ON DELETE CASCADE;

-- ============================================================================
-- 10. TWO-WAY LOGISTICS & COURIER SHIPMENTS (Module 6)
-- ============================================================================
CREATE TABLE IF NOT EXISTS logistics_shipments (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    order_id UUID NOT NULL REFERENCES orders(id) ON DELETE CASCADE,
    direction VARCHAR(20) NOT NULL, -- 'OUTBOUND', 'REVERSE_PICKUP'
    courier_partner VARCHAR(50) NOT NULL DEFAULT 'DELHIVERY', -- 'DELHIVERY', 'BLUEDART', 'SHADOWFAX', 'INTERNAL_RUNNER'
    waybill_number VARCHAR(100) UNIQUE,
    current_status VARCHAR(50) NOT NULL DEFAULT 'MANIFEST_CREATED', -- 'MANIFEST_CREATED', 'PICKED_UP', 'IN_TRANSIT', 'OUT_FOR_DELIVERY', 'DELIVERED', 'FAILED_ATTEMPT'
    scheduled_date DATE NOT NULL,
    actual_delivered_at TIMESTAMPTZ,
    tracking_url TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- ============================================================================
-- 11. SECURITY DEPOSITS & DAMAGE DEDUCTION LEDGER (Module 7)
-- ============================================================================
CREATE TABLE IF NOT EXISTS security_deposits (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    order_id UUID NOT NULL REFERENCES orders(id) ON DELETE CASCADE,
    booking_id UUID NOT NULL REFERENCES rental_bookings(id) ON DELETE CASCADE,
    user_id UUID NOT NULL REFERENCES users(id),
    
    amount_held_paise BIGINT NOT NULL,
    damage_deductions_paise BIGINT NOT NULL DEFAULT 0,
    late_delay_deductions_paise BIGINT NOT NULL DEFAULT 0,
    amount_refunded_paise BIGINT NOT NULL DEFAULT 0,
    deduction_reason TEXT,
    damage_photo_url TEXT,
    
    -- Refund Status & Banking (Discovered in APK: BankDetail activity)
    refund_status VARCHAR(30) NOT NULL DEFAULT 'HELD', -- 'HELD', 'REFUND_QUEUED', 'PARTIAL_REFUND', 'FULL_REFUND', 'FORFEITED'
    refund_mode VARCHAR(30),                           -- 'ORIGINAL_GATEWAY', 'IMPS_BANK', 'UPI'
    beneficiary_account_no VARCHAR(50),
    beneficiary_ifsc VARCHAR(20),
    beneficiary_upi_vpa VARCHAR(100),
    gateway_refund_tx_id VARCHAR(100),
    
    qc_auditor_id UUID REFERENCES users(id),
    refunded_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- ============================================================================
-- 12. FLYROBE PRIME UNLIMITED SUBSCRIPTION (Module 5)
-- ============================================================================
CREATE TABLE IF NOT EXISTS prime_plans (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    plan_name VARCHAR(100) NOT NULL, -- 'Prime Chic (2 Items)', 'Prime Couture (3 Items)'
    slug VARCHAR(100) UNIQUE NOT NULL,
    max_active_items INT NOT NULL DEFAULT 2,
    swaps_per_month INT NOT NULL DEFAULT 2,
    monthly_fee_paise BIGINT NOT NULL,
    is_active BOOLEAN NOT NULL DEFAULT TRUE
);

CREATE TABLE IF NOT EXISTS user_prime_subscriptions (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    plan_id UUID NOT NULL REFERENCES prime_plans(id),
    status VARCHAR(30) NOT NULL DEFAULT 'ACTIVE', -- 'ACTIVE', 'PAUSED', 'EXPIRED', 'CANCELLED'
    current_period_start DATE NOT NULL,
    current_period_end DATE NOT NULL,
    items_in_possession INT NOT NULL DEFAULT 0,
    auto_renew BOOLEAN NOT NULL DEFAULT TRUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- ============================================================================
-- 13. FLAGSHIP STORES & OFFLINE FITTING APPOINTMENTS (Module 8)
-- ============================================================================
CREATE TABLE IF NOT EXISTS stores (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    city_name VARCHAR(100) NOT NULL,
    name VARCHAR(150) NOT NULL,
    slug VARCHAR(150) UNIQUE NOT NULL,
    street_address TEXT NOT NULL,
    phone VARCHAR(50) NOT NULL,
    email VARCHAR(100),
    operating_hours VARCHAR(100) NOT NULL DEFAULT '11:00 AM - 8:30 PM (Mon-Sun)',
    google_maps_url TEXT,
    image_url TEXT,
    allows_trials BOOLEAN NOT NULL DEFAULT TRUE,
    is_active BOOLEAN NOT NULL DEFAULT TRUE
);

CREATE TABLE IF NOT EXISTS store_trial_appointments (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    store_id UUID NOT NULL REFERENCES stores(id) ON DELETE CASCADE,
    user_id UUID NOT NULL REFERENCES users(id),
    outfit_id UUID REFERENCES outfits(id) ON DELETE SET NULL,
    appointment_date DATE NOT NULL,
    time_slot VARCHAR(30) NOT NULL, -- '12:00 PM - 01:00 PM', '04:00 PM - 05:00 PM'
    guest_count INT NOT NULL DEFAULT 1,
    status VARCHAR(30) NOT NULL DEFAULT 'BOOKED', -- 'BOOKED', 'VISITED', 'CONVERTED_TO_RENTAL', 'NO_SHOW', 'CANCELLED'
    stylist_notes TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- ============================================================================
-- 14. PROMOTIONS, COUPONS & OFFERS (Module 10)
-- ============================================================================
CREATE TABLE IF NOT EXISTS coupons (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    code VARCHAR(50) UNIQUE NOT NULL, -- e.g. 'FIRSTRENT20', 'BRIDAL500'
    discount_type VARCHAR(20) NOT NULL, -- 'PERCENTAGE', 'FLAT_AMOUNT', 'WAIVE_DEPOSIT'
    discount_value INT NOT NULL, -- 20 for 20%, or paise for flat amount
    min_order_paise BIGINT NOT NULL DEFAULT 0,
    max_discount_paise BIGINT,
    total_usage_limit INT NOT NULL DEFAULT 1000,
    per_user_limit INT NOT NULL DEFAULT 1,
    current_uses_count INT NOT NULL DEFAULT 0,
    valid_from DATE NOT NULL,
    valid_until DATE NOT NULL,
    is_active BOOLEAN NOT NULL DEFAULT TRUE
);

-- ============================================================================
-- 15. CUSTOMER REVIEWS & TRY-ON USER GENERATED CONTENT (Module 12)
-- ============================================================================
CREATE TABLE IF NOT EXISTS reviews (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    outfit_id UUID NOT NULL REFERENCES outfits(id) ON DELETE CASCADE,
    user_id UUID NOT NULL REFERENCES users(id),
    booking_id UUID REFERENCES rental_bookings(id) ON DELETE SET NULL,
    rating INT NOT NULL CHECK (rating >= 1 AND rating <= 5),
    review_title VARCHAR(150),
    review_body TEXT,
    photo_urls TEXT[] DEFAULT ARRAY[]::TEXT[],
    occasion_type VARCHAR(50), -- e.g. 'Wedding Reception', 'Sangeet', 'Cocktail Party'
    fit_feedback VARCHAR(30),   -- 'TRUE_TO_SIZE', 'RUNS_SMALL', 'RUNS_LARGE'
    is_verified_renter BOOLEAN NOT NULL DEFAULT TRUE,
    is_published BOOLEAN NOT NULL DEFAULT FALSE, -- Requires Admin moderation before showing on site
    admin_response TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- ============================================================================
-- 16. CMS & DYNAMIC APP CONFIG (Module 13)
-- ============================================================================
CREATE TABLE IF NOT EXISTS operating_cities (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    name VARCHAR(100) UNIQUE NOT NULL,
    state VARCHAR(100) NOT NULL,
    hero_image_url TEXT,
    allows_prime_subscription BOOLEAN NOT NULL DEFAULT TRUE,
    is_active BOOLEAN NOT NULL DEFAULT TRUE
);

CREATE TABLE IF NOT EXISTS hero_banners (
    id UUID PRIMARY KEY DEFAULT uuid_generate_v4(),
    title VARCHAR(150) NOT NULL,
    target_url VARCHAR(255) NOT NULL,
    desktop_image_url TEXT NOT NULL,
    mobile_image_url TEXT NOT NULL,
    display_order INT NOT NULL DEFAULT 0,
    is_active BOOLEAN NOT NULL DEFAULT TRUE
);

-- Performance Indexes
CREATE INDEX IF NOT EXISTS idx_outfits_slug ON outfits(slug);
CREATE INDEX IF NOT EXISTS idx_outfits_cat_status ON outfits(category_id, status);
CREATE INDEX IF NOT EXISTS idx_inventory_units_outfit ON inventory_units(outfit_id, lifecycle_status);
CREATE INDEX IF NOT EXISTS idx_inventory_units_barcode ON inventory_units(barcode_sku);
CREATE INDEX IF NOT EXISTS idx_rental_bookings_user ON rental_bookings(user_id);
CREATE INDEX IF NOT EXISTS idx_rental_bookings_order ON rental_bookings(order_id);
CREATE INDEX IF NOT EXISTS idx_orders_customer ON orders(customer_id);
CREATE INDEX IF NOT EXISTS idx_security_deposits_order ON security_deposits(order_id);
CREATE INDEX IF NOT EXISTS idx_reviews_outfit ON reviews(outfit_id, is_published);
