-- The grants a migration seeds and the roles they give. Truncating the server
-- groups cascades to every grant, so the seed binary and the end-to-end seed put
-- these back from this file; a test holds the migration to the same text.

INSERT INTO grants (origin, name, is_default, capability_key, capability_operator, capability_value)
VALUES
	('tailnet', 'admin', false, 'admin', 'equals', 'true'::jsonb),
	('tailnet', 'pm', false, 'pm', 'equals', 'true'::jsonb);
INSERT INTO grants (origin, is_default) VALUES ('tailnet', true), ('machine', true);

INSERT INTO grant_roles (grant_id, role_id)
SELECT g.id, r.id
FROM grants g
JOIN roles r ON (
	(g.origin = 'tailnet' AND g.name = 'admin' AND r.name = 'admin')
	OR (g.origin = 'tailnet' AND g.name = 'pm' AND r.name = 'pm')
	OR (g.origin = 'tailnet' AND g.is_default AND r.name = 'everyone')
	OR (g.origin = 'machine' AND g.is_default AND r.name = 'fleet-machine')
);
