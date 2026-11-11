-- Admin analytics (Phase 1): permission + supporting indexes.
INSERT INTO permissions (key, description) VALUES
    ('analytics.view', 'View business analytics');
INSERT INTO role_permissions (role_key, permission_key) VALUES
    ('ADMIN', 'analytics.view'),
    ('FINANCE', 'analytics.view'),
    ('OPS_MANAGER', 'analytics.view');

CREATE INDEX IF NOT EXISTS orders_created ON orders (created_at);
CREATE INDEX IF NOT EXISTS payments_captured ON payments (captured_at) WHERE captured_at IS NOT NULL;
CREATE INDEX IF NOT EXISTS payments_created ON payments (created_at);
CREATE INDEX IF NOT EXISTS refund_requests_state_created ON refund_requests (state, created_at);
CREATE INDEX IF NOT EXISTS settlements_created ON settlements (created_at);
CREATE INDEX IF NOT EXISTS payouts_state_created ON payouts (state, created_at);
CREATE INDEX IF NOT EXISTS quotes_created ON quotes (created_at);
CREATE INDEX IF NOT EXISTS checkout_sessions_created ON checkout_sessions (created_at);
CREATE INDEX IF NOT EXISTS cancellations_created ON cancellations (created_at);
CREATE INDEX IF NOT EXISTS order_items_delivery_visit ON order_items (delivery_visit_id);
CREATE INDEX IF NOT EXISTS tryon_sessions_created ON tryon_sessions (created_at);
