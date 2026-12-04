-- The access model (spec ACC, ACCROL, ACCGRT): principals hold credentials and
-- roles, directly or through grants, and a role is a set of Read and Write on
-- a catalogue of nouns.
--
-- The tables the old model reads (`access_list_entries`, `device_keys`,
-- `mcp_tokens`, `principals.role` and the tailnet node columns) stay while the
-- code still reads them, and are dropped once it does not; what this migration
-- gives the new tables is a copy of them, so every identity keeps the access it
-- had.

--------------------------------------------------------------------------------
-- Principals
--------------------------------------------------------------------------------

-- A device keeps its id as the id of its principal, so the tables that point at
-- a device keep pointing at the same rows. The columns they hold stay named
-- `device_id`: each still names a principal acting on the device API.
ALTER TABLE devices RENAME TO principals;
ALTER INDEX devices_pkey RENAME TO principals_pkey;

-- The device role belongs to device principals alone.
ALTER TABLE principals ALTER COLUMN role DROP NOT NULL;

ALTER TABLE principals
	ADD COLUMN kind TEXT,
	ADD COLUMN name TEXT,
	ADD COLUMN suspended_at TIMESTAMPTZ,
	ADD COLUMN suspended_by TEXT,
	ADD COLUMN suspended_reason TEXT,
	ADD COLUMN last_matched_at TIMESTAMPTZ;

-- Each login on an access list becomes a person principal, named by its login.
-- They are made first, so a login keeps its name against a device's.
INSERT INTO principals (id, kind, name, role)
SELECT gen_random_uuid(), 'person', e.login, NULL
FROM (SELECT DISTINCT login FROM access_list_entries) e;

-- A principal bound to a live or archived machine is that machine's principal;
-- the rest of the devices are services.
UPDATE principals
SET kind = CASE
	WHEN EXISTS (SELECT 1 FROM machines m WHERE m.device_id = principals.id)
		THEN 'machine'
	ELSE 'service'
END
WHERE kind IS NULL;

-- A machine principal is named by its machine, a service by its role and the
-- start of its id. A name another principal already holds takes the start of
-- the id as well, so the names stay unique ignoring case.
WITH candidate AS (
	SELECT
		p.id,
		p.created_at,
		COALESCE(
			(SELECT m.name FROM machines m WHERE m.device_id = p.id LIMIT 1),
			COALESCE(p.role, 'service') || '-' || left(p.id::text, 8)
		) AS name
	FROM principals p
	WHERE p.name IS NULL
), ranked AS (
	SELECT
		c.id,
		c.name,
		row_number() OVER (PARTITION BY lower(c.name) ORDER BY c.created_at, c.id) AS n,
		EXISTS (SELECT 1 FROM principals o WHERE o.kind = 'person' AND lower(o.name) = lower(c.name)) AS taken
	FROM candidate c
)
UPDATE principals
SET name = CASE
	WHEN ranked.n = 1 AND NOT ranked.taken THEN ranked.name
	ELSE ranked.name || '-' || left(principals.id::text, 8)
END
FROM ranked
WHERE principals.id = ranked.id;

ALTER TABLE principals
	ALTER COLUMN kind SET NOT NULL,
	ALTER COLUMN name SET NOT NULL,
	ADD CONSTRAINT principals_kind_check
		CHECK (kind IN ('person', 'machine', 'service', 'ci_workflow', 'fleet_query_agent')),
	ADD CONSTRAINT principals_name_check CHECK (btrim(name) <> ''),
	ADD CONSTRAINT principals_suspension_check CHECK (
		(suspended_at IS NULL) = (suspended_by IS NULL)
		AND (suspended_at IS NULL) = (suspended_reason IS NULL)
	);

CREATE UNIQUE INDEX principals_name_key ON principals (lower(name));

--------------------------------------------------------------------------------
-- Credentials
--------------------------------------------------------------------------------

