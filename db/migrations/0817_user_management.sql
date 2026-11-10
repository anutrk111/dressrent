-- Staff account lifecycle: forced first-login password change, the
-- users.manage permission, and the standard fixed staff role set.
ALTER TABLE users
    ADD COLUMN password_must_change boolean NOT NULL DEFAULT false;

INSERT INTO permissions (key, description) VALUES
    ('users.manage', 'Create and manage staff accounts');

INSERT INTO roles (key, description) VALUES
    ('OPS_MANAGER', 'Operations management across dispatch and inspections'),
    ('DISPATCHER', 'Task assignment and dispatch'),
    ('FINANCE', 'Refunds, payouts and deduction approvals'),
    ('CATALOG', 'Valuation, pricing and publication'),
    ('IDENTITY_REVIEWER', 'Identity and compliance evidence review'),
    ('SUPPORT', 'Read-only customer support');

INSERT INTO role_permissions (role_key, permission_key) VALUES
    ('ADMIN', 'users.manage'),
    ('OPS_MANAGER', 'admin.access'),
    ('OPS_MANAGER', 'order.view'),
    ('OPS_MANAGER', 'calendar.manage'),
    ('OPS_MANAGER', 'dispatch.manage'),
    ('OPS_MANAGER', 'ops.assign'),
    ('OPS_MANAGER', 'ops.execute'),
    ('OPS_MANAGER', 'inspection.review'),
    ('OPS_MANAGER', 'inspection.submit'),
    ('DISPATCHER', 'admin.access'),
    ('DISPATCHER', 'order.view'),
    ('DISPATCHER', 'dispatch.manage'),
    ('DISPATCHER', 'ops.assign'),
    ('FINANCE', 'admin.access'),
    ('FINANCE', 'order.view'),
    ('FINANCE', 'finance.manage'),
    ('FINANCE', 'refund.execute'),
    ('FINANCE', 'payout.execute'),
    ('FINANCE', 'deduction.approve'),
    ('CATALOG', 'admin.access'),
    ('CATALOG', 'valuation.review'),
    ('CATALOG', 'catalog.manage'),
    ('CATALOG', 'pricing.set'),
    ('CATALOG', 'publication.approve'),
    ('IDENTITY_REVIEWER', 'admin.access'),
    ('IDENTITY_REVIEWER', 'identity.review'),
    ('IDENTITY_REVIEWER', 'media.private.read'),
    ('IDENTITY_REVIEWER', 'compliance.review'),
    ('SUPPORT', 'admin.access'),
    ('SUPPORT', 'order.view');
