-- CR-2-07: reconcile body_hash with the actual immutable body content and
-- freeze published agreement versions. Historical offer_acceptances keep
-- their recorded agreement_hash (they were accepted under that hash);
-- the versions themselves now hash their real bodies.
-- NOTE: sqlx migrations cannot call extension functions; compute the hash
-- in the migration driver or via a deterministic expression. Here we use
-- the built-in sha256() via pgcrypto (already required by the schema).
CREATE EXTENSION IF NOT EXISTS pgcrypto;

-- Recompute body_hash = sha256(body) for every version whose stored hash
-- was the empty/placeholder seed. Versions referenced by offer_acceptances
-- are historical — the acceptance row pins the hash it was accepted under,
-- so reconciling the version row does not rewrite accepted terms.
UPDATE agreement_versions
SET body_hash = digest(body, 'sha256')
WHERE body_hash != digest(body, 'sha256');

-- Published agreement content is immutable: a new version row is the only
-- supported way to change terms.
CREATE OR REPLACE FUNCTION agreement_versions_immutable()
RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'agreement_versions rows are immutable — create a new version';
END;
$$;

CREATE TRIGGER agreement_versions_no_update
    BEFORE UPDATE OR DELETE ON agreement_versions
    FOR EACH ROW EXECUTE FUNCTION agreement_versions_immutable();
