//! HTTP tests for WAL archiving on the device API: the clusters a status push
//! reports, the archives the response names, and the archive destination and
//! credentials.

use aws_smithy_mocks::RuleMode;
use commons_types::backup::{ArchiveState, IssuancePurpose};
use database::{
	BackupCredentialIssuance,
	backup::wal::{ReportedCluster, WalArchive},
};
use diesel::{sql_query, sql_types};
use diesel_async::{AsyncPgConnection, RunQueryDsl};
use jiff::Timestamp;
use uuid::Uuid;

use crate::backup::{
	allow_restore, assume_role_rule_matching, declare_capability_disabled, enable_capability,
	make_config, make_group, make_server, public_server_with_sts, seed_device,
};

pub(crate) const SYSID: &str = "7401234567890123456";

/// Set the archiving switch at one layer: the fleet when neither a group nor a
/// machine is given.
async fn switch(
	conn: &mut AsyncPgConnection,
	group_id: Option<Uuid>,
	machine_id: Option<Uuid>,
	enabled: bool,
) {
	sql_query(
		"INSERT INTO wal_archiving_switch (server_group_id, machine_id, enabled) VALUES ($1, $2, $3)",
	)
	.bind::<sql_types::Nullable<sql_types::Uuid>, _>(group_id)
	.bind::<sql_types::Nullable<sql_types::Uuid>, _>(machine_id)
	.bind::<sql_types::Bool, _>(enabled)
	.execute(conn)
	.await
	.expect("set the switch");
}

/// A grouped machine with a ready configuration, `tamanu-postgres` enabled and
/// archiving switched on for the fleet.
pub(crate) async fn archivable_machine(
	conn: &mut AsyncPgConnection,
	device_id: Uuid,
) -> (Uuid, Uuid) {
	let group = make_group(conn).await;
	let machine = make_server(conn, device_id, Some(group)).await;
	make_config(conn, group, "ready").await;
	enable_capability(conn, machine, "tamanu-postgres").await;
	switch(conn, None, None, true).await;
	(machine, group)
}

fn cluster(state: &str) -> serde_json::Value {
	serde_json::json!({
		"system_identifier": SYSID,
		"base_backup_type": "tamanu-postgres",
		"major_version": 17,
		"state": state,
	})
}

