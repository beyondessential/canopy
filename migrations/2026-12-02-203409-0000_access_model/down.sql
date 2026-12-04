DROP TABLE grant_roles;
DROP TABLE grants;
DROP TABLE holdings;
DROP TABLE role_permissions;
DROP TABLE roles;
DROP TABLE credentials;

-- Person and fleet query agent principals have no device to go back to.
DELETE FROM principals WHERE kind IN ('person', 'fleet_query_agent');

-- The new code writes a machine principal with no role, which the old column
-- required, so the rows it made are given the role the old model called that
-- kind. One of another kind with no role is a row the old model had none of.
-- Read while `kind` is still here, before the columns go.
UPDATE principals SET role = 'machine' WHERE role IS NULL AND kind = 'machine';
DELETE FROM principals WHERE role IS NULL;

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
