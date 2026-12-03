//! HTTP tests for base keys on `POST /backup-credentials`: minting a recipient
//! for a base backup run, and handing a restore the identity of the snapshot it
//! replays from.

use aws_smithy_mocks::RuleMode;
use commons_servers::{
	backup_secrets::{BackupSecrets, SecretString},
	wal_keys,
};
use commons_tests::axum_test::TestServer;
use commons_types::backup::ArchiveState;
use database::backup::wal_keys::BaseKey;
use diesel::{sql_query, sql_types};
use diesel_async::{AsyncPgConnection, RunQueryDsl};
use uuid::Uuid;

use crate::{
	backup::{
		allow_restore, assume_role_rule_matching, make_server, public_server_with_stores,
		seed_device,
	},
	wal_archiving::{SYSID, archivable_machine, observe},
};

struct Fixture {
	public: TestServer,
	secrets: BackupSecrets,
	cert: String,
	machine: Uuid,
	group: Uuid,
	device: Uuid,
}

/// A machine archiving one cluster, behind a server whose STS answers anything.
async fn fixture(conn: &mut AsyncPgConnection, url: &str, with_secrets: bool) -> Fixture {
	let (device, cert) = seed_device(conn, "server").await;
	let (machine, group) = archivable_machine(conn, device).await;
	observe(conn, machine, group, SYSID, ArchiveState::Ready).await;
	let rule = assume_role_rule_matching(|_| true);
	let sts = aws_smithy_mocks::mock_client!(aws_sdk_sts, RuleMode::MatchAny, [&rule]);
	let secrets = BackupSecrets::memory();
	let public = public_server_with_stores(url, sts, with_secrets.then(|| secrets.clone()));
	Fixture {
		public,
		secrets,
		cert,
		machine,
		group,
		device,
	}
}

impl Fixture {
	async fn backup(&self, body: serde_json::Value) -> commons_tests::axum_test::TestResponse {
		let mut request = serde_json::json!({ "type": "tamanu-postgres", "purpose": "backup" });
		request
			.as_object_mut()
			.unwrap()
			.extend(body.as_object().unwrap().clone());
		self.public
			.post("/backup-credentials")
			.add_header("x-forwarded-client-cert", &format!("Cert={}", self.cert))
			.json(&request)
			.await
	}

	async fn mint(&self, run: Uuid) -> String {
		let resp = self
			.backup(serde_json::json!({ "run_id": run, "system_identifier": SYSID }))
			.await;
		resp.assert_status_ok();
		let body: serde_json::Value = resp.json();
		assert!(
			body.get("Identity").is_none(),
			"no identity goes to a backup"
		);
		body["Recipient"].as_str().expect("a recipient").to_owned()
	}

	async fn restore(
		&self,
		archive_machine: Uuid,
		snapshot_id: Option<&str>,
	) -> commons_tests::axum_test::TestResponse {
		let mut archive = serde_json::json!({
			"machine_id": archive_machine,
			"system_identifier": SYSID,
		});
		if let Some(snapshot_id) = snapshot_id {
			archive["snapshot_id"] = snapshot_id.into();
		}
		self.public
			.post("/backup-credentials")
			.add_header("x-forwarded-client-cert", &format!("Cert={}", self.cert))
			.json(&serde_json::json!({
				"type": "tamanu-postgres",
				"purpose": "restore",
				"archive": archive,
			}))
			.await
	}

	/// The identity the secret store holds for a run's key of this fixture's
	/// archive.
	async fn held(&self, conn: &mut AsyncPgConnection, run: Uuid) -> SecretString {
		let key = BaseKey::for_run(conn, run).await.unwrap().expect("a key");
		self.secrets.read_base_key(&key).await.expect("an identity")
	}
}

/// Record the run as a base backup that produced `snapshot_id`.
async fn report(conn: &mut AsyncPgConnection, f: &Fixture, run: Uuid, snapshot_id: &str) {
	sql_query(
		"INSERT INTO backup_runs (id, device_id, group_id, machine_id, type, purpose, outcome, snapshot_id) \
		 VALUES ($1, $2, $3, $4, 'tamanu-postgres', 'backup', 'success', $5)",
	)
	.bind::<sql_types::Uuid, _>(run)
	.bind::<sql_types::Uuid, _>(f.device)
	.bind::<sql_types::Uuid, _>(f.group)
	.bind::<sql_types::Uuid, _>(f.machine)
	.bind::<sql_types::Text, _>(snapshot_id)
	.execute(conn)
	.await
	.expect("report the run");
}

