-- safe default: new admin_users rows must not get wildcard SUPER_ADMIN
ALTER TABLE admin_users ALTER COLUMN role SET DEFAULT 'SUPPORT';
