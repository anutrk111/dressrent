INSERT INTO permissions (key, description) VALUES
    ('refund.execute', 'Initiate refunds within policy limits'),
    ('order.view', 'View orders for operations');
INSERT INTO role_permissions (role_key, permission_key)
    SELECT 'ADMIN', key FROM permissions WHERE key IN ('refund.execute', 'order.view');

-- Authoritative balance rows for concurrency-safe money limits (docs/10 9.4).
CREATE TABLE money_balances (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    scope_type text NOT NULL CHECK (scope_type IN ('PAYMENT', 'ALLOCATION', 'ITEM_DEPOSIT', 'OWNER_PAYABLE')),
    scope_id uuid NOT NULL,
    component text,
    funded_paise bigint NOT NULL DEFAULT 0 CHECK (funded_paise >= 0),
    reserved_paise bigint NOT NULL DEFAULT 0 CHECK (reserved_paise >= 0),
    completed_paise bigint NOT NULL DEFAULT 0 CHECK (completed_paise >= 0),
    revision integer NOT NULL DEFAULT 1,
    UNIQUE (scope_type, scope_id, component),
    CHECK (reserved_paise + completed_paise <= funded_paise)
);
CREATE TABLE refund_requests (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    business_ref text NOT NULL UNIQUE,
    payment_id uuid NOT NULL REFERENCES payments (id),
    amount_paise bigint NOT NULL CHECK (amount_paise > 0),
    reason text NOT NULL,
    state text NOT NULL DEFAULT 'RESERVED'
        CHECK (state IN ('RESERVED', 'EXECUTING', 'UNKNOWN', 'COMPLETED', 'FAILED')),
    provider_refund_id text,
    provider_command_id uuid REFERENCES provider_commands (id),
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE refund_allocations (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    refund_request_id uuid NOT NULL REFERENCES refund_requests (id),
    order_item_id uuid,
    component text NOT NULL,
    paise bigint NOT NULL CHECK (paise >= 0)
);
