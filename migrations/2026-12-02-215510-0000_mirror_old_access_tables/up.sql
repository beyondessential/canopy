-- While the code that manages devices, device keys, access lists and fleet query
-- tokens still writes the tables of the old access model, each write is mirrored
-- into the principals, credentials and holdings that authentication reads
-- (`access_model` copied what they held when it ran). The triggers go, with the
-- tables, when the code stops writing them.

-- A device key is an enrolled key credential with the same id: disabling it
-- revokes it, and when it last authenticated is when its credential last matched.
CREATE FUNCTION mirror_device_key() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
	IF TG_OP = 'DELETE' THEN
		DELETE FROM credentials WHERE id = OLD.id;
		RETURN OLD;
	END IF;
	INSERT INTO credentials
		(id, principal_id, kind, name, created_at, updated_at, revoked_at,
		 last_matched_at, key_data)
	VALUES
		(NEW.id, NEW.device_id, 'enrolled_key', NEW.name, NEW.created_at, NEW.updated_at,
		 CASE WHEN NEW.is_active THEN NULL ELSE now() END, NEW.last_authenticated_at,
		 NEW.key_data)
	ON CONFLICT (id) DO UPDATE SET
		principal_id = EXCLUDED.principal_id,
		name = EXCLUDED.name,
		key_data = EXCLUDED.key_data,
		revoked_at = CASE
			WHEN NEW.is_active THEN NULL
			ELSE COALESCE(credentials.revoked_at, now())
		END;
	RETURN NEW;
END $$;

CREATE TRIGGER device_keys_mirror
	AFTER INSERT OR UPDATE OR DELETE ON device_keys
	FOR EACH ROW EXECUTE FUNCTION mirror_device_key();

-- A device's tailnet node is a tailnet node credential, and its role the
-- direct holding of the role that carries the same access.
CREATE FUNCTION mirror_device_identity() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
	IF TG_OP = 'INSERT'
		OR OLD.tailscale_node_id IS DISTINCT FROM NEW.tailscale_node_id
		OR OLD.tailscale_node_name IS DISTINCT FROM NEW.tailscale_node_name
		OR OLD.tailscale_tailnet IS DISTINCT FROM NEW.tailscale_tailnet
	THEN
		IF NEW.tailscale_node_id IS NULL THEN
			DELETE FROM credentials WHERE principal_id = NEW.id AND kind = 'tailnet_node';
		ELSE
			UPDATE credentials
			SET node_id = NEW.tailscale_node_id, node_name = NEW.tailscale_node_name,
				tailnet = NEW.tailscale_tailnet
			WHERE principal_id = NEW.id AND kind = 'tailnet_node' AND revoked_at IS NULL;
			IF NOT FOUND THEN
				INSERT INTO credentials (principal_id, kind, node_id, node_name, tailnet)
				VALUES (NEW.id, 'tailnet_node', NEW.tailscale_node_id,
					NEW.tailscale_node_name, NEW.tailscale_tailnet);
			END IF;
		END IF;
	END IF;

	IF NEW.role IS NOT NULL
		AND (TG_OP = 'INSERT' OR OLD.role IS DISTINCT FROM NEW.role)
	THEN
		DELETE FROM holdings WHERE principal_id = NEW.id AND reason = 'device role';
		INSERT INTO holdings (principal_id, role_id, reason, given_by)
		SELECT NEW.id, r.id, 'device role', 'device role'
		FROM roles r
		WHERE r.name = CASE NEW.role
			WHEN 'admin' THEN 'admin'
			WHEN 'releaser' THEN 'releaser'
			WHEN 'backup-restore' THEN 'restore-consumer'
			WHEN 'relay' THEN 'relay'
		END;
	END IF;
	RETURN NEW;
END $$;

CREATE TRIGGER principals_device_mirror
	AFTER INSERT OR UPDATE OF role, tailscale_node_id, tailscale_node_name, tailscale_tailnet
	ON principals
	FOR EACH ROW EXECUTE FUNCTION mirror_device_identity();

-- A login on an access list is a person principal holding the list's role.
CREATE FUNCTION mirror_access_list() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
	who UUID;
BEGIN
	IF TG_OP = 'DELETE' THEN
		DELETE FROM holdings h USING principals p, roles r
		WHERE h.principal_id = p.id AND h.role_id = r.id AND p.kind = 'person'
			AND lower(p.name) = lower(OLD.login) AND r.name = OLD.level::text
			AND h.reason = 'access list';
		RETURN OLD;
	END IF;
	SELECT c.principal_id INTO who FROM credentials c
	WHERE c.kind = 'tailnet_login' AND lower(c.login) = lower(NEW.login)
		AND c.revoked_at IS NULL;
	IF who IS NULL THEN
		INSERT INTO principals (kind, name) VALUES ('person', NEW.login) RETURNING id INTO who;
		INSERT INTO credentials (principal_id, kind, login) VALUES (who, 'tailnet_login', NEW.login);
	END IF;
	INSERT INTO holdings (principal_id, role_id, reason, given_by)
	SELECT who, r.id, 'access list', 'access list' FROM roles r WHERE r.name = NEW.level::text
	ON CONFLICT (principal_id, role_id) DO NOTHING;
	RETURN NEW;
END $$;

CREATE TRIGGER access_list_entries_mirror
	AFTER INSERT OR DELETE ON access_list_entries
	FOR EACH ROW EXECUTE FUNCTION mirror_access_list();

-- A fleet query token is a fleet query agent principal holding its token as a
-- bearer token credential, `everyone`, and the roles its grants name.
CREATE FUNCTION mirror_mcp_token() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
	who UUID;
	taken TEXT;
BEGIN
	IF TG_OP = 'INSERT' THEN
		taken := NEW.name;
		IF EXISTS (SELECT 1 FROM principals WHERE lower(name) = lower(NEW.name)) THEN
			taken := NEW.name || '-' || left(NEW.id::text, 8);
		END IF;
		INSERT INTO principals (kind, name) VALUES ('fleet_query_agent', taken) RETURNING id INTO who;
		INSERT INTO credentials
			(id, principal_id, kind, name, created_at, created_by, revoked_at,
			 last_matched_at, token_digest, expires_at)
		VALUES
			(NEW.id, who, 'bearer_token', NEW.name, NEW.created_at, NEW.created_by,
			 NEW.revoked_at, NEW.last_used_at, NEW.token_hash, NEW.expires_at);
		INSERT INTO holdings (principal_id, role_id, reason, given_by)
		SELECT who, r.id, 'fleet query token', 'token'
		FROM roles r WHERE r.name = 'everyone' OR r.name = ANY (NEW.grants);
		RETURN NEW;
	END IF;
	IF TG_OP = 'DELETE' THEN
		DELETE FROM principals WHERE id = (SELECT principal_id FROM credentials WHERE id = OLD.id);
		RETURN OLD;
	END IF;
	UPDATE credentials
	SET revoked_at = NEW.revoked_at, revoked_by = CASE WHEN NEW.revoked_at IS NULL THEN NULL ELSE revoked_by END,
		last_matched_at = NEW.last_used_at
	WHERE id = NEW.id;
	RETURN NEW;
END $$;

CREATE TRIGGER mcp_tokens_mirror
	AFTER INSERT OR UPDATE OR DELETE ON mcp_tokens
	FOR EACH ROW EXECUTE FUNCTION mirror_mcp_token();