/// Record a cluster as the machine's reporter would, without a push.
pub(crate) async fn observe(
	conn: &mut AsyncPgConnection,
	machine_id: Uuid,
	group_id: Uuid,
	system_identifier: &str,
	state: ArchiveState,
) {
	WalArchive::observe(
		conn,
		machine_id,
		group_id,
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

async fn push(
	public: &commons_tests::axum_test::TestServer,
	cert: &str,
	machine_id: Uuid,
	body: serde_json::Value,
) -> commons_tests::axum_test::TestResponse {
	public
		.post(&format!("/status/{machine_id}"))
		.add_header("x-forwarded-client-cert", &format!("Cert={cert}"))
		.json(&body)
		.await
}

fn named(body: &serde_json::Value) -> Vec<String> {
	body["wal_archive"]
		.as_array()
		.expect("wal_archive array")
		.iter()
		.map(|v| v.as_str().expect("system identifier").to_string())
		.collect()
}

async fn current(conn: &mut AsyncPgConnection, machine_id: Uuid) -> Vec<WalArchive> {
	WalArchive::current_for_machine(conn, machine_id)
		.await
		.expect("read archives")
}

/// alertd's push records the cluster and its answer names it; a push without
/// the field keeps the set, and an empty list empties it.
// spec: BAK#archivable-clusters, BAK#enabling-archiving
#[tokio::test(flavor = "multi_thread")]
async fn push_records_clusters_and_names_them() {
	commons_tests::server::run_with_device_auth(
		"server",
		async |mut conn, cert, device_id, public, _| {
			let (machine, group) = archivable_machine(&mut conn, device_id).await;

			let resp = push(
				&public,
				&cert,
				machine,
				serde_json::json!({ "health": [], "wal_archives": [cluster("ready")] }),
			)
			.await;
			resp.assert_status_ok();
			assert_eq!(named(&resp.json()), vec![SYSID]);
			let held = current(&mut conn, machine).await;
			assert_eq!(held.len(), 1);
			assert_eq!(held[0].group_id, group);
			assert_eq!(held[0].state(), ArchiveState::Ready);

			let resp = push(&public, &cert, machine, serde_json::json!({ "health": [] })).await;
			resp.assert_status_ok();
			assert_eq!(named(&resp.json()), vec![SYSID]);
			assert_eq!(current(&mut conn, machine).await.len(), 1);

			// A newer agent reporting a field this Canopy does not know still
			// gets its cluster recorded, rather than losing the whole push.
			let mut newer = cluster("archiving");
			newer["something_canopy_has_yet_to_learn"] = "17/B000000".into();
			let resp = push(
				&public,
				&cert,
				machine,
				serde_json::json!({ "health": [], "wal_archives": [newer] }),
			)
			.await;
			resp.assert_status_ok();
			let held = current(&mut conn, machine).await;
			assert_eq!(held.len(), 1);
			assert_eq!(held[0].state(), ArchiveState::Archiving);

			let resp = push(
				&public,
				&cert,
				machine,
				serde_json::json!({ "health": [], "wal_archives": [] }),
			)
			.await;
			resp.assert_status_ok();
			assert!(named(&resp.json()).is_empty());
			assert!(current(&mut conn, machine).await.is_empty());
		},
	)
	.await
}

/// Only alertd runs backups, so another source's clusters are not recorded and
/// its answer names none.
// spec: STA#push
#[tokio::test(flavor = "multi_thread")]
async fn another_sources_clusters_are_ignored() {
	commons_tests::server::run_with_device_auth(
		"server",
		async |mut conn, cert, device_id, public, _| {
			let (machine, _) = archivable_machine(&mut conn, device_id).await;

			let resp = push(
				&public,
				&cert,
				machine,
				serde_json::json!({
					"source": "seedling",
					"health": [],
					"wal_archives": [cluster("ready")],
				}),
			)
			.await;
			resp.assert_status_ok();
			assert!(named(&resp.json()).is_empty());
			assert!(current(&mut conn, machine).await.is_empty());

			// A list Canopy would not read either way costs that source
			// nothing, however malformed: its health checks still land.
			let mut hex = cluster("ready");
			hex["system_identifier"] = "0x1f".into();
			let resp = push(
				&public,
				&cert,
				machine,
				serde_json::json!({
					"source": "seedling",
					"health": [],
					"wal_archives": [hex],
				}),
			)
			.await;
			resp.assert_status_ok();
			assert!(current(&mut conn, machine).await.is_empty());
		},
	)
	.await
}

// spec: BAK#archivable-clusters
#[tokio::test(flavor = "multi_thread")]
async fn malformed_clusters_are_refused() {
	commons_tests::server::run_with_device_auth(
		"server",
		async |mut conn, cert, device_id, public, _| {
			let (machine, _) = archivable_machine(&mut conn, device_id).await;

			let mut hex = cluster("ready");
			hex["system_identifier"] = "0x1f".into();
			let mut too_large = cluster("ready");
			too_large["system_identifier"] = "18446744073709551616".into();
			let mut padded = cluster("ready");
			padded["system_identifier"] = format!("0{SYSID}").into();
			let mut bad_segment = cluster("archiving");
			bad_segment["last_archived_segment"] = "not-a-segment".into();
			let mut bad_size = cluster("ready");
			bad_size["segment_size"] = 1000.into();
			for clusters in [
				vec![hex],
				vec![too_large],
				vec![padded],
				vec![cluster("ready"), cluster("archiving")],
				vec![bad_segment],
				vec![bad_size],
			] {
				let resp = push(
					&public,
					&cert,
					machine,
					serde_json::json!({ "health": [], "wal_archives": clusters }),
				)
				.await;
				resp.assert_status(http::StatusCode::BAD_REQUEST);
			}
			assert!(current(&mut conn, machine).await.is_empty());
		},
	)
	.await
}

/// A cluster is named while archiving is switched on for the machine, its base
/// backup type is enabled, and it is not reporting itself not ready.
// spec: BAK#enabling-archiving
#[tokio::test(flavor = "multi_thread")]
async fn naming_follows_switch_capability_and_state() {
	commons_tests::server::run_with_device_auth(
		"server",
		async |mut conn, cert, device_id, public, _| {
			let group = make_group(&mut conn).await;
			let machine = make_server(&mut conn, device_id, Some(group)).await;
			make_config(&mut conn, group, "ready").await;
			declare_capability_disabled(&mut conn, machine, "tamanu-postgres").await;

			let report = async |state: &str| {
				let resp = push(
					&public,
					&cert,
					machine,
					serde_json::json!({ "health": [], "wal_archives": [cluster(state)] }),
				)
				.await;
				resp.assert_status_ok();
				named(&resp.json())
			};

			assert!(report("ready").await.is_empty(), "switched off");

			switch(&mut conn, Some(group), None, true).await;
			assert!(report("ready").await.is_empty(), "base type disabled");

			sql_query(
				"UPDATE machine_backup_capabilities SET enabled = true WHERE machine_id = $1",
			)
			.bind::<sql_types::Uuid, _>(machine)
			.execute(&mut conn)
			.await
			.expect("enable the type");
			assert_eq!(report("waiting-restart").await, vec![SYSID]);
			assert_eq!(report("archiving").await, vec![SYSID]);
			assert!(report("not-ready").await.is_empty(), "not ready");

			switch(&mut conn, None, Some(machine), false).await;
			assert!(
				report("archiving").await.is_empty(),
				"the machine's own setting wins over its group's"
			);
		},
	)
	.await
}

/// No archive is named for a group whose configuration is not ready.
// spec: BAK#enabling-archiving
#[tokio::test(flavor = "multi_thread")]
async fn nothing_named_without_a_ready_configuration() {
	commons_tests::server::run_with_device_auth(
		"server",
		async |mut conn, cert, device_id, public, _| {
			let group = make_group(&mut conn).await;
			let machine = make_server(&mut conn, device_id, Some(group)).await;
			make_config(&mut conn, group, "provisioning").await;
			enable_capability(&mut conn, machine, "tamanu-postgres").await;
			switch(&mut conn, None, None, true).await;

			let resp = push(
				&public,
				&cert,
				machine,
				serde_json::json!({ "health": [], "wal_archives": [cluster("ready")] }),
			)
			.await;
			resp.assert_status_ok();
			assert!(named(&resp.json()).is_empty());
		},
	)
	.await
}

// spec: BAK#target
#[tokio::test(flavor = "multi_thread")]
async fn target_is_the_machines_own_destination() {
	commons_tests::server::run_with_device_auth(
		"server",
		async |mut conn, cert, device_id, public, _| {
			let (machine, group) = archivable_machine(&mut conn, device_id).await;

			let get = async |query: &str| {
				public
					.get(&format!("/wal-archive-target{query}"))
					.add_header("x-forwarded-client-cert", &format!("Cert={cert}"))
					.await
			};

			get("").await.assert_status(http::StatusCode::CONFLICT);

			observe(&mut conn, machine, group, SYSID, ArchiveState::Ready).await;
			let resp = get("").await;
			resp.assert_status_ok();
			let body: serde_json::Value = resp.json();
			assert_eq!(body["storage"], "s3");
			assert_eq!(body["bucket"], "grp-bucket");
			assert_eq!(body["region"], "ap-southeast-2");
			assert_eq!(body["prefix"], format!("barman/{machine}/"));

			get(&format!("?machine_id={machine}"))
				.await
				.assert_status(http::StatusCode::BAD_REQUEST);
		},
	)
	.await
}

/// A restore reads an archive in its own group, another machine's included,
/// only while its restore window is open; an archive in another group is
/// refused.
// spec: BAK#target, BAK#the-restore-window
#[tokio::test(flavor = "multi_thread")]
async fn target_for_a_restore_names_an_archive_in_the_group() {
	commons_tests::server::run_with_device_auth(
		"server",
		async |mut conn, cert, device_id, public, _| {
			let (machine, group) = archivable_machine(&mut conn, device_id).await;
			let (other_device, _) = seed_device(&mut conn, "server").await;
			let other = make_server(&mut conn, other_device, Some(group)).await;
			observe(&mut conn, other, group, SYSID, ArchiveState::Archiving).await;

			let elsewhere = make_group(&mut conn).await;
			let (far_device, _) = seed_device(&mut conn, "server").await;
			let far = make_server(&mut conn, far_device, Some(elsewhere)).await;
			observe(&mut conn, far, elsewhere, SYSID, ArchiveState::Archiving).await;

			let get = async |owner: Uuid| {
				public
					.get(&format!(
						"/wal-archive-target?machine_id={owner}&system_identifier={SYSID}"
					))
					.add_header("x-forwarded-client-cert", &format!("Cert={cert}"))
					.await
			};

			get(other).await.assert_status(http::StatusCode::CONFLICT);

			allow_restore(&mut conn, machine).await;
			let resp = get(other).await;
			resp.assert_status_ok();
			let body: serde_json::Value = resp.json();
			assert_eq!(body["prefix"], format!("barman/{other}/"));

			get(far).await.assert_status(http::StatusCode::CONFLICT);
		},
	)
	.await
}

/// Without STS the gates still answer first: nothing named is a conflict, and a
/// named cluster reaches the issuer.
// spec: BAK#credentials
#[tokio::test(flavor = "multi_thread")]
async fn archive_credentials_need_a_named_cluster() {
	commons_tests::server::run_with_device_auth(
		"server",
		async |mut conn, cert, device_id, public, _| {
			let (machine, group) = archivable_machine(&mut conn, device_id).await;

			let mint = async || {
				public
					.post("/wal-archive-credentials")
					.add_header("x-forwarded-client-cert", &format!("Cert={cert}"))
					.json(&serde_json::json!({ "type": "tamanu-postgres" }))
					.await
			};

			mint().await.assert_status(http::StatusCode::CONFLICT);
			observe(&mut conn, machine, group, SYSID, ArchiveState::NotReady).await;
			mint().await.assert_status(http::StatusCode::CONFLICT);
			observe(&mut conn, machine, group, SYSID, ArchiveState::Ready).await;
			mint().await.assert_status(http::StatusCode::BAD_GATEWAY);
		},
	)
	.await
}

/// Archive credentials reach the machine's own destination, are recorded as
/// archive issuances, and hold no rotation back.
// spec: BAK#credentials
#[tokio::test(flavor = "multi_thread")]
async fn archive_credentials_reach_the_machines_destination() {
	commons_tests::db::TestDb::run(async |mut conn, url| {
		let (device_id, cert) = seed_device(&mut conn, "server").await;
		let (machine, group) = archivable_machine(&mut conn, device_id).await;
		observe(&mut conn, machine, group, SYSID, ArchiveState::Ready).await;

		let destination = format!("arn:aws:s3:::grp-bucket/barman/{machine}/*");
		let rule = assume_role_rule_matching(move |policy| {
			policy.is_some_and(|p| p.contains(&destination) && !p.contains("DeleteObject"))
		});
		let sts = aws_smithy_mocks::mock_client!(aws_sdk_sts, RuleMode::MatchAny, [&rule]);
		let public = public_server_with_sts(&url, sts);

		let resp = public
			.post("/wal-archive-credentials")
			.add_header("x-forwarded-client-cert", &format!("Cert={cert}"))
			.json(&serde_json::json!({ "type": "tamanu-postgres" }))
			.await;
		resp.assert_status_ok();
		assert_eq!(
			resp.json::<serde_json::Value>()["AccessKeyId"],
			"AKIATESTKEY"
		);

		let issuances = BackupCredentialIssuance::list_for_group(&mut conn, group, 10)
			.await
			.unwrap();
		assert_eq!(issuances.len(), 1);
		assert_eq!(issuances[0].purpose, IssuancePurpose::Archive);
		assert!(
			!BackupCredentialIssuance::any_live_for_group(&mut conn, group, Timestamp::now())
				.await
				.unwrap(),
			"a machine holds archive credentials continuously, so they never hold a rotation"
		);
	})
	.await;
}

/// A restore naming another machine's archive reads that archive alone.
// spec: BAK#the-restore-window
#[tokio::test(flavor = "multi_thread")]
async fn restore_credentials_read_the_named_archive() {
	commons_tests::db::TestDb::run(async |mut conn, url| {
		let (device_id, cert) = seed_device(&mut conn, "server").await;
		let (machine, group) = archivable_machine(&mut conn, device_id).await;
		let (other_device, _) = seed_device(&mut conn, "server").await;
		let other = make_server(&mut conn, other_device, Some(group)).await;
		observe(&mut conn, other, group, SYSID, ArchiveState::Archiving).await;
		allow_restore(&mut conn, machine).await;

		let archive = format!("arn:aws:s3:::grp-bucket/barman/{other}/{SYSID}/*");
		let rule = assume_role_rule_matching(move |policy| {
			policy.is_some_and(|p| p.contains(&archive) && !p.contains("PutObject"))
		});
		let sts = aws_smithy_mocks::mock_client!(aws_sdk_sts, RuleMode::MatchAny, [&rule]);
		let public = public_server_with_sts(&url, sts);

		let mint = async |purpose: &str| {
			public
				.post("/backup-credentials")
				.add_header("x-forwarded-client-cert", &format!("Cert={cert}"))
				.json(&serde_json::json!({
					"type": "tamanu-postgres",
					"purpose": purpose,
					"archive": { "machine_id": other, "system_identifier": SYSID },
				}))
				.await
		};

		mint("backup")
			.await
			.assert_status(http::StatusCode::BAD_REQUEST);
		mint("restore").await.assert_status_ok();

		let issuances = BackupCredentialIssuance::list_for_group(&mut conn, group, 10)
			.await
			.unwrap();
		assert_eq!(issuances.len(), 1);
		assert_eq!(issuances[0].purpose, IssuancePurpose::Restore);
	})
	.await;
}
