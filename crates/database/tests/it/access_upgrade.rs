//! The `access_model` migration gives every identity of the old model the
//! access it had: access list logins, devices of each role and fleet query
//! tokens each become a principal holding the roles that reproduce their
//! access.
//!
//! Replays it for real: reverts the migration, seeds each old shape, then
//! re-applies it.

use diesel::sql_types;
use diesel_async::{AsyncPgConnection, RunQueryDsl, SimpleAsyncConnection as _};
use uuid::Uuid;

const UP: &str = include_str!("../../../../migrations/2026-12-02-203409-0000_access_model/up.sql");
const DOWN: &str =
	include_str!("../../../../migrations/2026-12-02-203409-0000_access_model/down.sql");
const MIRROR_UP: &str =
	include_str!("../../../../migrations/2026-12-02-215510-0000_mirror_old_access_tables/up.sql");
const MIRROR_DOWN: &str =
	include_str!("../../../../migrations/2026-12-02-215510-0000_mirror_old_access_tables/down.sql");
const DROP_UP: &str =
	include_str!("../../../../migrations/2026-12-04-120357-0000_drop_access_levels/up.sql");
const DROP_DOWN: &str =
	include_str!("../../../../migrations/2026-12-04-120357-0000_drop_access_levels/down.sql");

#[derive(diesel::QueryableByName)]
struct Text {
	#[diesel(sql_type = sql_types::Text)]
	value: String,
}

async fn column(conn: &mut AsyncPgConnection, sql: &str) -> Vec<String> {
	diesel::sql_query(sql)
		.load::<Text>(conn)
		.await
		.expect("query")
		.into_iter()
		.map(|row| row.value)
		.collect()
}

/// The kind of the principal named `name`.
async fn kind_of(conn: &mut AsyncPgConnection, name: &str) -> String {
	column(
		conn,
		&format!("SELECT kind AS value FROM principals WHERE name = '{name}'"),
	)
	.await
	.pop()
	.unwrap_or_else(|| panic!("no principal named {name}"))
}

/// The roles the principal named `name` holds directly, sorted.
async fn roles_of(conn: &mut AsyncPgConnection, name: &str) -> Vec<String> {
	column(
		conn,
		&format!(
			"SELECT r.name AS value FROM holdings h \
			 JOIN principals p ON p.id = h.principal_id \
			 JOIN roles r ON r.id = h.role_id \
			 WHERE p.name = '{name}' ORDER BY r.name"
		),
	)
	.await
}

/// The credentials the principal named `name` holds, as `kind` or `kind (revoked)`.
async fn credentials_of(conn: &mut AsyncPgConnection, name: &str) -> Vec<String> {
	column(
		conn,
		&format!(
			"SELECT c.kind || CASE WHEN c.revoked_at IS NULL THEN '' ELSE ' (revoked)' END AS value \
			 FROM credentials c JOIN principals p ON p.id = c.principal_id \
			 WHERE p.name = '{name}' ORDER BY 1"
		),
	)
	.await
}

