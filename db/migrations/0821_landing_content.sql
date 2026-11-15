-- Landing page CMS (megaplan P4).
CREATE TABLE landing_sections (
    key text PRIMARY KEY,
    payload jsonb NOT NULL DEFAULT '{}',
    status text NOT NULL DEFAULT 'draft' CHECK (status IN ('draft','published','unpublished')),
    version integer NOT NULL DEFAULT 1,
    updated_by uuid,
    updated_at timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE landing_section_versions (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    section_key text NOT NULL REFERENCES landing_sections(key),
    version integer NOT NULL,
    payload jsonb NOT NULL,
    status text NOT NULL,
    actor uuid,
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (section_key, version)
);
INSERT INTO permissions (key, description) VALUES ('content.manage', 'Manage landing page content sections');
INSERT INTO role_permissions (role_key, permission_key) VALUES ('ADMIN','content.manage'), ('CATALOG','content.manage');
