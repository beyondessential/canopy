//! DB-level tests for WAL archives: the schedule chain a machine's archives put
//! it on, and the detections the sweep files over them.

use commons_tests::db::TestDb;
use commons_types::backup::{
	ArchiveState, BackupType, ScheduleChain,
	schedule::{Schedule, ScheduleLayer},
};
use database::backup::{
	refs,
	schedules::{self, ARCHIVING_FLEET_DEFAULT, LayerKey, ScheduleBook},
	wal::{
		Analysis, Gap, Inventory, ReplayStart, ReportedCluster, WalArchive, WalArchiveSpan,
		barman::{SegmentSize, WalPosition},
		base_backups,
	},
	wal_detection,
};
use database::diesel_async::AsyncPgConnection;
use diesel::{QueryableByName, sql_query, sql_types};
use diesel_async::RunQueryDsl;
use jiff::{SignedDuration, Timestamp};
use uuid::Uuid;

const SYSID: &str = "7401234567890123456";

#[derive(QueryableByName)]
struct RowId {
	#[diesel(sql_type = sql_types::Uuid)]
	id: Uuid,
}

fn pg() -> BackupType {
	BackupType::TamanuPostgres
}

fn hours_ago(now: Timestamp, hours: i64) -> Timestamp {
	now - SignedDuration::from_hours(hours)
}

/// Now, to the second, so a moment reads back from postgres as written.
fn now() -> Timestamp {
	Timestamp::from_second(Timestamp::now().as_second()).unwrap()
}

/// A group whose backup configuration is ready, as detection needs.
async fn insert_group(conn: &mut AsyncPgConnection) -> Uuid {
	let group = sql_query("INSERT INTO server_groups (name) VALUES ('wal') RETURNING id")
		.get_result::<RowId>(conn)
		.await
		.unwrap()
		.id;
	set_config(conn, group, "ready").await;
	group
}

/// Give a group a backup configuration in `status`, replacing any it has.
async fn set_config(conn: &mut AsyncPgConnection, group: Uuid, status: &str) {
	sql_query(
		"INSERT INTO server_group_backup_config \
		 (group_id, bucket, prefix, target_role_arn, maintenance_role_arn, repo_password_ref, \
		  status, mode, placement) \
		 VALUES ($1, 'b', '', 'arn:aws:iam::1:role/t', 'arn:aws:iam::1:role/m', 'pw', $2, \
		  'from_birth', 'external') \
		 ON CONFLICT (group_id) DO UPDATE SET status = EXCLUDED.status",
	)
	.bind::<sql_types::Uuid, _>(group)
	.bind::<sql_types::Text, _>(status)
	.execute(conn)
	.await
	.expect("set the group's backup configuration");
}

async fn insert_machine(conn: &mut AsyncPgConnection, group_id: Uuid) -> Uuid {
	sql_query("INSERT INTO machines (name, group_id) VALUES ('box', $1) RETURNING id")
		.bind::<sql_types::Uuid, _>(group_id)
		.get_result::<RowId>(conn)
		.await
		.unwrap()
		.id
}

fn cluster(state: ArchiveState, writing: &str, archived: Option<&str>) -> ReportedCluster {
	ReportedCluster {
		system_identifier: SYSID.into(),
		base_type: pg(),
		major_version: 17,
		segment_size: None,
		state,
		not_ready_reason: None,
		timeline: Some(1),
		written_lsn: None,
		writing_segment: Some(writing.into()),
		last_archived_segment: archived.map(Into::into),
		last_archived_at: None,
	}
}

async fn observe(
	conn: &mut AsyncPgConnection,
	machine: Uuid,
	group: Uuid,
	report: ReportedCluster,
	at: Timestamp,
) {
	WalArchive::observe(conn, machine, group, &[report], at)
		.await
		.unwrap();
}

async fn archive(conn: &mut AsyncPgConnection, machine: Uuid) -> WalArchive {
	WalArchive::current_for_machine(conn, machine)
		.await
		.unwrap()
		.pop()
		.expect("an archive")
}

