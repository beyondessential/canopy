//! A principal's effective permissions: the union of the live roles it holds
//! directly, through a tailnet grant its tailnet policy values meet, or through
//! a machine grant its machine meets.

use std::collections::BTreeSet;

use database::access::{
	catalogue::Permission,
	effective::{CapabilitiesByLogin, EffectivePermissions},
	grants::CapabilityValues,
	principals::Principal,
	roles::Role,
};
use diesel_async::{AsyncPgConnection, RunQueryDsl, SimpleAsyncConnection as _};
use jiff::Timestamp;
use serde_json::json;
use uuid::Uuid;

async fn principal(conn: &mut AsyncPgConnection, kind: &str, name: &str) -> Principal {
	let id = Uuid::new_v4();
	conn.batch_execute(&format!(
		"INSERT INTO principals (id, kind, name) VALUES ('{id}', '{kind}', '{name}')"
	))
	.await
	.expect("insert principal");
	Principal::get(conn, id).await.expect("principal")
}

async fn permissions(
	conn: &mut AsyncPgConnection,
	principal: &Principal,
	capabilities: &CapabilityValues,
) -> BTreeSet<String> {
	EffectivePermissions::of(conn, principal, Timestamp::now(), capabilities)
		.await
		.expect("effective permissions")
		.set()
		.into_iter()
		.map(|permission| format!("{} {}", permission.verb, permission.noun))
		.collect()
}

fn none() -> CapabilityValues {
	CapabilityValues::default()
}

fn capabilities(value: serde_json::Value) -> CapabilityValues {
	CapabilityValues(vec![value.as_object().expect("object").clone()])
}

async fn hold(conn: &mut AsyncPgConnection, principal: &Principal, role: &str, ends: &str) {
	conn.batch_execute(&format!(
		"INSERT INTO holdings (principal_id, role_id, ends_at) \
		 SELECT '{}', id, {ends} FROM roles WHERE name = '{role}'",
		principal.id
	))
	.await
	.expect("hold");
}

// spec: ACCROL#seeded-roles
#[tokio::test(flavor = "multi_thread")]
async fn the_seeded_roles_name_only_catalogue_nouns_and_admin_holds_every_permission() {
	commons_tests::db::TestDb::run(async |mut conn, _| {
		let all: Vec<Uuid> = {
			use database::schema::roles;
			use diesel::QueryDsl;
			roles::table
				.select(roles::id)
				.load(&mut conn)
				.await
				.expect("roles")
		};
		// Reading a role's permissions fails on a noun the catalogue lacks.
		let stored = Role::permissions_of(&mut conn, &all)
			.await
			.expect("permissions");

		let admin = Role::find_by_name(&mut conn, "admin")
			.await
			.expect("admin")
			.expect("seeded");
		assert_eq!(
			stored[&admin.id],
			Permission::all().collect::<BTreeSet<_>>()
		);
	})
	.await
}

// spec: ACCROL#permissions, ACCROL#holdings
#[tokio::test(flavor = "multi_thread")]
async fn a_direct_holding_ends_when_its_date_passes_and_a_suspended_role_gives_nothing() {
	commons_tests::db::TestDb::run(async |mut conn, _| {
		let service = principal(&mut conn, "service", "releases").await;
		hold(&mut conn, &service, "releaser", "NULL").await;
		assert_eq!(
			permissions(&mut conn, &service, &none()).await,
			BTreeSet::from(
				[
					"read versions",
					"write versions",
					"read artifacts",
					"write artifacts"
				]
				.map(String::from)
			),
			"Write on a noun accepting Read holds Read as well"
		);

		let lapsed = principal(&mut conn, "service", "lapsed").await;
		hold(
			&mut conn,
			&lapsed,
			"releaser",
			"now() - interval '1 second'",
		)
		.await;
		assert!(permissions(&mut conn, &lapsed, &none()).await.is_empty());

		let future = principal(&mut conn, "service", "future").await;
		hold(
			&mut conn,
			&future,
			"restore-consumer",
			"now() + interval '1 day'",
		)
		.await;
		assert_eq!(
			permissions(&mut conn, &future, &none()).await,
			BTreeSet::from(
				[
					"read backups",
					"read restore_replicas",
					"write restore_replica_work",
					"write restore_health_reports"
				]
				.map(String::from)
			),
			"a noun that accepts no Read gains none"
		);

		conn.batch_execute(
			"UPDATE roles SET suspended_at = now(), suspended_by = 'x', suspended_reason = 'y' \
			 WHERE name = 'releaser'",
		)
		.await
		.expect("suspend");
		assert!(permissions(&mut conn, &service, &none()).await.is_empty());
	})
	.await
}

