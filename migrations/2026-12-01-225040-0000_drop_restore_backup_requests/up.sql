-- A one-off request is a machine's "back up now"; a restore is operator-directed
-- through the restore window and never travelled through this queue, so a
-- restore row was stored and never delivered.
DELETE FROM backup_requests WHERE purpose <> 'backup';
ALTER TABLE backup_requests DROP CONSTRAINT backup_requests_pkey;
ALTER TABLE backup_requests DROP COLUMN purpose;
ALTER TABLE backup_requests ADD CONSTRAINT backup_requests_pkey PRIMARY KEY (machine_id, type);