async fn resolved(
	conn: &mut AsyncPgConnection,
	machine: Uuid,
	group: Uuid,
) -> commons_types::backup::schedule::EffectiveSchedule {
	ScheduleBook::load(conn, Some(&[group]), Some(&[machine]))
		.await
		.unwrap()
		.resolve(machine, Some(group), &pg())
}

// ---------------------------------------------------------------------------
// Chains
// ---------------------------------------------------------------------------

/// A machine archiving a cluster takes the archiving chain from when it started,
/// falls back to the ordinary chain while archiving is stalled, and returns
/// when it catches up.
// spec: BKO#while-wal-is-archived
#[tokio::test(flavor = "multi_thread")]
async fn the_chain_follows_whether_the_cluster_is_archiving() {
	TestDb::run(|mut conn, _url| async move {
		let group = insert_group(&mut conn).await;
		let machine = insert_machine(&mut conn, group).await;
		let now = now();

		observe(
			&mut conn,
			machine,
			group,
			cluster(ArchiveState::Ready, "000000010000000000000002", None),
			hours_ago(now, 30),
		)
		.await;
		assert_eq!(
			resolved(&mut conn, machine, group).await.chain,
			ScheduleChain::Ordinary
		);

		let started = hours_ago(now, 20);
		let caught_up = cluster(
			ArchiveState::Archiving,
			"000000010000000000000003",
			Some("000000010000000000000002"),
		);
		observe(&mut conn, machine, group, caught_up.clone(), started).await;
		let effective = resolved(&mut conn, machine, group).await;
		assert_eq!(effective.chain, ScheduleChain::Archiving);
		assert_eq!(effective.schedule, ARCHIVING_FLEET_DEFAULT);
		assert_eq!(effective.since, Some(started));

		schedules::set_archiving_schedule(
			&mut conn,
			LayerKey::Group(group),
			&pg(),
			&Schedule::Interval { seconds: 86_400 },
			Some("op"),
		)
		.await
		.unwrap();
		let effective = resolved(&mut conn, machine, group).await;
		assert_eq!(effective.layer, Some(ScheduleLayer::Group));
		assert_eq!(effective.schedule, Schedule::Interval { seconds: 86_400 });

		// Three segments completed and unarchived, unchanged for over twelve
		// hours.
		let behind = cluster(
			ArchiveState::Archiving,
			"000000010000000000000006",
			Some("000000010000000000000002"),
		);
		observe(
			&mut conn,
			machine,
			group,
			behind.clone(),
			hours_ago(now, 14),
		)
		.await;
		assert_eq!(
			resolved(&mut conn, machine, group).await.chain,
			ScheduleChain::Archiving
		);
		let stalled = hours_ago(now, 1);
		observe(&mut conn, machine, group, behind, stalled).await;
		assert!(archive(&mut conn, machine).await.stalled_since.is_some());
		let effective = resolved(&mut conn, machine, group).await;
		assert_eq!(effective.chain, ScheduleChain::Ordinary);
		assert!(
			effective.since >= Some(stalled),
			"the move counts as taking effect"
		);

		observe(&mut conn, machine, group, caught_up, now).await;
		assert_eq!(
			resolved(&mut conn, machine, group).await.chain,
			ScheduleChain::Archiving
		);
	})
	.await;
}

/// Two clusters on one base type keep the ordinary chain while either is not
/// archiving.
// spec: BKO#while-wal-is-archived
#[tokio::test(flavor = "multi_thread")]
async fn every_cluster_of_the_type_must_be_archiving() {
	TestDb::run(|mut conn, _url| async move {
		let group = insert_group(&mut conn).await;
		let machine = insert_machine(&mut conn, group).await;
		let archiving = cluster(
			ArchiveState::Archiving,
			"000000010000000000000003",
			Some("000000010000000000000002"),
		);
		let mut other = cluster(
			ArchiveState::WaitingRestart,
			"000000010000000000000001",
			None,
		);
		other.system_identifier = "7409999999999999999".into();
		WalArchive::observe(
			&mut conn,
			machine,
			group,
			&[archiving, other],
			Timestamp::now(),
		)
		.await
		.unwrap();
		assert_eq!(
			resolved(&mut conn, machine, group).await.chain,
			ScheduleChain::Ordinary
		);
	})
	.await;
}

