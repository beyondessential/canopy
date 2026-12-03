-- One age identity per base backup run, minted with the run's backup
-- credentials. The recipient is public and held here; the identity is held in
-- the secret store under `secret_ref`, the Secret named for the archive, and
-- is never in the database.
CREATE TABLE wal_base_keys (
	run_id     UUID PRIMARY KEY,
	group_id   UUID NOT NULL REFERENCES server_groups(id) ON DELETE CASCADE,
	archive_id UUID NOT NULL REFERENCES wal_archives(id) ON DELETE CASCADE,
	recipient  TEXT NOT NULL,
	secret_ref TEXT NOT NULL,
	minted_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX ON wal_base_keys (archive_id, minted_at);
CREATE INDEX ON wal_base_keys (group_id);