// spec: ACC#principals, ACCROL#seeded-roles
#[tokio::test(flavor = "multi_thread")]
async fn each_old_identity_keeps_the_access_it_had() {
	commons_tests::db::TestDb::run(async |mut conn, _| {
		let [
			admin_device,
			releaser_device,
			restorer_device,
			relay_device,
			machine_device,
			unbound,
		] = std::array::from_fn::<_, 6, _>(|_| Uuid::new_v4());
		let machine = Uuid::new_v4();

		// The removal of the old tables, and before it the mirror over them, sit
		// on the model, so they go first and return after it: the upgrade copies
		// the old tables, which the mirror otherwise would copy again.
		conn.batch_execute(DROP_DOWN)
			.await
			.expect("revert the removal of the old tables");
		conn.batch_execute(MIRROR_DOWN)
			.await
			.expect("revert the mirror");
		conn.batch_execute(DOWN).await.expect("revert");
		conn.batch_execute(&format!(
			"INSERT INTO access_list_entries (level, login) VALUES \
			 ('admin', 'alice@example.com'), ('pm', 'bob@example.com'), ('admin', 'bob@example.com'); \
			 INSERT INTO devices (id, role) VALUES \
			 ('{admin_device}', 'admin'), ('{releaser_device}', 'releaser'), \
			 ('{restorer_device}', 'backup-restore'), ('{relay_device}', 'relay'), \
			 ('{machine_device}', 'machine'), ('{unbound}', 'machine'); \
			 UPDATE devices SET tailscale_node_id = 'nodekey:r', tailscale_node_name = 'r.ts.net', \
			 tailscale_tailnet = 'example.ts.net' WHERE id = '{restorer_device}'; \
			 INSERT INTO machines (id, name, device_id) VALUES ('{machine}', 'box-1', '{machine_device}'); \
			 INSERT INTO device_keys (device_id, key_data, name, is_active) VALUES \
			 ('{admin_device}', '\\x01', 'ci', true), \
			 ('{releaser_device}', '\\x02', 'old', false), \
			 ('{releaser_device}', '\\x03', 'new', true), \
			 ('{machine_device}', '\\x04', NULL, true); \
			 INSERT INTO mcp_tokens (name, token_hash, created_by, expires_at, grants) VALUES \
			 ('triager', '\\x10', 'someone', now() + interval '1 day', '{{triage,notes}}'), \
			 ('reader', '\\x11', 'someone', now() + interval '1 day', '{{}}'), \
			 ('lapsed', '\\x12', 'someone', now() + interval '1 day', '{{notes}}'); \
			 UPDATE mcp_tokens SET revoked_at = now() WHERE name = 'lapsed';"
		))
		.await
		.expect("seed");
		conn.batch_execute(UP).await.expect("re-apply");
		conn.batch_execute(MIRROR_UP)
			.await
			.expect("re-apply the mirror");

		// access list logins
		assert_eq!(kind_of(&mut conn, "alice@example.com").await, "person");
		assert_eq!(roles_of(&mut conn, "alice@example.com").await, ["admin"]);
		assert_eq!(
			roles_of(&mut conn, "bob@example.com").await,
			["admin", "pm"]
		);
		assert_eq!(
			credentials_of(&mut conn, "bob@example.com").await,
			["tailnet_login"]
		);

		// devices: a bound one is a machine principal named by its machine
		assert_eq!(kind_of(&mut conn, "box-1").await, "machine");
		assert_eq!(roles_of(&mut conn, "box-1").await, Vec::<String>::new());
		assert_eq!(credentials_of(&mut conn, "box-1").await, ["enrolled_key"]);

		let admin_name = format!("admin-{}", &admin_device.to_string()[..8]);
		assert_eq!(kind_of(&mut conn, &admin_name).await, "service");
		assert_eq!(roles_of(&mut conn, &admin_name).await, ["admin"]);

		let releaser_name = format!("releaser-{}", &releaser_device.to_string()[..8]);
		assert_eq!(roles_of(&mut conn, &releaser_name).await, ["releaser"]);
		assert_eq!(
			credentials_of(&mut conn, &releaser_name).await,
			["enrolled_key", "enrolled_key (revoked)"]
		);

		let restorer_name = format!("backup-restore-{}", &restorer_device.to_string()[..8]);
		assert_eq!(
			roles_of(&mut conn, &restorer_name).await,
			["restore-consumer"]
		);
		assert_eq!(
			credentials_of(&mut conn, &restorer_name).await,
			["tailnet_node"]
		);

		let relay_name = format!("relay-{}", &relay_device.to_string()[..8]);
		assert_eq!(roles_of(&mut conn, &relay_name).await, ["relay"]);

		let unbound_name = format!("machine-{}", &unbound.to_string()[..8]);
		assert_eq!(kind_of(&mut conn, &unbound_name).await, "service");
		assert_eq!(
			roles_of(&mut conn, &unbound_name).await,
			Vec::<String>::new()
		);

		// fleet query tokens
		assert_eq!(kind_of(&mut conn, "triager").await, "fleet_query_agent");
		assert_eq!(
			roles_of(&mut conn, "triager").await,
			["everyone", "notes", "triage"]
		);
		assert_eq!(roles_of(&mut conn, "reader").await, ["everyone"]);
		assert_eq!(
			credentials_of(&mut conn, "lapsed").await,
			["bearer_token (revoked)"]
		);

		// the seeded roles and grants
		assert_eq!(
			column(&mut conn, "SELECT name AS value FROM roles ORDER BY name").await,
			[
				"admin",
				"everyone",
				"fleet-machine",
				"notes",
				"pm",
				"relay",
				"releaser",
				"restore-consumer",
				"triage"
			]
		);
		assert_eq!(
			column(
				&mut conn,
				"SELECT g.origin || ':' || COALESCE(g.name, 'default') || '=' || r.name AS value \
				 FROM grants g JOIN grant_roles gr ON gr.grant_id = g.id \
				 JOIN roles r ON r.id = gr.role_id ORDER BY 1"
			)
			.await,
			[
				"machine:default=fleet-machine",
				"tailnet:admin=admin",
				"tailnet:default=everyone",
				"tailnet:pm=pm"
			]
		);
	})
	.await
}