/// A run's key is minted on its first request and is the same on every later
/// one, its identity is held in the secret store and only its recipient is
/// returned.
// spec: BAK#base-keys
#[tokio::test(flavor = "multi_thread")]
async fn a_run_is_minted_one_key_and_answered_with_its_recipient() {
	commons_tests::db::TestDb::run(async |mut conn, url| {
		let f = fixture(&mut conn, &url, true).await;
		let run = Uuid::new_v4();

		let first = f.mint(run).await;
		assert_eq!(f.mint(run).await, first);
		assert_ne!(f.mint(Uuid::new_v4()).await, first, "a run of its own");

		let identity = f.held(&mut conn, run).await;
		assert!(wal_keys::answers_to(&identity, &first));

		let log = database::audit::find(
			&mut conn,
			&database::audit::Filter {
				include_routine: true,
				limit: 100,
				..Default::default()
			},
		)
		.await
		.unwrap();
		let minted: Vec<_> = log
			.iter()
			.filter(|e| e.action == "wal_base_key_minted")
			.collect();
		assert_eq!(minted.len(), 2, "one entry per run, not per request");
		assert!(
			minted
				.iter()
				.all(|e| e.status == database::audit::Status::Done)
		);
		let text = serde_json::to_string(&minted).unwrap();
		assert!(!text.contains("AGE-SECRET-KEY"));
		assert!(
			!text.contains(&first),
			"the recipient is not in the entry either"
		);
	})
	.await;
}

/// Two requests for one run at once get one recipient, and the identity held
/// is the one that recipient answers to.
// spec: BAK#base-keys
#[tokio::test(flavor = "multi_thread")]
async fn requests_racing_for_a_run_agree_on_one_key() {
	commons_tests::db::TestDb::run(async |mut conn, url| {
		let f = fixture(&mut conn, &url, true).await;
		let run = Uuid::new_v4();

		let (a, b) = tokio::join!(f.mint(run), f.mint(run));
		assert_eq!(a, b);
		assert!(wal_keys::answers_to(&f.held(&mut conn, run).await, &a));
	})
	.await;
}

/// Each refusal the failure contract gives for a `system_identifier`.
// spec: BAK#base-keys
#[tokio::test(flavor = "multi_thread")]
async fn a_system_identifier_is_refused_where_it_contradicts_the_request() {
	commons_tests::db::TestDb::run(async |mut conn, url| {
		let f = fixture(&mut conn, &url, true).await;
		let run = Uuid::new_v4();

		f.backup(serde_json::json!({ "system_identifier": SYSID }))
			.await
			.assert_status(http::StatusCode::BAD_REQUEST);

		let restore = f
			.public
			.post("/backup-credentials")
			.add_header("x-forwarded-client-cert", &format!("Cert={}", f.cert))
			.json(&serde_json::json!({
				"type": "tamanu-postgres",
				"purpose": "restore",
				"run_id": run,
				"system_identifier": SYSID,
			}))
			.await;
		restore.assert_status(http::StatusCode::BAD_REQUEST);

		// The run is not keyed to another cluster once it holds a key.
		observe(&mut conn, f.machine, f.group, "1", ArchiveState::Ready).await;
		f.mint(run).await;
		f.backup(serde_json::json!({ "run_id": run, "system_identifier": "1" }))
			.await
			.assert_status(http::StatusCode::CONFLICT);

		assert!(
			BaseKey::for_run(&mut conn, Uuid::new_v4())
				.await
				.unwrap()
				.is_none()
		);
	})
	.await;
}

/// A cluster Canopy holds no archive for yet is still backed up: the
/// credentials are issued without a recipient and nothing is minted, and the
/// run is keyed once the archive is on record.
// spec: BAK#base-keys
#[tokio::test(flavor = "multi_thread")]
async fn a_cluster_with_no_archive_on_record_is_backed_up_without_a_recipient() {
	commons_tests::db::TestDb::run(async |mut conn, url| {
		let f = fixture(&mut conn, &url, true).await;
		let run = Uuid::new_v4();

		let resp = f
			.backup(serde_json::json!({ "run_id": run, "system_identifier": "1" }))
			.await;
		resp.assert_status_ok();
		let body: serde_json::Value = resp.json();
		assert_eq!(body["AccessKeyId"], "AKIATESTKEY");
		assert!(body.get("Recipient").is_none());
		assert!(BaseKey::for_run(&mut conn, run).await.unwrap().is_none());

		// An archive of another base backup type is no archive for this one.
		sql_query(
			"UPDATE wal_archives SET base_type = 'other-postgres' WHERE system_identifier = $1",
		)
		.bind::<sql_types::Text, _>(SYSID)
		.execute(&mut conn)
		.await
		.unwrap();
		let resp = f
			.backup(serde_json::json!({ "run_id": run, "system_identifier": SYSID }))
			.await;
		resp.assert_status_ok();
		assert!(resp.json::<serde_json::Value>().get("Recipient").is_none());

		observe(&mut conn, f.machine, f.group, "1", ArchiveState::Ready).await;
		let resp = f
			.backup(serde_json::json!({ "run_id": run, "system_identifier": "1" }))
			.await;
		resp.assert_status_ok();
		assert!(
			resp.json::<serde_json::Value>()["Recipient"].is_string(),
			"keyed once the archive is on record"
		);
	})
	.await;
}

