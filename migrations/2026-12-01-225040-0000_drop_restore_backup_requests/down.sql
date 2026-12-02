ALTER TABLE backup_requests DROP CONSTRAINT backup_requests_pkey;
ALTER TABLE backup_requests
	ADD COLUMN purpose TEXT NOT NULL DEFAULT 'backup' CHECK (purpose IN ('backup', 'restore'));
ALTER TABLE backup_requests ALTER COLUMN purpose DROP DEFAULT;
ALTER TABLE backup_requests ADD CONSTRAINT backup_requests_pkey PRIMARY KEY (machine_id, type, purpose);