/// The seeded grants are written in the migration and in the file the seed
/// binary and the end-to-end seed re-run after a truncate. A migration cannot
/// read a file, so this holds the two to the same text: change one alone and
/// this fails rather than a later run testing the wrong grants.
#[test]
fn the_seeded_grants_file_is_the_migration_text() {
	let migration =
		include_str!("../../../../migrations/2026-12-02-203409-0000_access_model/up.sql");
	let statements = include_str!("../../seeded_grants.sql")
		.lines()
		.skip_while(|line| line.starts_with("--") || line.is_empty())
		.collect::<Vec<_>>()
		.join("\n");
	assert!(
		migration.contains(statements.trim_end()),
		"seeded_grants.sql no longer matches the grants the migration seeds"
	);
}

/// The removal of the old tables can be reverted without losing who could do
/// what: each identity of the new model comes back as the row the old model held
/// for it, and removing the tables again leaves none of them.
// spec: ACC#principals
#[tokio::test(flavor = "multi_thread")]
async fn removing_the_old_tables_reverts_to_what_each_identity_held() {
	commons_tests::db::TestDb::run(async |mut conn, _| {
		conn.batch_execute(
			"INSERT INTO principals (id, kind, name) VALUES \
			 ('00000000-0000-0000-0000-0000000000a1', 'person', 'alice@example.com'), \
			 ('00000000-0000-0000-0000-0000000000a2', 'machine', 'box'), \
			 ('00000000-0000-0000-0000-0000000000a3', 'service', 'ci'), \
			 ('00000000-0000-0000-0000-0000000000a4', 'fleet_query_agent', 'agent'); \
			 INSERT INTO credentials (principal_id, kind, login) VALUES \
			 ('00000000-0000-0000-0000-0000000000a1', 'tailnet_login', 'alice@example.com'); \
			 INSERT INTO credentials (principal_id, kind, name, key_data, revoked_at, revoked_by) VALUES \
			 ('00000000-0000-0000-0000-0000000000a2', 'enrolled_key', 'live', '\\x01', NULL, NULL), \
			 ('00000000-0000-0000-0000-0000000000a2', 'enrolled_key', 'old', '\\x02', now(), 'test'); \
			 INSERT INTO credentials (principal_id, kind, node_id, node_name, tailnet) VALUES \
			 ('00000000-0000-0000-0000-0000000000a2', 'tailnet_node', 'nodekey:box', 'box.ts.net', 'example.ts.net'); \
			 INSERT INTO credentials (principal_id, kind, name, token_digest, expires_at) VALUES \
			 ('00000000-0000-0000-0000-0000000000a4', 'bearer_token', 'agent token', '\\x10', now() + interval '1 day'); \
			 INSERT INTO holdings (principal_id, role_id, reason) \
			 SELECT '00000000-0000-0000-0000-0000000000a1', id, 'test' FROM roles WHERE name = 'admin'; \
			 INSERT INTO holdings (principal_id, role_id, reason) \
			 SELECT '00000000-0000-0000-0000-0000000000a3', id, 'test' FROM roles WHERE name = 'releaser'; \
			 INSERT INTO holdings (principal_id, role_id, reason) \
			 SELECT '00000000-0000-0000-0000-0000000000a4', id, 'test' FROM roles WHERE name = 'triage';",
		)
		.await
		.expect("seed");

		conn.batch_execute(DROP_DOWN)
			.await
			.expect("revert the removal of the old tables");

		assert_eq!(
			column(
				&mut conn,
				"SELECT level::text || ' ' || login AS value FROM access_list_entries"
			)
			.await,
			["admin alice@example.com"]
		);
		assert_eq!(
			column(
				&mut conn,
				"SELECT name || ' ' || is_active::text AS value FROM device_keys ORDER BY name"
			)
			.await,
			["live true", "old false"]
		);
		assert_eq!(
			column(
				&mut conn,
				"SELECT name || ' ' || role AS value FROM principals \
				 WHERE kind IN ('machine', 'service') ORDER BY name"
			)
			.await,
			["box machine", "ci releaser"]
		);
		assert_eq!(
			column(
				&mut conn,
				"SELECT tailscale_node_id || ' ' || tailscale_node_name AS value \
				 FROM principals WHERE name = 'box'"
			)
			.await,
			["nodekey:box box.ts.net"]
		);
		assert_eq!(
			column(
				&mut conn,
				"SELECT name || ' ' || grants::text AS value FROM mcp_tokens"
			)
			.await,
			["agent token {triage}"]
		);

		// Taking them away again leaves the new model as it was.
		conn.batch_execute(DROP_UP).await.expect("remove them again");
		assert_eq!(
			column(
				&mut conn,
				"SELECT table_name::text AS value FROM information_schema.tables \
				 WHERE table_name IN ('access_list_entries', 'device_keys', 'mcp_tokens')"
			)
			.await,
			Vec::<String>::new()
		);
		assert_eq!(
			column(
				&mut conn,
				"SELECT column_name::text AS value FROM information_schema.columns \
				 WHERE table_name = 'principals' \
				 AND column_name IN ('role', 'tailscale_node_id')"
			)
			.await,
			Vec::<String>::new()
		);
		assert_eq!(
			credentials_of(&mut conn, "box").await,
			["enrolled_key", "enrolled_key (revoked)", "tailnet_node"]
		);
	})
	.await;
}

