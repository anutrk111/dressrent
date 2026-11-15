-- Worker control plane (megaplan P3): heartbeats, pause scopes, permissions.
CREATE TABLE worker_heartbeats (
    worker_id text NOT NULL,
    loop_kind text NOT NULL,
    last_tick_at timestamptz NOT NULL,
    meta jsonb NOT NULL DEFAULT '{}',
    PRIMARY KEY (worker_id, loop_kind)
);
CREATE TABLE worker_controls (
    scope text PRIMARY KEY CHECK (scope IN ('outbox','scheduled','tryon_sweep')),
    paused boolean NOT NULL DEFAULT false,
    reason text,
    actor uuid,
    updated_at timestamptz NOT NULL DEFAULT now()
);
ALTER TABLE outbox_events ADD COLUMN IF NOT EXISTS last_error text;
INSERT INTO worker_controls (scope) VALUES ('outbox'),('scheduled'),('tryon_sweep');
INSERT INTO permissions (key, description) VALUES
    ('worker.view', 'View worker health and queue observability'),
    ('worker.control', 'Pause/resume worker scopes and retry dead-letter items');
INSERT INTO role_permissions (role_key, permission_key) VALUES
    ('ADMIN','worker.view'), ('OPS_MANAGER','worker.view'),
    ('ADMIN','worker.control');
