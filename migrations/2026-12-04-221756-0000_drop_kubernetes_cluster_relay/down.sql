-- A cluster's relay identity is not recoverable, so a reverted cluster has
-- none; the column comes back nullable, and every cluster returns registered.
ALTER TABLE kubernetes_clusters
	ADD COLUMN relay_identity_id UUID UNIQUE REFERENCES principals (id) ON DELETE CASCADE,
	ADD COLUMN registered_at TIMESTAMPTZ,
	ADD COLUMN last_answered_at TIMESTAMPTZ;
UPDATE kubernetes_clusters SET registered_at = created_at;

INSERT INTO roles (name) VALUES ('relay');
INSERT INTO role_permissions (role_id, noun, verb)
SELECT r.id, 'cluster_relay_connection', 'write' FROM roles r WHERE r.name = 'relay';

INSERT INTO role_permissions (role_id, noun, verb)
SELECT r.id, 'kubernetes_clusters', v.verb
FROM roles r CROSS JOIN (VALUES ('read'), ('write')) AS v (verb)
WHERE r.name = 'admin';
INSERT INTO role_permissions (role_id, noun, verb)
SELECT r.id, 'kubernetes_clusters', 'read' FROM roles r WHERE r.name = 'everyone';