/// Without a secret store nothing is minted and no credentials are issued.
// spec: BAK#base-keys
#[tokio::test(flavor = "multi_thread")]
async fn no_secret_store_means_no_key_and_no_credentials() {
	commons_tests::db::TestDb::run(async |mut conn, url| {
		let f = fixture(&mut conn, &url, false).await;
		let run = Uuid::new_v4();

		f.backup(serde_json::json!({ "run_id": run, "system_identifier": SYSID }))
			.await
			.assert_status(http::StatusCode::BAD_GATEWAY);
		assert!(BaseKey::for_run(&mut conn, run).await.unwrap().is_none());
		assert!(
			database::BackupCredentialIssuance::list_for_group(&mut conn, f.group, 10)
				.await
				.unwrap()
				.is_empty()
		);
	})
	.await;
}

/// A restore naming a snapshot is handed the identity of that base backup's
/// key and no other; naming none, it is handed none.
// spec: BAK#archive-reads
#[tokio::test(flavor = "multi_thread")]
async fn a_restore_is_handed_the_identity_of_its_own_base_backup_alone() {
	commons_tests::db::TestDb::run(async |mut conn, url| {
		let f = fixture(&mut conn, &url, true).await;
		allow_restore(&mut conn, f.machine).await;
		let (older, newer) = (Uuid::new_v4(), Uuid::new_v4());
		let recipient_older = f.mint(older).await;
		let recipient_newer = f.mint(newer).await;
		report(&mut conn, &f, older, "snap-older").await;
		report(&mut conn, &f, newer, "snap-newer").await;

		let resp = f.restore(f.machine, Some("snap-older")).await;
		resp.assert_status_ok();
		let body: serde_json::Value = resp.json();
		let identity: SecretString = body["Identity"].as_str().expect("an identity").into();
		assert!(wal_keys::answers_to(&identity, &recipient_older));
		assert!(!wal_keys::answers_to(&identity, &recipient_newer));
		assert!(body.get("Recipient").is_none());

		let resp = f.restore(f.machine, None).await;
		resp.assert_status_ok();
		assert!(resp.json::<serde_json::Value>().get("Identity").is_none());

		let log = database::audit::find(
			&mut conn,
			&database::audit::Filter {
				include_routine: true,
				limit: 100,
				..Default::default()
			},
		)
		.await
		.unwrap();
		let issued: Vec<_> = log
			.iter()
			.filter(|e| e.action == "wal_base_key_issued")
			.collect();
		assert_eq!(issued.len(), 1, "only the request that was handed one");
		assert_eq!(issued[0].detail["snapshot_id"], "snap-older");
		assert!(
			!serde_json::to_string(&issued)
				.unwrap()
				.contains("AGE-SECRET-KEY")
		);
	})
	.await;
}

/// A snapshot no run produced, and one that is not a base backup of the
/// archive named, are refused.
// spec: BAK#archive-reads
#[tokio::test(flavor = "multi_thread")]
async fn a_snapshot_that_is_no_base_backup_of_the_archive_is_refused() {
	commons_tests::db::TestDb::run(async |mut conn, url| {
		let f = fixture(&mut conn, &url, true).await;
		allow_restore(&mut conn, f.machine).await;

		f.restore(f.machine, Some("snap-unknown"))
			.await
			.assert_status(http::StatusCode::CONFLICT);

		// A run that reported a snapshot but was never keyed for the archive:
		// the snapshot of a different cluster's base backup, say.
		report(&mut conn, &f, Uuid::new_v4(), "snap-other").await;
		f.restore(f.machine, Some("snap-other"))
			.await
			.assert_status(http::StatusCode::CONFLICT);

		// Another machine's key does not open this machine's archive.
		let (other_device, _) = seed_device(&mut conn, "server").await;
		let other = make_server(&mut conn, other_device, Some(f.group)).await;
		observe(&mut conn, other, f.group, SYSID, ArchiveState::Archiving).await;
		let run = Uuid::new_v4();
		f.mint(run).await;
		report(&mut conn, &f, run, "snap-mine").await;
		f.restore(other, Some("snap-mine"))
			.await
			.assert_status(http::StatusCode::CONFLICT);
		f.restore(f.machine, Some("snap-mine"))
			.await
			.assert_status_ok();
	})
	.await;
}
