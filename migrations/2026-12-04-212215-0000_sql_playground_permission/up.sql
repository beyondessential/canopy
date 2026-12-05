-- The SQL playground has a permission of its own. Its handlers needed Write on
-- Canopy settings before, so every role holding that is given it, which keeps
-- the playground with exactly those who had it.
INSERT INTO role_permissions (role_id, noun, verb)
SELECT role_id, 'sql_playground', 'read'
FROM role_permissions
WHERE noun = 'canopy_settings' AND verb = 'write'
ON CONFLICT DO NOTHING;