-- One table, one nullable column set per kind, held to its kind by a CHECK.
CREATE TABLE credentials (
	id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
	principal_id UUID NOT NULL REFERENCES principals (id) ON DELETE CASCADE,
	kind TEXT NOT NULL CHECK (kind IN (
		'enrolled_key', 'tailnet_node', 'tailnet_tag', 'tailnet_login',
		'github_actions', 'bearer_token'
	)),
	name TEXT,
	created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
	updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
	created_by TEXT,
	revoked_at TIMESTAMPTZ,
	revoked_by TEXT,
	last_matched_at TIMESTAMPTZ,

	-- enrolled key
	key_data BYTEA,
	-- tailnet node
	node_id TEXT,
	node_name TEXT,
	tailnet TEXT,
	-- tailnet tag
	tag TEXT,
	-- tailnet login
	login TEXT,
	-- GitHub Actions claim
	repository TEXT,
	workflow_file TEXT,
	environment TEXT,
	-- bearer token
	token_digest BYTEA,
	expires_at TIMESTAMPTZ,

	CONSTRAINT credentials_kind_columns_check CHECK (
		CASE kind
			WHEN 'enrolled_key' THEN
				key_data IS NOT NULL
				AND num_nonnulls(node_id, node_name, tailnet, tag, login, repository,
					workflow_file, environment, token_digest, expires_at) = 0
			WHEN 'tailnet_node' THEN
				node_id IS NOT NULL
				AND num_nonnulls(key_data, tag, login, repository, workflow_file,
					environment, token_digest, expires_at) = 0
			WHEN 'tailnet_tag' THEN
				tag IS NOT NULL
				AND num_nonnulls(key_data, node_id, node_name, tailnet, login, repository,
					workflow_file, environment, token_digest, expires_at) = 0
			WHEN 'tailnet_login' THEN
				login IS NOT NULL
				AND num_nonnulls(key_data, node_id, node_name, tailnet, tag, repository,
					workflow_file, environment, token_digest, expires_at) = 0
			WHEN 'github_actions' THEN
				repository IS NOT NULL AND workflow_file IS NOT NULL
				AND num_nonnulls(key_data, node_id, node_name, tailnet, tag, login,
					token_digest, expires_at) = 0
			WHEN 'bearer_token' THEN
				token_digest IS NOT NULL AND expires_at IS NOT NULL
				AND num_nonnulls(key_data, node_id, node_name, tailnet, tag, login,
					repository, workflow_file, environment) = 0
		END
	),
	CONSTRAINT credentials_revocation_pair_check CHECK (
		revoked_at IS NOT NULL OR revoked_by IS NULL
	)
);

SELECT diesel_manage_updated_at('credentials');
CREATE INDEX credentials_principal_id ON credentials (principal_id);

-- A credential identical to a live one another principal holds is refused by
-- the index over its kind's identifying columns, so the database holds the
-- rule whichever path wrote the row.
CREATE UNIQUE INDEX credentials_enrolled_key_live ON credentials (key_data)
	WHERE kind = 'enrolled_key' AND revoked_at IS NULL;
CREATE UNIQUE INDEX credentials_tailnet_node_live ON credentials (node_id)
	WHERE kind = 'tailnet_node' AND revoked_at IS NULL;
CREATE UNIQUE INDEX credentials_tailnet_tag_live ON credentials (tag)
	WHERE kind = 'tailnet_tag' AND revoked_at IS NULL;
CREATE UNIQUE INDEX credentials_tailnet_login_live ON credentials (lower(login))
	WHERE kind = 'tailnet_login' AND revoked_at IS NULL;
CREATE UNIQUE INDEX credentials_github_actions_live
	ON credentials (repository, workflow_file, COALESCE(environment, ''))
	WHERE kind = 'github_actions' AND revoked_at IS NULL;
CREATE UNIQUE INDEX credentials_bearer_token_digest ON credentials (token_digest)
	WHERE kind = 'bearer_token';

-- Matching what a request presents reads the revoked credentials too, so that a
-- caller presenting one is told its credential was revoked rather than that it
-- has none. The indexes above cannot serve that read: each is partial on the
-- live rows. These carry the authentication path, one per kind, partial only on
-- the kind the lookup already names.
CREATE INDEX credentials_enrolled_key_match ON credentials (key_data)
	WHERE kind = 'enrolled_key';
CREATE INDEX credentials_tailnet_node_match ON credentials (node_id)
	WHERE kind = 'tailnet_node';
CREATE INDEX credentials_tailnet_tag_match ON credentials (tag)
	WHERE kind = 'tailnet_tag';
CREATE INDEX credentials_tailnet_login_match ON credentials (lower(login))
	WHERE kind = 'tailnet_login';
CREATE INDEX credentials_github_actions_match
	ON credentials (repository, workflow_file)
	WHERE kind = 'github_actions';

