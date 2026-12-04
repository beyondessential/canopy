-- The code no longer reads the old access tables or the device role and tailnet
-- columns: every identity is a principal, and what it may do is its holdings
-- and credentials. The triggers that mirrored writes to the old tables into the
-- new ones went with their last writer, so they go first.
DROP TRIGGER mcp_tokens_mirror ON mcp_tokens;
DROP FUNCTION mirror_mcp_token();
DROP TRIGGER access_list_entries_mirror ON access_list_entries;
DROP FUNCTION mirror_access_list();
DROP TRIGGER principals_device_mirror ON principals;
DROP FUNCTION mirror_device_identity();
DROP TRIGGER device_keys_mirror ON device_keys;
DROP FUNCTION mirror_device_key();

DROP TABLE access_list_entries;
DROP TYPE access_level;
DROP TABLE mcp_tokens;
DROP TABLE device_keys;

-- Dropping a column takes the constraint and the indexes over it.
ALTER TABLE principals
	DROP COLUMN role,
	DROP COLUMN tailscale_node_id,
	DROP COLUMN tailscale_node_name,
	DROP COLUMN tailscale_tailnet;