/// A principal that records still name as the device it was is not deleted:
/// the cluster it relays for would go with it, and a backup run or an artifact
/// naming it would refuse. Merging is how those move.
// spec: ACC#principals
#[tokio::test(flavor = "multi_thread")]
async fn a_principal_records_still_name_is_not_deleted() {
	use database::access::principals::{Principal, PrincipalKind};

	commons_tests::db::TestDb::run(async |mut conn, _| {
		let relay = Principal::create(&mut conn, PrincipalKind::Service, "ops-relay")
			.await
			.expect("create the relay principal");
		let spare = Principal::create(&mut conn, PrincipalKind::Service, "spare")
			.await
			.expect("create a principal nothing names");

		conn.batch_execute(&format!(
			"INSERT INTO kubernetes_clusters (name, relay_identity_id) \
			 VALUES ('ops-main', '{}')",
			relay.id
		))
		.await
		.expect("seed the cluster");

		let refused = Principal::delete(&mut conn, relay.id).await;
		assert!(
			matches!(refused, Err(commons_errors::AppError::ConflictStated(_))),
			"a relay a cluster names is not deleted: {refused:?}"
		);
		// And the cluster is still there, not cascaded away with it.
		assert_eq!(
			column(&mut conn, "SELECT name AS value FROM kubernetes_clusters").await,
			["ops-main"]
		);

		Principal::delete(&mut conn, spare.id)
			.await
			.expect("one nothing names is deleted");
	})
	.await;
}