-- Each device key becomes an enrolled key credential, keeping its id, name and
-- last authenticated time. A key that was disabled is revoked, as of the
-- moment it last changed.
INSERT INTO credentials
	(id, principal_id, kind, name, created_at, updated_at, revoked_at,
	 last_matched_at, key_data)
SELECT
	k.id, k.device_id, 'enrolled_key', k.name, k.created_at, k.updated_at,
	CASE WHEN k.is_active THEN NULL ELSE k.updated_at END,
	k.last_authenticated_at, k.key_data
FROM device_keys k;

-- Each device's tailnet node becomes a tailnet node credential.
INSERT INTO credentials
	(principal_id, kind, created_at, updated_at, node_id, node_name, tailnet)
SELECT p.id, 'tailnet_node', p.updated_at, p.updated_at, p.tailscale_node_id,
	p.tailscale_node_name, p.tailscale_tailnet
FROM principals p
WHERE p.tailscale_node_id IS NOT NULL;

--------------------------------------------------------------------------------
-- Roles, holdings and grants
--------------------------------------------------------------------------------

CREATE TABLE roles (
	id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
	name TEXT NOT NULL CHECK (btrim(name) <> ''),
	created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
	updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
	suspended_at TIMESTAMPTZ,
	suspended_by TEXT,
	suspended_reason TEXT,
	CONSTRAINT roles_suspension_check CHECK (
		(suspended_at IS NULL) = (suspended_by IS NULL)
		AND (suspended_at IS NULL) = (suspended_reason IS NULL)
	)
);
SELECT diesel_manage_updated_at('roles');
CREATE UNIQUE INDEX roles_name_key ON roles (lower(name));

-- The noun is a name of the catalogue in code, which grows with the code, so it
-- is not checked here.
CREATE TABLE role_permissions (
	role_id UUID NOT NULL REFERENCES roles (id) ON DELETE CASCADE,
	noun TEXT NOT NULL,
	verb TEXT NOT NULL CHECK (verb IN ('read', 'write')),
	PRIMARY KEY (role_id, noun, verb)
);

CREATE TABLE holdings (
	id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
	principal_id UUID NOT NULL REFERENCES principals (id) ON DELETE CASCADE,
	role_id UUID NOT NULL REFERENCES roles (id) ON DELETE CASCADE,
	ends_at TIMESTAMPTZ,
	reason TEXT,
	given_by TEXT,
	created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
	last_used_at TIMESTAMPTZ,
	UNIQUE (principal_id, role_id)
);
CREATE INDEX holdings_role_id ON holdings (role_id);

-- Tailnet grants and machine grants share one table: everything but the
-- condition is common to both. The condition is one nullable column set per
-- origin, held to its origin by a CHECK, in the shape of `issues::Scope`.
CREATE TABLE grants (
	id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
	origin TEXT NOT NULL CHECK (origin IN ('tailnet', 'machine')),
	name TEXT,
	is_default BOOLEAN NOT NULL DEFAULT false,
	created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
	updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
	suspended_at TIMESTAMPTZ,
	suspended_by TEXT,
	suspended_reason TEXT,
	last_used_at TIMESTAMPTZ,

	-- tailnet condition: a key of the Canopy capability value, and whether it
	-- equals or contains the value
	capability_key TEXT,
	capability_operator TEXT CHECK (capability_operator IN ('equals', 'contains')),
	capability_value JSONB,

	-- machine condition: one field, and the value it equals
	machine_field TEXT CHECK (machine_field IN ('group', 'rank', 'cloud', 'managed_by_ansible')),
	group_id UUID REFERENCES server_groups (id) ON DELETE CASCADE,
	rank TEXT,
	flag BOOLEAN,

	CONSTRAINT grants_suspension_check CHECK (
		(suspended_at IS NULL) = (suspended_by IS NULL)
		AND (suspended_at IS NULL) = (suspended_reason IS NULL)
	),
	CONSTRAINT grants_name_check CHECK (
		(is_default AND name IS NULL) OR (NOT is_default AND btrim(name) <> '')
	),
	CONSTRAINT grants_condition_check CHECK (
		CASE
			WHEN is_default THEN
				num_nonnulls(capability_key, capability_operator, capability_value,
					machine_field, group_id, rank, flag) = 0
			WHEN origin = 'tailnet' THEN
				capability_key IS NOT NULL AND capability_operator IS NOT NULL
				AND capability_value IS NOT NULL
				AND num_nonnulls(machine_field, group_id, rank, flag) = 0
			WHEN origin = 'machine' THEN
				num_nonnulls(capability_key, capability_operator, capability_value) = 0
				AND CASE machine_field
					WHEN 'group' THEN group_id IS NOT NULL AND num_nonnulls(rank, flag) = 0
					WHEN 'rank' THEN rank IS NOT NULL AND num_nonnulls(group_id, flag) = 0
					WHEN 'cloud' THEN flag IS NOT NULL AND num_nonnulls(group_id, rank) = 0
					WHEN 'managed_by_ansible' THEN flag IS NOT NULL AND num_nonnulls(group_id, rank) = 0
					ELSE false
				END
		END
	)
);
SELECT diesel_manage_updated_at('grants');
CREATE UNIQUE INDEX grants_default_per_origin ON grants (origin) WHERE is_default;
CREATE UNIQUE INDEX grants_name_per_origin ON grants (origin, lower(name)) WHERE NOT is_default;
CREATE INDEX grants_group_id ON grants (group_id) WHERE group_id IS NOT NULL;

