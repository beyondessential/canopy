DROP INDEX backup_runs_group_snapshot;
ALTER TABLE backup_repo_observed_snapshots
	DROP COLUMN system_identifier,
	DROP COLUMN wal_timeline,
	DROP COLUMN wal_start,
	DROP COLUMN wal_segment_size;
DROP TABLE machine_schedule_chain;
ALTER TABLE backup_schedule_history DROP COLUMN chain;
DROP TABLE backup_archiving_schedules;
DROP TABLE wal_archive_spans;
DROP TABLE wal_archives;
DROP TABLE wal_archiving_switch;
DELETE FROM backup_credential_issuances WHERE purpose = 'archive';
ALTER TABLE backup_credential_issuances
	DROP CONSTRAINT backup_credential_issuances_purpose_check,
	ADD CONSTRAINT backup_credential_issuances_purpose_check
		CHECK (purpose IN ('backup', 'restore'));