// spec: ACCGRT#tailnet-conditions, ACCGRT#grants-in-common
#[tokio::test(flavor = "multi_thread")]
async fn a_tailnet_grant_covers_a_person_whose_capability_values_meet_its_condition() {
	commons_tests::db::TestDb::run(async |mut conn, _| {
		let person = principal(&mut conn, "person", "alice@example.com").await;

		let reads = permissions(&mut conn, &person, &none()).await;
		assert!(
			reads.contains("read machines"),
			"the default case gives everyone"
		);
		assert!(!reads.contains("write machines"));
		assert!(!reads.contains("read principals"));

		let as_admin = permissions(&mut conn, &person, &capabilities(json!({"admin": true}))).await;
		assert!(as_admin.contains("write principals"));
		let not_admin =
			permissions(&mut conn, &person, &capabilities(json!({"admin": false}))).await;
		assert!(!not_admin.contains("write principals"));

		let from_two_values = CapabilityValues(vec![
			json!({"home": "/"}).as_object().unwrap().clone(),
			json!({"pm": true}).as_object().unwrap().clone(),
		]);
		let as_pm = permissions(&mut conn, &person, &from_two_values).await;
		assert!(as_pm.contains("write projects"));

		conn.batch_execute(
			"INSERT INTO grants (origin, name, capability_key, capability_operator, capability_value) \
			 VALUES ('tailnet', 'releasers', 'teams', 'contains', '\"release\"'); \
			 INSERT INTO grant_roles (grant_id, role_id) SELECT g.id, r.id FROM grants g, roles r \
			 WHERE g.name = 'releasers' AND r.name = 'releaser'",
		)
		.await
		.expect("grant");
		let listed = capabilities(json!({"teams": ["ops", "release"]}));
		assert!(
			permissions(&mut conn, &person, &listed)
				.await
				.contains("write versions")
		);
		let other = capabilities(json!({"teams": ["ops"]}));
		assert!(
			!permissions(&mut conn, &person, &other)
				.await
				.contains("write versions")
		);
		let scalar = capabilities(json!({"teams": "release"}));
		assert!(
			!permissions(&mut conn, &person, &scalar)
				.await
				.contains("write versions"),
			"contains needs a list"
		);

		conn.batch_execute(
			"UPDATE grants SET suspended_at = now(), suspended_by = 'x', suspended_reason = 'y' \
			 WHERE name = 'releasers'",
		)
		.await
		.expect("suspend");
		assert!(
			!permissions(&mut conn, &person, &listed)
				.await
				.contains("write versions")
		);

		conn.batch_execute(
			"UPDATE grants SET suspended_at = now(), suspended_by = 'x', suspended_reason = 'y' \
			 WHERE is_default AND origin = 'tailnet'",
		)
		.await
		.expect("suspend the default case");
		assert!(permissions(&mut conn, &person, &none()).await.is_empty());
	})
	.await
}

