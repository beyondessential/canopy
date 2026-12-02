DROP TABLE grant_roles;
DROP TABLE grants;
DROP TABLE holdings;
DROP TABLE role_permissions;
DROP TABLE roles;
DROP TABLE credentials;

-- Person and fleet query agent principals have no device to go back to.
DELETE FROM principals WHERE kind IN ('person', 'fleet_query_agent');

DROP INDEX principals_name_key;
ALTER TABLE principals
	DROP CONSTRAINT principals_suspension_check,
	DROP CONSTRAINT principals_name_check,
	DROP CONSTRAINT principals_kind_check,
	DROP COLUMN last_matched_at,
	DROP COLUMN suspended_reason,
	DROP COLUMN suspended_by,
	DROP COLUMN suspended_at,
	DROP COLUMN name,
	DROP COLUMN kind;
ALTER TABLE principals ALTER COLUMN role SET NOT NULL;

ALTER INDEX principals_pkey RENAME TO devices_pkey;
ALTER TABLE principals RENAME TO devices;