/// A machine moved to another group leaves its archives behind, and its
/// schedule with them.
// spec: BAK#archivable-clusters
#[tokio::test(flavor = "multi_thread")]
async fn a_moved_machine_leaves_the_archiving_chain() {
	TestDb::run(|mut conn, _url| async move {
		let group = insert_group(&mut conn).await;
		let machine = insert_machine(&mut conn, group).await;
		observe(
			&mut conn,
			machine,
			group,
			cluster(
				ArchiveState::Archiving,
				"000000010000000000000003",
				Some("000000010000000000000002"),
			),
			Timestamp::now(),
		)
		.await;
		assert_eq!(
			resolved(&mut conn, machine, group).await.chain,
			ScheduleChain::Archiving
		);

		let elsewhere = insert_group(&mut conn).await;
		sql_query("UPDATE machines SET group_id = $1 WHERE id = $2")
			.bind::<sql_types::Uuid, _>(elsewhere)
			.bind::<sql_types::Uuid, _>(machine)
			.execute(&mut conn)
			.await
			.unwrap();
		WalArchive::machine_moved(&mut conn, machine, Some(elsewhere))
			.await
			.unwrap();

		assert!(
			WalArchive::current_for_machine(&mut conn, machine)
				.await
				.unwrap()
				.is_empty()
		);
		assert_eq!(
			resolved(&mut conn, machine, elsewhere).await.chain,
			ScheduleChain::Ordinary
		);
	})
	.await;
}

// ---------------------------------------------------------------------------
// Detections
// ---------------------------------------------------------------------------

#[derive(QueryableByName, Debug)]
struct IssueRow {
	#[diesel(sql_type = sql_types::Nullable<sql_types::Text>)]
	observed_result: Option<String>,
	#[diesel(sql_type = sql_types::Nullable<sql_types::Text>)]
	effective_result: Option<String>,
	#[diesel(sql_type = sql_types::Bool)]
	open: bool,
	#[diesel(sql_type = sql_types::Nullable<sql_types::Jsonb>)]
	instances: Option<serde_json::Value>,
}

