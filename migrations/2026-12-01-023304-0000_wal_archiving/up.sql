-- Archive credentials are issued and recorded beside backup and restore ones.
ALTER TABLE backup_credential_issuances
	DROP CONSTRAINT backup_credential_issuances_purpose_check,
	ADD CONSTRAINT backup_credential_issuances_purpose_check
		CHECK (purpose IN ('backup', 'restore', 'archive'));

-- The WAL archiving switch, one row per layer that is set. A row with neither
-- a group nor a machine is the fleet default; no such row means off. Keyed by
-- machine, so a machine's setting follows it to another group.
CREATE TABLE wal_archiving_switch (
	id              BIGSERIAL PRIMARY KEY,
	server_group_id UUID REFERENCES server_groups(id) ON DELETE CASCADE,
	machine_id      UUID REFERENCES machines(id) ON DELETE CASCADE,
	enabled         BOOLEAN NOT NULL,
	set_by          TEXT,
	set_at          TIMESTAMPTZ NOT NULL DEFAULT now(),
	CHECK (num_nonnulls(server_group_id, machine_id) <= 1)
);
CREATE UNIQUE INDEX wal_archiving_switch_fleet
	ON wal_archiving_switch ((true)) WHERE server_group_id IS NULL AND machine_id IS NULL;
CREATE UNIQUE INDEX wal_archiving_switch_group
	ON wal_archiving_switch (server_group_id) WHERE server_group_id IS NOT NULL;
CREATE UNIQUE INDEX wal_archiving_switch_machine
	ON wal_archiving_switch (machine_id) WHERE machine_id IS NOT NULL;

-- Each archive a machine reported, by group, machine and system identifier:
-- what the cluster last reported, the stall and due tracking derived from its
-- reports, and what the latest inspection of its storage found.
CREATE TABLE wal_archives (
	id                    UUID PRIMARY KEY DEFAULT gen_random_uuid(),
	group_id              UUID NOT NULL REFERENCES server_groups(id) ON DELETE CASCADE,
	machine_id            UUID NOT NULL REFERENCES machines(id) ON DELETE CASCADE,
	system_identifier     TEXT NOT NULL,
	base_type             TEXT NOT NULL,
	major_version         INTEGER NOT NULL,
	segment_size          BIGINT NOT NULL DEFAULT 16777216,
	state                 TEXT NOT NULL
		CHECK (state IN ('not-ready', 'ready', 'waiting-restart', 'archiving')),
	not_ready_reason      TEXT,
	timeline              BIGINT,
	written_lsn           TEXT,
	writing_segment       TEXT,
	last_archived_segment TEXT,
	last_archived_at      TIMESTAMPTZ,
	current               BOOLEAN NOT NULL DEFAULT true,
	first_reported_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
	last_reported_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
	state_since           TIMESTAMPTZ NOT NULL DEFAULT now(),
	timelines_seen        BIGINT[] NOT NULL DEFAULT '{}',
	-- The last segment reported archived when the cluster was last seen to
	-- have caught up, so a report naming another one has made progress.
	pending_from_segment  TEXT,
	pending_since         TIMESTAMPTZ,
	stalled_since         TIMESTAMPTZ,
	base_due_since        TIMESTAMPTZ,
	inspected_at          TIMESTAMPTZ,
	size_bytes            BIGINT,
	newest_segment        TEXT,
	newest_landed_at      TIMESTAMPTZ,
	history_timelines     BIGINT[] NOT NULL DEFAULT '{}',
	-- The latest inspection's gaps, recoverable ranges and base backups, as
	-- the jobs worked them out from the listing.
	analysis              JSONB,
	-- When an inspection last found a base backup for the archive. Never
	-- cleared, so an archive whose base backups have all expired can be told
	-- from one whose base backups were never read at all.
	base_backup_seen_at   TIMESTAMPTZ,
	UNIQUE (group_id, machine_id, system_identifier)
);
-- Not partial on current: a status push reads and locks every archive the
-- machine has, current or not, and the view lists them all.
CREATE INDEX wal_archives_machine ON wal_archives (machine_id);

-- An inspection's inventory of an archive, as contiguous runs of segments on
-- one timeline. A gap is the space between two runs on a timeline.
CREATE TABLE wal_archive_spans (
	archive_id      UUID NOT NULL REFERENCES wal_archives(id) ON DELETE CASCADE,
	timeline        BIGINT NOT NULL,
	first_segment   TEXT NOT NULL,
	last_segment    TEXT NOT NULL,
	first_landed_at TIMESTAMPTZ NOT NULL,
	last_landed_at  TIMESTAMPTZ NOT NULL,
	PRIMARY KEY (archive_id, first_segment)
);

-- The archiving schedule chain's layers: one row per layer that is set. The
-- fleet layer falls back to weekly for a type with no row.
CREATE TABLE backup_archiving_schedules (
	id         BIGSERIAL PRIMARY KEY,
	layer      TEXT NOT NULL CHECK (layer IN ('fleet', 'group', 'machine')),
	type       TEXT NOT NULL,
	group_id   UUID REFERENCES server_groups(id) ON DELETE CASCADE,
	machine_id UUID REFERENCES machines(id) ON DELETE CASCADE,
	interval   INTERVAL,
	cron       TEXT,
	zone       TEXT,
	updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
	CHECK (
		(layer = 'fleet' AND group_id IS NULL AND machine_id IS NULL)
		OR (layer = 'group' AND group_id IS NOT NULL AND machine_id IS NULL)
		OR (layer = 'machine' AND machine_id IS NOT NULL AND group_id IS NULL)
	)
);
CREATE UNIQUE INDEX backup_archiving_schedules_fleet
	ON backup_archiving_schedules (type) WHERE layer = 'fleet';
CREATE UNIQUE INDEX backup_archiving_schedules_group
	ON backup_archiving_schedules (group_id, type) WHERE layer = 'group';
CREATE UNIQUE INDEX backup_archiving_schedules_machine
	ON backup_archiving_schedules (machine_id, type) WHERE layer = 'machine';

ALTER TABLE backup_schedule_history
	ADD COLUMN chain TEXT NOT NULL DEFAULT 'ordinary'
		CHECK (chain IN ('ordinary', 'archiving'));

-- Which schedule chain a machine follows for a type, and since when, so a move
-- between chains counts as the schedule taking effect. No row is ordinary.
CREATE TABLE machine_schedule_chain (
	machine_id UUID NOT NULL REFERENCES machines(id) ON DELETE CASCADE,
	type       TEXT NOT NULL,
	chain      TEXT NOT NULL CHECK (chain IN ('ordinary', 'archiving')),
	since      TIMESTAMPTZ NOT NULL DEFAULT now(),
	PRIMARY KEY (machine_id, type)
);

-- Where replay from a base backup starts, from its snapshot's tags; null for a
-- snapshot that does not carry all four.
ALTER TABLE backup_repo_observed_snapshots
	ADD COLUMN system_identifier TEXT,
	ADD COLUMN wal_timeline      BIGINT,
	ADD COLUMN wal_start         TEXT,
	ADD COLUMN wal_segment_size  BIGINT;

-- An archive's base backups take each snapshot's moment from the earliest run
-- in the group that reported it, looked up per snapshot on every inspection.
CREATE INDEX backup_runs_group_snapshot
	ON backup_runs (group_id, snapshot_id, reported_at);
