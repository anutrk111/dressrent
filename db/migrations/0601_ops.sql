-- Staff task assignments for physical workflows (docs/03, ops roles).
CREATE TABLE staff_tasks (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    kind text NOT NULL CHECK (kind IN ('COLLECTION', 'CLEANING', 'DELIVERY', 'PICKUP', 'INSPECTION')),
    order_item_id uuid REFERENCES order_items (id),
    unit_id uuid REFERENCES garment_units (id),
    visit_id uuid REFERENCES visits (id),
    assigned_to uuid REFERENCES users (id),
    state text NOT NULL DEFAULT 'OPEN'
        CHECK (state IN ('OPEN', 'IN_PROGRESS', 'COMPLETED', 'CANCELLED')),
    notes text,
    created_by uuid REFERENCES users (id),
    created_at timestamptz NOT NULL DEFAULT now(),
    completed_at timestamptz
);
-- Append-only custody chain (BR-34, audit). Every custody move is an event.
CREATE TABLE custody_events (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    unit_id uuid NOT NULL REFERENCES garment_units (id),
    from_custody text NOT NULL,
    to_custody text NOT NULL,
    task_id uuid REFERENCES staff_tasks (id),
    actor_id uuid NOT NULL REFERENCES users (id),
    note text,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX custody_events_unit ON custody_events (unit_id);
-- Cleaning coordination: batch units to a cleaner and back (BR-33).
CREATE TABLE cleaning_jobs (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    cleaner_name text NOT NULL,
    state text NOT NULL DEFAULT 'OPEN'
        CHECK (state IN ('OPEN', 'RETURNED')),
    dispatched_at timestamptz,
    returned_at timestamptz
);
CREATE TABLE cleaning_job_items (
    job_id uuid NOT NULL REFERENCES cleaning_jobs (id),
    unit_id uuid NOT NULL REFERENCES garment_units (id),
    PRIMARY KEY (job_id, unit_id)
);
INSERT INTO permissions (key, description) VALUES
    ('ops.assign', 'Assign staff tasks'),
    ('ops.execute', 'Complete custody/cleaning tasks');
INSERT INTO role_permissions (role_key, permission_key)
    SELECT 'ADMIN', key FROM permissions WHERE key IN ('ops.assign', 'ops.execute');