CREATE TABLE grant_roles (
	grant_id UUID NOT NULL REFERENCES grants (id) ON DELETE CASCADE,
	role_id UUID NOT NULL REFERENCES roles (id) ON DELETE CASCADE,
	PRIMARY KEY (grant_id, role_id)
);
CREATE INDEX grant_roles_role_id ON grant_roles (role_id);

--------------------------------------------------------------------------------
-- Seeded roles and grants
--------------------------------------------------------------------------------

INSERT INTO roles (name) VALUES
	('admin'), ('pm'), ('everyone'), ('fleet-machine'), ('releaser'),
	('restore-consumer'), ('relay'), ('triage'), ('notes');

-- The catalogue, as `ACCROL#the-catalogue` lists it: each noun and the verbs it
-- accepts.
CREATE TEMP TABLE catalogue (noun TEXT PRIMARY KEY, readable BOOLEAN NOT NULL, writable BOOLEAN NOT NULL);
INSERT INTO catalogue (noun, readable, writable) VALUES
	('groups', true, true),
	('projects', true, true),
	('machines', true, true),
	('applications', true, true),
	('status', true, false),
	('status_reports', false, true),
	('checks', true, true),
	('maintenance_windows', true, true),
	('upgrade_plans', true, true),
	('ansible_variables', true, true),
	('secret_ansible_values', true, true),
	('ansible_runs', true, true),
	('tamanu_sign_in_tokens', true, true),
	('kubernetes_clusters', true, true),
	('cluster_relay_connection', false, true),
	('domains', true, true),
	('dns_names', true, true),
	('tls_certificates', true, true),
	('backups', true, true),
	('backup_runs', false, true),
	('restore_replicas', true, true),
	('restore_replica_work', false, true),
	('restore_health_reports', false, true),
	('reporting_schemas', true, true),
	('escrow', true, true),
	('versions', true, true),
	('artifacts', true, true),
	('incidents', true, true),
	('notes', true, true),
	('incident_memory', true, true),
	('vulnerabilities', true, true),
	('vulnerability_reports', false, true),
	('vulnerability_triage_decisions', true, true),
	('principals', true, true),
	('roles', true, true),
	('grants', true, true),
	('relying_parties', true, true),
	('identity_tokens', false, true),
	('audit_log', true, false),
	('canopy_settings', true, true);

-- admin: every verb on every noun.
INSERT INTO role_permissions (role_id, noun, verb)
SELECT r.id, c.noun, v.verb
FROM roles r
CROSS JOIN catalogue c
CROSS JOIN LATERAL (VALUES ('read', c.readable), ('write', c.writable)) AS v (verb, accepted)
WHERE r.name = 'admin' AND v.accepted;

-- everyone: Read on every noun accepting Read, other than secret Ansible
-- values, reporting schemas, principals, roles, grants, relying parties and the
-- audit log.
INSERT INTO role_permissions (role_id, noun, verb)
SELECT r.id, c.noun, 'read'
FROM roles r
CROSS JOIN catalogue c
WHERE r.name = 'everyone' AND c.readable
	AND c.noun NOT IN ('secret_ansible_values', 'reporting_schemas', 'principals',
		'roles', 'grants', 'relying_parties', 'audit_log');