// spec: ACCGRT#machine-conditions
#[tokio::test(flavor = "multi_thread")]
async fn a_machine_grant_covers_the_principal_of_a_live_machine_that_meets_its_condition() {
	commons_tests::db::TestDb::run(async |mut conn, _| {
		let group = Uuid::new_v4();
		let (machine, archived) = (Uuid::new_v4(), Uuid::new_v4());
		let bound = principal(&mut conn, "machine", "box-1").await;
		let gone = principal(&mut conn, "machine", "box-2").await;
		let loose = principal(&mut conn, "machine", "box-3").await;
		conn.batch_execute(&format!(
			"INSERT INTO server_groups (id, name) VALUES ('{group}', 'g'); \
			 INSERT INTO machines (id, name, device_id, group_id, rank, cloud) \
			 VALUES ('{machine}', 'box-1', '{}', '{group}', 'production', true); \
			 INSERT INTO machines (id, name, device_id, deleted_at) \
			 VALUES ('{archived}', 'box-2', '{}', now())",
			bound.id, gone.id
		))
		.await
		.expect("machines");

		let default_only = permissions(&mut conn, &bound, &none()).await;
		assert!(default_only.contains("write status_reports"));
		assert!(default_only.contains("read machines"));
		assert!(!default_only.contains("write versions"));
		assert!(permissions(&mut conn, &gone, &none()).await.is_empty(), "an archived machine is covered by no grant");
		assert!(permissions(&mut conn, &loose, &none()).await.is_empty(), "a principal bound to no machine is covered by none");

		let grant = async |conn: &mut AsyncPgConnection, name: &str, columns: &str, values: &str| {
			conn.batch_execute(&format!(
				"INSERT INTO grants (origin, name, machine_field, {columns}) VALUES ('machine', '{name}', {values}); \
				 INSERT INTO grant_roles (grant_id, role_id) SELECT g.id, r.id FROM grants g, roles r \
				 WHERE g.name = '{name}' AND r.name = 'releaser'"
			))
			.await
			.expect("grant");
		};
		grant(&mut conn, "by-group", "group_id", &format!("'group', '{group}'")).await;
		assert!(permissions(&mut conn, &bound, &none()).await.contains("write versions"));

		grant(&mut conn, "by-rank", "rank", "'rank', 'demo'").await;
		grant(&mut conn, "by-cloud", "flag", "'cloud', false").await;
		grant(&mut conn, "by-ansible", "flag", "'managed_by_ansible', true").await;
		conn.batch_execute(
			"UPDATE grants SET suspended_at = now(), suspended_by = 'x', suspended_reason = 'y' WHERE name = 'by-group'",
		)
		.await
		.expect("suspend");
		assert!(
			!permissions(&mut conn, &bound, &none()).await.contains("write versions"),
			"neither a suspended grant nor one whose field differs covers the machine"
		);

		conn.batch_execute(&format!(
			"INSERT INTO ansible_variables (machine_id, name, value) VALUES ('{machine}', 'managed_by_ansible', '\"Yes\"')"
		))
		.await
		.expect("managed");
		assert!(
			permissions(&mut conn, &bound, &none()).await.contains("write versions"),
			"a grant on being managed by Ansible reads the variable as a run does"
		);

		conn.batch_execute(&format!(
			"UPDATE machines SET group_id = NULL WHERE id = '{machine}'"
		))
		.await
		.expect("move");
		let after = permissions(&mut conn, &bound, &none()).await;
		assert!(after.contains("write versions"), "the ansible grant still covers it");
	})
	.await
}

