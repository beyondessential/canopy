-- The Kubernetes cluster relay is taken out (spec K8S). A cluster stays as a
-- host and a check target, a name and a down threshold; what tied it to a relay
-- goes: the relay's identity, the registration a relay confirmed, and when a
-- relay last answered. The relay devices themselves are left as principals
-- holding nothing, for an administrator to delete.
ALTER TABLE kubernetes_clusters
	DROP COLUMN relay_identity_id,
	DROP COLUMN registered_at,
	DROP COLUMN last_answered_at;

-- The relay role and the two nouns only the relay and the cluster registry
-- used. Deleting the role takes its permissions and holdings with it.
DELETE FROM roles WHERE name = 'relay';
DELETE FROM role_permissions WHERE noun IN ('kubernetes_clusters', 'cluster_relay_connection');