INSERT INTO role_permissions (role_id, noun, verb)
SELECT r.id, p.noun, p.verb
FROM roles r
JOIN (VALUES
	('pm', 'projects', 'write'),
	('pm', 'tamanu_sign_in_tokens', 'write'),
	('fleet-machine', 'machines', 'read'),
	('fleet-machine', 'status_reports', 'write'),
	('fleet-machine', 'backup_runs', 'write'),
	('fleet-machine', 'vulnerability_reports', 'write'),
	('fleet-machine', 'dns_names', 'write'),
	('fleet-machine', 'tls_certificates', 'write'),
	('fleet-machine', 'identity_tokens', 'write'),
	('releaser', 'versions', 'write'),
	('releaser', 'artifacts', 'write'),
	('restore-consumer', 'backups', 'read'),
	('restore-consumer', 'restore_replicas', 'read'),
	('restore-consumer', 'restore_replica_work', 'write'),
	('restore-consumer', 'restore_health_reports', 'write'),
	('relay', 'cluster_relay_connection', 'write'),
	('triage', 'vulnerability_triage_decisions', 'write'),
	('notes', 'notes', 'write'),
	('notes', 'incident_memory', 'write')
) AS p (role, noun, verb) ON p.role = r.name;

DROP TABLE catalogue;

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

--------------------------------------------------------------------------------
-- Upgrade: every identity keeps the access it had
--------------------------------------------------------------------------------

-- Each person principal holds the tailnet login credential for its login, and
-- the role its list gave.
INSERT INTO credentials (principal_id, kind, login)
SELECT p.id, 'tailnet_login', p.name
FROM principals p
WHERE p.kind = 'person';

INSERT INTO holdings (principal_id, role_id, reason, given_by, created_at)
SELECT p.id, r.id, 'access list', 'upgrade', e.created_at
FROM access_list_entries e
JOIN principals p ON p.kind = 'person' AND lower(p.name) = lower(e.login)
JOIN roles r ON r.name = e.level::text;

-- A device's role becomes a direct holding. A machine device holds
-- `fleet-machine` through the default machine grant instead.
INSERT INTO holdings (principal_id, role_id, reason, given_by)
SELECT p.id, r.id, 'device role', 'upgrade'
FROM principals p
JOIN roles r ON r.name = CASE p.role
	WHEN 'admin' THEN 'admin'
	WHEN 'releaser' THEN 'releaser'
	WHEN 'backup-restore' THEN 'restore-consumer'
	WHEN 'relay' THEN 'relay'
END
WHERE p.kind <> 'person';

-- Each fleet query token becomes a fleet query agent principal holding its
-- token as a bearer token credential. Its client could read everything, so it
-- holds `everyone`, and `triage` and `notes` for the grants it carried.
CREATE TEMP TABLE token_principals AS
SELECT
	t.id AS token_id,
	gen_random_uuid() AS principal_id,
	CASE
		WHEN row_number() OVER (PARTITION BY lower(t.name) ORDER BY t.created_at, t.id) = 1
			AND NOT EXISTS (SELECT 1 FROM principals p WHERE lower(p.name) = lower(t.name))
			THEN t.name
		ELSE t.name || '-' || left(t.id::text, 8)
	END AS name
FROM mcp_tokens t;

INSERT INTO principals (id, kind, name, role, last_matched_at)
SELECT tp.principal_id, 'fleet_query_agent', tp.name, NULL, t.last_used_at
FROM token_principals tp
JOIN mcp_tokens t ON t.id = tp.token_id;

INSERT INTO credentials
	(id, principal_id, kind, name, created_at, created_by, revoked_at,
	 last_matched_at, token_digest, expires_at)
SELECT t.id, tp.principal_id, 'bearer_token', t.name, t.created_at, t.created_by,
	t.revoked_at, t.last_used_at, t.token_hash, t.expires_at
FROM token_principals tp
JOIN mcp_tokens t ON t.id = tp.token_id;

INSERT INTO holdings (principal_id, role_id, reason, given_by)
SELECT tp.principal_id, r.id, 'fleet query token', 'upgrade'
FROM token_principals tp
JOIN roles r ON r.name = 'everyone';

INSERT INTO holdings (principal_id, role_id, reason, given_by)
SELECT tp.principal_id, r.id, 'fleet query token', 'upgrade'
FROM token_principals tp
JOIN mcp_tokens t ON t.id = tp.token_id
JOIN roles r ON r.name = ANY (t.grants);

DROP TABLE token_principals;