// spec: ACC#effective-permissions
#[tokio::test(flavor = "multi_thread")]
async fn one_sweep_resolves_every_principal_as_resolving_each_alone_does() {
	commons_tests::db::TestDb::run(async |mut conn, _| {
		let group = Uuid::new_v4();
		let machine = Uuid::new_v4();
		let held = principal(&mut conn, "service", "releases").await;
		let lapsed = principal(&mut conn, "service", "lapsed").await;
		let suspended = principal(&mut conn, "service", "suspended").await;
		let covered = principal(&mut conn, "machine", "box-1").await;
		let empty = principal(&mut conn, "service", "nothing").await;
		hold(&mut conn, &held, "releaser", "NULL").await;
		hold(
			&mut conn,
			&lapsed,
			"releaser",
			"now() - interval '1 second'",
		)
		.await;
		hold(&mut conn, &suspended, "releaser", "NULL").await;
		conn.batch_execute(&format!(
			"UPDATE principals SET suspended_at = now(), suspended_by = 'x', suspended_reason = 'y' \
			 WHERE id = '{}'; \
			 INSERT INTO server_groups (id, name) VALUES ('{group}', 'g'); \
			 INSERT INTO machines (id, name, device_id, group_id) \
			 VALUES ('{machine}', 'box-1', '{}', '{group}'); \
			 INSERT INTO grants (origin, name, machine_field, group_id) \
			 VALUES ('machine', 'by-group', 'group', '{group}'); \
			 INSERT INTO grant_roles (grant_id, role_id) SELECT g.id, r.id FROM grants g, roles r \
			 WHERE g.name = 'by-group' AND r.name = 'releaser'",
			suspended.id, covered.id
		))
		.await
		.expect("seed");

		let all = [&held, &lapsed, &suspended, &covered, &empty];
		let now = Timestamp::now();
		let swept = EffectivePermissions::of_many(
			&mut conn,
			&all.iter().map(|&p| p.clone()).collect::<Vec<_>>(),
			now,
			&CapabilitiesByLogin::default(),
		)
		.await
		.expect("sweep");

		let of_sweep = async |id: Uuid| -> BTreeSet<String> {
			swept[&id]
				.set()
				.into_iter()
				.map(|permission| format!("{} {}", permission.verb, permission.noun))
				.collect()
		};
		let releaser = BTreeSet::from(
			[
				"read versions",
				"write versions",
				"read artifacts",
				"write artifacts",
			]
			.map(String::from),
		);
		assert_eq!(of_sweep(held.id).await, releaser);
		assert!(
			of_sweep(lapsed.id).await.is_empty(),
			"the holding has ended"
		);
		assert_eq!(
			of_sweep(suspended.id).await,
			releaser,
			"a suspended principal's own permissions resolve; its suspension refuses the request"
		);
		let by_machine = of_sweep(covered.id).await;
		assert!(
			by_machine.contains("write versions"),
			"the machine grant covers it"
		);
		assert!(
			by_machine.contains("write status_reports"),
			"so does the default case"
		);
		assert!(of_sweep(empty.id).await.is_empty());

		let held_as_sorted = |effective: &EffectivePermissions| {
			let mut rows: Vec<(Uuid, String, BTreeSet<Permission>)> = effective
				.roles
				.iter()
				.map(|held| {
					(
						held.role_id,
						serde_json::to_string(&held.how).expect("how"),
						held.permissions.clone(),
					)
				})
				.collect();
			rows.sort();
			rows
		};
		for principal in all {
			let alone = EffectivePermissions::of(&mut conn, principal, now, &none())
				.await
				.expect("alone");
			assert_eq!(
				held_as_sorted(&alone),
				held_as_sorted(&swept[&principal.id]),
				"{} resolves the same either way",
				principal.name
			);
		}
	})
	.await
}

/// What the lockout guard and the self-reduction confirmation compare is what a
/// principal can use, and a suspended one, or one left with no live credential,
/// can use nothing. The change that does either to the caller therefore takes
/// every permission it held, so it asks first.
// spec: ACC#guards
#[tokio::test(flavor = "multi_thread")]
async fn suspending_oneself_or_revoking_ones_last_credential_is_a_loss_to_the_caller() {
	use database::access::{
		credentials::{Credential, CredentialKind},
		guards::{Comparison, Snapshot},
	};

	commons_tests::db::TestDb::run(async |mut conn, _url| {
		let admin = principal(&mut conn, "person", "lee@example.com").await;
		let credential = Credential::add(
			&mut conn,
			&admin,
			None,
			"test",
			CredentialKind::TailnetLogin {
				login: "lee@example.com".into(),
			},
		)
		.await
		.expect("add the login credential");
		conn.batch_execute(&format!(
			"INSERT INTO holdings (principal_id, role_id, reason) \
			 SELECT '{}', id, 'test' FROM roles WHERE name = 'admin'",
			admin.id
		))
		.await
		.expect("hold admin");

		let caps = CapabilitiesByLogin::default();
		let before = Snapshot::take(&mut conn, Timestamp::now(), &caps)
			.await
			.expect("snapshot");

		Principal::suspend(&mut conn, admin.id, "test", "testing")
			.await
			.expect("suspend");
		let suspended = Snapshot::take(&mut conn, Timestamp::now(), &caps)
			.await
			.expect("snapshot");
		assert!(
			!Comparison::of(&before, &suspended, Some(admin.id))
				.caller
				.is_empty(),
			"suspending oneself takes what one held"
		);

		Principal::resume(&mut conn, admin.id)
			.await
			.expect("resume");
		Credential::revoke(&mut conn, credential.id, "test")
			.await
			.expect("revoke");
		let revoked = Snapshot::take(&mut conn, Timestamp::now(), &caps)
			.await
			.expect("snapshot");
		assert!(
			!Comparison::of(&before, &revoked, Some(admin.id))
				.caller
				.is_empty(),
			"revoking the last credential takes what one held"
		);
	})
	.await;
}
