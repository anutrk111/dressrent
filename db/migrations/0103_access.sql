CREATE TABLE permissions (
    key text PRIMARY KEY,
    description text NOT NULL
);
CREATE TABLE roles (
    key text PRIMARY KEY,
    description text NOT NULL
);
CREATE TABLE role_permissions (
    role_key text NOT NULL REFERENCES roles (key),
    permission_key text NOT NULL REFERENCES permissions (key),
    PRIMARY KEY (role_key, permission_key)
);
CREATE TABLE role_bindings (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES users (id),
    role_key text NOT NULL REFERENCES roles (key),
    city_id uuid REFERENCES cities (id),
    boutique_id uuid REFERENCES boutiques (id),
    granted_by uuid REFERENCES users (id),
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX role_bindings_unique ON role_bindings
    (user_id, role_key, COALESCE(city_id, '00000000-0000-0000-0000-000000000000'), COALESCE(boutique_id, '00000000-0000-0000-0000-000000000000'));

CREATE TABLE boutique_memberships (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    boutique_id uuid NOT NULL REFERENCES boutiques (id),
    user_id uuid NOT NULL REFERENCES users (id),
    scopes text[] NOT NULL DEFAULT '{}',
    granted_by uuid REFERENCES users (id),
    created_at timestamptz NOT NULL DEFAULT now(),
    revoked_at timestamptz,
    UNIQUE (boutique_id, user_id)
);

INSERT INTO permissions (key, description) VALUES
    ('compliance.review', 'Approve individual/boutique compliance'),
    ('pricing.set', 'Set rent and deposit'),
    ('owner_share.set', 'Set owner percentage'),
    ('publication.approve', 'Approve listing publication'),
    ('calendar.manage', 'Manage availability and slots'),
    ('dispatch.manage', 'Assign and reassign tasks'),
    ('task.perform', 'Perform assigned field handovers'),
    ('inspection.submit', 'Submit return assessments'),
    ('deduction.approve', 'Approve deduction amounts'),
    ('finance.manage', 'Approve refunds and payouts'),
    ('identity.review', 'Read private identity evidence'),
    ('media.private.read', 'Read private media'),
    ('policy.manage', 'Change system rules'),
    ('boutique.members.manage', 'Grant boutique membership scopes'),
    ('admin.access', 'Administrative portal access');
INSERT INTO roles (key, description) VALUES
    ('ADMIN', 'Full administrative access'),
    ('FIELD_STAFF', 'Assigned field task execution');
INSERT INTO role_permissions (role_key, permission_key)
    SELECT 'ADMIN', key FROM permissions;
INSERT INTO role_permissions (role_key, permission_key) VALUES
    ('FIELD_STAFF', 'task.perform'),
    ('FIELD_STAFF', 'inspection.submit');
