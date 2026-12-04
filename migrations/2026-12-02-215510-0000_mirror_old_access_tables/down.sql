DROP TRIGGER mcp_tokens_mirror ON mcp_tokens;
DROP FUNCTION mirror_mcp_token();
DROP TRIGGER access_list_entries_mirror ON access_list_entries;
DROP FUNCTION mirror_access_list();
DROP TRIGGER principals_device_mirror ON principals;
DROP FUNCTION mirror_device_identity();
DROP TRIGGER device_keys_mirror ON device_keys;
DROP FUNCTION mirror_device_key();
