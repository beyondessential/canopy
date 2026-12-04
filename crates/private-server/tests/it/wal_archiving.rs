//! The operator view of WAL archiving: which of each machine's clusters
//! Canopy names, and why a current one is not.
//!
//! Spec: BKO (WAL archiving), BAK (enabling archiving).

use commons_tests::diesel_async::{AsyncPgConnection, SimpleAsyncConnection};
use commons_types::backup::ArchiveState;
use database::backup::wal::{ReportedCluster, WalArchive};
use jiff::Timestamp;
use serde_json::{Value, json};
use uuid::Uuid;

/// Record one `tamanu-postgres` cluster for a machine, as its push would.
async fn observe(
	conn: &mut AsyncPgConnection,
	machine: Uuid,
	group: Uuid,
	system_identifier: &str,
	state: ArchiveState,
) {
	WalArchive::observe(
		conn,
		machine,
		group,
		&[ReportedCluster {
			system_identifier: system_identifier.into(),
			base_type: "tamanu-postgres".parse().unwrap(),
			major_version: 17,
			segment_size: None,
			state,
			not_ready_reason: None,
			timeline: None,
			written_lsn: None,
			writing_segment: None,
			last_archived_segment: None,
			last_archived_at: None,
		}],
		Timestamp::now(),
	)
	.await
	.expect("observe the cluster");
}

/// Each machine's archives as `(system identifier, named, why not)`.
fn rows(view: &Value, machine: Uuid) -> Vec<(String, bool, Option<String>)> {
	view["machines"]
		.as_array()
		.unwrap()
		.iter()
		.find(|m| m["machine_id"] == json!(machine))
		.expect("the machine's row")["archives"]
		.as_array()
		.unwrap()
		.iter()
		.map(|a| {
			(
				a["archive"]["system_identifier"]
					.as_str()
					.unwrap()
					.to_string(),
				a["named"].as_bool().unwrap(),
				a["not_named_because"].as_str().map(str::to_string),
			)
		})
		.collect()
}

/// In a group's view, each machine shows its own archives, named by its own
/// switch and capabilities, and none is named while the group's storage is
/// not ready.
// spec: BKO#wal-archiving
// spec: BAK#enabling-archiving
#[tokio::test(flavor = "multi_thread")]
async fn the_group_view_names_each_machines_clusters() {
	commons_tests::server::run(async |mut conn, _public, private| {
		let group = Uuid::new_v4();
		let on = Uuid::new_v4();
		let off = Uuid::new_v4();
		conn.batch_execute(&format!(
			"INSERT INTO server_groups (id, name) VALUES ('{group}', 'grp-{group}'); \
			 INSERT INTO machines (id, name, group_id) VALUES \
				('{on}', 'box-on', '{group}'), ('{off}', 'box-off', '{group}'); \
			 INSERT INTO server_group_backup_config \
				(group_id, bucket, prefix, target_role_arn, maintenance_role_arn, region, repo_password_ref, status) \
				VALUES ('{group}', 'b', '', 'arn:aws:iam::123456789012:role/t', \
					'arn:aws:iam::123456789012:role/m', 'ap-southeast-2', 'ref', 'ready'); \
			 INSERT INTO machine_backup_capabilities (machine_id, type, enabled) VALUES \
				('{on}', 'tamanu-postgres', true), ('{off}', 'tamanu-postgres', false); \
			 INSERT INTO wal_archiving_switch (server_group_id, machine_id, enabled) \
				VALUES ('{group}', NULL, true);"
		))
		.await
		.expect("seed");
		observe(&mut conn, on, group, "7400000000000000001", ArchiveState::Archiving).await;
		observe(&mut conn, on, group, "7400000000000000002", ArchiveState::NotReady).await;
		observe(&mut conn, off, group, "7400000000000000003", ArchiveState::Ready).await;

		let view = |private: &commons_tests::axum_test::TestServer| {
			private
				.post("/api/wal_archiving/view")
				.json(&json!({ "server_group_id": group }))
		};
		let row = |sysid: &str, named: bool, why: Option<&str>| {
			(sysid.to_string(), named, why.map(str::to_string))
		};
		let resp = view(&private).await;
		resp.assert_status_ok();
		let body: Value = resp.json();
		assert_eq!(
			rows(&body, on),
			vec![
				row("7400000000000000002", false, Some("not ready")),
				row("7400000000000000001", false, None),
			],
			"a push leaves current only the clusters it lists, and a not-ready one is not named",
		);
		assert_eq!(
			rows(&body, off),
			vec![row(
				"7400000000000000003",
				false,
				Some("tamanu-postgres backups are off for this machine"),
			)],
		);

		observe(&mut conn, on, group, "7400000000000000001", ArchiveState::Archiving).await;
		let body: Value = view(&private).await.json();
		assert_eq!(
			rows(&body, on),
			vec![
				row("7400000000000000001", true, None),
				row("7400000000000000002", false, None),
			],
		);

		conn.batch_execute(&format!(
			"UPDATE server_group_backup_config SET status = 'provisioning' WHERE group_id = '{group}'"
		))
		.await
		.expect("unready the storage");
		let body: Value = view(&private).await.json();
		assert_eq!(
			rows(&body, on)[0],
			row(
				"7400000000000000001",
				false,
				Some("the group's backup storage is not ready"),
			),
		);
	})
	.await;
}
