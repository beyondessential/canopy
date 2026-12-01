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