async fn issue(conn: &mut AsyncPgConnection, machine: Uuid, r#ref: &str) -> Option<IssueRow> {
	sql_query(
		"SELECT observed_result, effective_result, active AND resolved_at IS NULL AS open, instances \
		 FROM issues WHERE machine_id = $1 AND source = $2 AND \"ref\" = $3",
	)
	.bind::<sql_types::Uuid, _>(machine)
	.bind::<sql_types::Text, _>(refs::CANOPY_SOURCE)
	.bind::<sql_types::Text, _>(r#ref)
	.get_result::<IssueRow>(conn)
	.await
	.ok()
}

/// Raised as a warning that does not escalate, with an instance per cluster.
fn assert_raised(issue: Option<IssueRow>) {
	let issue = issue.expect("an issue");
	assert!(issue.open);
	assert_eq!(issue.observed_result.as_deref(), Some("failed"));
	assert_eq!(issue.effective_result.as_deref(), Some("warning"));
	let instances = issue.instances.expect("instances");
	assert_eq!(instances[SYSID]["observed"], "failed");
}

fn assert_cleared(issue: Option<IssueRow>) {
	assert!(!issue.expect("an issue").open);
}

fn span(archive_id: Uuid, first: &str, last: &str, landed: Timestamp) -> WalArchiveSpan {
	WalArchiveSpan {
		archive_id,
		timeline: 1,
		first_segment: first.into(),
		last_segment: last.into(),
		first_landed_at: landed,
		last_landed_at: landed,
	}
}

// spec: BKJ#detection
#[tokio::test(flavor = "multi_thread")]
async fn a_stalled_archive_is_raised_until_it_catches_up() {
	TestDb::run(|mut conn, _url| async move {
		let group = insert_group(&mut conn).await;
		let machine = insert_machine(&mut conn, group).await;
		let now = now();
		let behind = cluster(
			ArchiveState::Archiving,
			"000000010000000000000006",
			Some("000000010000000000000002"),
		);
		observe(
			&mut conn,
			machine,
			group,
			behind.clone(),
			hours_ago(now, 13),
		)
		.await;
		wal_detection::sweep(&mut conn).await.unwrap();
		assert!(issue(&mut conn, machine, refs::WAL_STALLED).await.is_none());

		observe(&mut conn, machine, group, behind, now).await;
		wal_detection::sweep(&mut conn).await.unwrap();
		assert_raised(issue(&mut conn, machine, refs::WAL_STALLED).await);

		observe(
			&mut conn,
			machine,
			group,
			cluster(
				ArchiveState::Archiving,
				"000000010000000000000007",
				Some("000000010000000000000006"),
			),
			now,
		)
		.await;
		wal_detection::sweep(&mut conn).await.unwrap();
		assert_cleared(issue(&mut conn, machine, refs::WAL_STALLED).await);
	})
	.await;
}

/// A stall is read from what the cluster reports, so a machine that has gone
/// quiet stops being raised for one: its archive stays current, since only a
/// later push retires it, and the warning would otherwise stand for as long as
/// the machine is away.
// spec: BKJ#wal-archive-signals
#[tokio::test(flavor = "multi_thread")]
async fn a_stall_gives_way_once_the_machine_stops_reporting() {
	TestDb::run(|mut conn, _url| async move {
		let group = insert_group(&mut conn).await;
		let machine = insert_machine(&mut conn, group).await;
		let now = now();
		let behind = cluster(
			ArchiveState::Archiving,
			"000000010000000000000006",
			Some("000000010000000000000002"),
		);
		// Behind for over twelve hours, and reporting it: a stall.
		observe(
			&mut conn,
			machine,
			group,
			behind.clone(),
			hours_ago(now, 13),
		)
		.await;
		observe(&mut conn, machine, group, behind.clone(), now).await;
		wal_detection::sweep(&mut conn).await.unwrap();
		assert_raised(issue(&mut conn, machine, refs::WAL_STALLED).await);

		// The machine goes quiet. Its archive stays current, but the report
		// behind the stall is older than the window that declared it.
		sql_query("UPDATE wal_archives SET last_reported_at = $1 WHERE machine_id = $2")
			.bind::<sql_types::Timestamptz, _>(jiff_diesel::Timestamp::from(hours_ago(now, 13)))
			.bind::<sql_types::Uuid, _>(machine)
			.execute(&mut conn)
			.await
			.unwrap();
		wal_detection::sweep(&mut conn).await.unwrap();
		assert_cleared(issue(&mut conn, machine, refs::WAL_STALLED).await);
	})
	.await;
}

/// An inspection finding a gap no base backup follows raises the gap, and one
/// missing the segment the cluster reported archived raises the reconcile;
/// both clear once the archive holds every segment.
// spec: BKJ#detection
#[tokio::test(flavor = "multi_thread")]
async fn inspection_raises_gaps_and_missing_segments() {
	TestDb::run(|mut conn, _url| async move {
		let group = insert_group(&mut conn).await;
		let machine = insert_machine(&mut conn, group).await;
		let now = now();
		let mut report = cluster(
			ArchiveState::Archiving,
			"00000001000000000000000A",
			Some("000000010000000000000009"),
		);
		report.last_archived_at = Some(hours_ago(now, 2));
		observe(&mut conn, machine, group, report, hours_ago(now, 2)).await;
		let id = archive(&mut conn, machine).await.id;

		let gapped = Inventory {
			spans: vec![
				span(
					id,
					"000000010000000000000001",
					"000000010000000000000003",
					hours_ago(now, 5),
				),
				span(
					id,
					"000000010000000000000006",
					"000000010000000000000008",
					hours_ago(now, 3),
				),
			],
			analysis: Analysis {
				uncovered_gap: Some(Gap {
					timeline: 1,
					first_missing: "000000010000000000000004".into(),
					last_missing: "000000010000000000000005".into(),
					count: 2,
					from: hours_ago(now, 5),
					to: hours_ago(now, 3),
				}),
				oldest_replay_segment: Some(1),
				..Default::default()
			},
			..Default::default()
		};
		WalArchiveSpan::record(&mut conn, id, &gapped, now)
			.await
			.unwrap();
		wal_detection::sweep(&mut conn).await.unwrap();
		assert_raised(issue(&mut conn, machine, refs::WAL_GAP).await);
		assert_raised(issue(&mut conn, machine, refs::WAL_RECONCILE).await);

		let whole = Inventory {
			spans: vec![span(
				id,
				"000000010000000000000001",
				"000000010000000000000009",
				hours_ago(now, 2),
			)],
			analysis: Analysis {
				oldest_replay_segment: Some(1),
				..Default::default()
			},
			..Default::default()
		};
		WalArchiveSpan::record(&mut conn, id, &whole, now)
			.await
			.unwrap();
		wal_detection::sweep(&mut conn).await.unwrap();
		assert_cleared(issue(&mut conn, machine, refs::WAL_GAP).await);
		assert_cleared(issue(&mut conn, machine, refs::WAL_RECONCILE).await);
	})
	.await;
}

/// Detection runs only for a group whose backup configuration is ready, so a
/// switch left on for the fleet raises nothing against a group with nowhere to
/// archive, and a machine's findings clear once its group stops being ready.
// spec: BKJ#group-interlock
#[tokio::test(flavor = "multi_thread")]
async fn detection_runs_only_for_a_ready_group() {
	TestDb::run(|mut conn, _url| async move {
		let group = insert_group(&mut conn).await;
		let machine = insert_machine(&mut conn, group).await;
		let now = now();
		sql_query("INSERT INTO wal_archiving_switch (enabled) VALUES (TRUE)")
			.execute(&mut conn)
			.await
			.unwrap();
		let not_ready = cluster(ArchiveState::NotReady, "000000010000000000000002", None);
		observe(
			&mut conn,
			machine,
			group,
			not_ready.clone(),
			hours_ago(now, 25),
		)
		.await;
		observe(&mut conn, machine, group, not_ready, now).await;

		set_config(&mut conn, group, "provisioning").await;
		wal_detection::sweep(&mut conn).await.unwrap();
		assert!(
			issue(&mut conn, machine, refs::WAL_PENDING).await.is_none(),
			"nothing raised while the group is not ready"
		);

		set_config(&mut conn, group, "ready").await;
		wal_detection::sweep(&mut conn).await.unwrap();
		assert_raised(issue(&mut conn, machine, refs::WAL_PENDING).await);

		set_config(&mut conn, group, "provisioning").await;
		wal_detection::sweep(&mut conn).await.unwrap();
		assert_cleared(issue(&mut conn, machine, refs::WAL_PENDING).await);
	})
	.await;
}

/// An inspection that finds a base backup marks the archive as having had
/// one, and one that finds none leaves the mark: retention reads it to tell
/// an archive whose base backups all expired from one whose tags never read.
// spec: BKJ#wal-archive-maintenance
#[tokio::test(flavor = "multi_thread")]
async fn an_archive_remembers_having_had_a_base_backup() {
	TestDb::run(|mut conn, _url| async move {
		let group = insert_group(&mut conn).await;
		let machine = insert_machine(&mut conn, group).await;
		let now = now();
		observe(
			&mut conn,
			machine,
			group,
			cluster(ArchiveState::Archiving, "000000010000000000000003", None),
			now,
		)
		.await;
		let id = archive(&mut conn, machine).await.id;
		assert_eq!(archive(&mut conn, machine).await.base_backup_seen_at, None);

		WalArchiveSpan::record(&mut conn, id, &Inventory::default(), hours_ago(now, 3))
			.await
			.unwrap();
		assert_eq!(
			archive(&mut conn, machine).await.base_backup_seen_at,
			None,
			"an inspection finding none marks nothing"
		);

		let with_base = Inventory {
			analysis: Analysis {
				base_backups: vec![hours_ago(now, 4)],
				..Default::default()
			},
			..Default::default()
		};
		WalArchiveSpan::record(&mut conn, id, &with_base, hours_ago(now, 2))
			.await
			.unwrap();
		WalArchiveSpan::record(&mut conn, id, &Inventory::default(), hours_ago(now, 1))
			.await
			.unwrap();
		assert_eq!(
			archive(&mut conn, machine).await.base_backup_seen_at,
			Some(hours_ago(now, 2)),
			"the mark stands once the base backup has gone"
		);
	})
	.await;
}

/// An inspection older than the report it would contradict reaches no
/// reconcile verdict: an upload retried after the cluster archived the segment
/// lands between the two, so the archive the inspection listed is not the one
/// the report describes.
// spec: BKJ#wal-archive-signals
#[tokio::test(flavor = "multi_thread")]
async fn an_inspection_before_the_report_raises_no_reconcile() {
	TestDb::run(|mut conn, _url| async move {
		let group = insert_group(&mut conn).await;
		let machine = insert_machine(&mut conn, group).await;
		let now = now();
		let mut report = cluster(
			ArchiveState::Archiving,
			"00000001000000000000000A",
			Some("000000010000000000000009"),
		);
		// Archived three hours ago, reported now: the inspection in between
		// lists an archive the report has not caught up with.
		report.last_archived_at = Some(hours_ago(now, 3));
		observe(&mut conn, machine, group, report, hours_ago(now, 1)).await;
		let id = archive(&mut conn, machine).await.id;

		let without_the_segment = Inventory {
			spans: vec![span(
				id,
				"000000010000000000000001",
				"000000010000000000000008",
				hours_ago(now, 2),
			)],
			analysis: Analysis {
				oldest_replay_segment: Some(1),
				..Default::default()
			},
			..Default::default()
		};
		WalArchiveSpan::record(&mut conn, id, &without_the_segment, hours_ago(now, 2))
			.await
			.unwrap();
		// Inspected an hour before the push that reported the segment.
		wal_detection::sweep(&mut conn).await.unwrap();
		assert!(
			issue(&mut conn, machine, refs::WAL_RECONCILE)
				.await
				.is_none(),
			"no verdict from an inspection older than the report"
		);

		// The same inventory, inspected after the report, does contradict it.
		WalArchiveSpan::record(&mut conn, id, &without_the_segment, now)
			.await
			.unwrap();
		wal_detection::sweep(&mut conn).await.unwrap();
		assert_raised(issue(&mut conn, machine, refs::WAL_RECONCILE).await);
	})
	.await;
}

/// A segment before where replay from the oldest retained base backup starts,
/// and any segment of an archive with no retained base backup, is not one the
/// archive is expected to hold: retention deletes the first, and the cluster
/// discards the second when it has no key to encrypt to.
// spec: BKJ#wal-archive-signals
#[tokio::test(flavor = "multi_thread")]
async fn a_segment_no_retained_base_backup_replays_raises_no_reconcile() {
	TestDb::run(|mut conn, _url| async move {
		let group = insert_group(&mut conn).await;
		let machine = insert_machine(&mut conn, group).await;
		let now = now();
		let mut report = cluster(
			ArchiveState::Archiving,
			"00000001000000000000000A",
			Some("000000010000000000000009"),
		);
		report.last_archived_at = Some(hours_ago(now, 2));
		observe(&mut conn, machine, group, report, hours_ago(now, 2)).await;
		let id = archive(&mut conn, machine).await.id;

		let inspected = |oldest: Option<u64>| Inventory {
			spans: vec![span(
				id,
				"000000010000000000000001",
				"000000010000000000000008",
				hours_ago(now, 2),
			)],
			analysis: Analysis {
				oldest_replay_segment: oldest,
				..Default::default()
			},
			..Default::default()
		};

		// The reported segment is 9: replay from a base backup starting at 9
		// needs it, so its absence is a contradiction.
		WalArchiveSpan::record(&mut conn, id, &inspected(Some(9)), now)
			.await
			.unwrap();
		wal_detection::sweep(&mut conn).await.unwrap();
		assert_raised(issue(&mut conn, machine, refs::WAL_RECONCILE).await);

		// Replay from a base backup that starts after it does not.
		WalArchiveSpan::record(&mut conn, id, &inspected(Some(10)), now)
			.await
			.unwrap();
		wal_detection::sweep(&mut conn).await.unwrap();
		assert_cleared(issue(&mut conn, machine, refs::WAL_RECONCILE).await);

		// Nor does an archive with no retained base backup.
		WalArchiveSpan::record(&mut conn, id, &inspected(Some(9)), now)
			.await
			.unwrap();
		wal_detection::sweep(&mut conn).await.unwrap();
		assert_raised(issue(&mut conn, machine, refs::WAL_RECONCILE).await);
		WalArchiveSpan::record(&mut conn, id, &inspected(None), now)
			.await
			.unwrap();
		wal_detection::sweep(&mut conn).await.unwrap();
		assert_cleared(issue(&mut conn, machine, refs::WAL_RECONCILE).await);
	})
	.await;
}

/// A cluster switched on that has reported itself not ready for over a day is
/// raised as pending, and cleared once it is ready.
// spec: BKJ#detection
#[tokio::test(flavor = "multi_thread")]
async fn a_cluster_switched_on_but_not_started_is_pending() {
	TestDb::run(|mut conn, _url| async move {
		let group = insert_group(&mut conn).await;
		let machine = insert_machine(&mut conn, group).await;
		let now = now();
		let mut not_ready = cluster(ArchiveState::NotReady, "000000010000000000000002", None);
		not_ready.not_ready_reason = Some("wal_level is minimal".into());
		observe(
			&mut conn,
			machine,
			group,
			not_ready.clone(),
			hours_ago(now, 25),
		)
		.await;
		observe(&mut conn, machine, group, not_ready, now).await;

		wal_detection::sweep(&mut conn).await.unwrap();
		assert!(
			issue(&mut conn, machine, refs::WAL_PENDING).await.is_none(),
			"switched off, so nothing is waiting"
		);

		sql_query("INSERT INTO wal_archiving_switch (server_group_id, enabled) VALUES ($1, TRUE)")
			.bind::<sql_types::Uuid, _>(group)
			.execute(&mut conn)
			.await
			.unwrap();
		wal_detection::sweep(&mut conn).await.unwrap();
		assert_raised(issue(&mut conn, machine, refs::WAL_PENDING).await);

		observe(
			&mut conn,
			machine,
			group,
			cluster(ArchiveState::Ready, "000000010000000000000002", None),
			now,
		)
		.await;
		wal_detection::sweep(&mut conn).await.unwrap();
		assert_cleared(issue(&mut conn, machine, refs::WAL_PENDING).await);
	})
	.await;
}

/// A machine whose archives are no longer current has its open findings
/// cleared.
// spec: BKJ#detection
#[tokio::test(flavor = "multi_thread")]
async fn findings_clear_when_the_archive_is_no_longer_reported() {
	TestDb::run(|mut conn, _url| async move {
		let group = insert_group(&mut conn).await;
		let machine = insert_machine(&mut conn, group).await;
		let now = now();
		let behind = cluster(
			ArchiveState::Archiving,
			"000000010000000000000006",
			Some("000000010000000000000002"),
		);
		observe(
			&mut conn,
			machine,
			group,
			behind.clone(),
			hours_ago(now, 13),
		)
		.await;
		observe(&mut conn, machine, group, behind, now).await;
		wal_detection::sweep(&mut conn).await.unwrap();
		assert_raised(issue(&mut conn, machine, refs::WAL_STALLED).await);

		WalArchive::observe(&mut conn, machine, group, &[], now)
			.await
			.unwrap();
		wal_detection::sweep(&mut conn).await.unwrap();
		assert_cleared(issue(&mut conn, machine, refs::WAL_STALLED).await);
	})
	.await;
}

/// An archive's base backups are its machine's retained snapshots of its base
/// type whose tags name its cluster, even where another machine in the group
/// runs a cluster with the same system identifier.
// spec: BKJ#inspection
#[tokio::test(flavor = "multi_thread")]
async fn base_backups_are_the_snapshots_tagged_for_the_cluster() {
	TestDb::run(|mut conn, _url| async move {
		let group = insert_group(&mut conn).await;
		let machine = insert_machine(&mut conn, group).await;
		let other = insert_machine(&mut conn, group).await;
		for m in [machine, other] {
			observe(
				&mut conn,
				m,
				group,
				cluster(ArchiveState::Archiving, "000000010000000000000003", None),
				now(),
			)
			.await;
		}
		let ours = archive(&mut conn, machine).await;
		let theirs = archive(&mut conn, other).await;

		for (source, owner, ty) in [
			("canopy@m:tamanu-postgres", machine, "tamanu-postgres"),
			("canopy@m:tamanu-files", machine, "tamanu-files"),
			("canopy@o:tamanu-postgres", other, "tamanu-postgres"),
		] {
			sql_query(
				"INSERT INTO backup_repo_snapshots (group_id, source, machine_id, type) \
				 VALUES ($1, $2, $3, $4)",
			)
			.bind::<sql_types::Uuid, _>(group)
			.bind::<sql_types::Text, _>(source)
			.bind::<sql_types::Uuid, _>(owner)
			.bind::<sql_types::Text, _>(ty)
			.execute(&mut conn)
			.await
			.unwrap();
		}
		let start = |sysid: &str, position| {
			Some(ReplayStart {
				system_identifier: sysid.into(),
				timeline: 1,
				position: WalPosition(position),
				size: SegmentSize::DEFAULT,
			})
		};
		let snapshot = |id: &str, source: &str, replay_start| database::NewObservedSnapshot {
			snapshot_id: id.into(),
			source: source.into(),
			snapshot_at: Some(hours_ago(now(), 1)),
			replay_start,
		};
		database::BackupRepoObservedSnapshot::replace_for_group(
			&mut conn,
			group,
			&[
				snapshot("ours", "canopy@m:tamanu-postgres", start(SYSID, 0x3000028)),
				snapshot("untagged", "canopy@m:tamanu-postgres", None),
				snapshot(
					"another-cluster",
					"canopy@m:tamanu-postgres",
					start("7409999999999999999", 0x3000028),
				),
				snapshot(
					"another-type",
					"canopy@m:tamanu-files",
					start(SYSID, 0x3000028),
				),
				snapshot(
					"another-machine",
					"canopy@o:tamanu-postgres",
					start(SYSID, 0x5000028),
				),
			],
		)
		.await
		.unwrap();

		let bases = base_backups(&mut conn, group).await.unwrap();
		assert_eq!(bases.len(), 2, "one entry per archive with a base backup");
		let positions = |id| {
			bases[&id]
				.iter()
				.map(|b| (b.start.position, b.size))
				.collect::<Vec<_>>()
		};
		assert_eq!(
			positions(ours.id),
			[(WalPosition(0x3000028), SegmentSize::DEFAULT)]
		);
		assert_eq!(
			positions(theirs.id),
			[(WalPosition(0x5000028), SegmentSize::DEFAULT)]
		);
	})
	.await;
}
