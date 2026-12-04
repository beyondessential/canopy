//! Completion logic: write the ground truth from a kopia op's typed outcome.
//!
//! The `backups` Deployment runs kopia in-process ([`super::kopia`]) and calls
//! these fns inline with the typed outcomes — closing the maintenance run /
//! upserting the repo inventory + stats / advancing the init status — and
//! raising or recovering the corruption alert off `verify_ok`. The inputs are
//! the typed kopia outcomes plus the group/run identifiers.

use std::str::FromStr;

use commons_types::{backup::BackupType, status::CheckResult};
use database::{BackupConfigStatus, BackupMaintenanceRun, RunOutcome, ServerGroupBackupConfig};
use diesel_async::AsyncPgConnection;
use jiff::Timestamp;
use uuid::Uuid;

use super::kopia::{InspectOutcome, MaintOutcome};

/// Close a maintenance run with its outcome. On kopia success, pass the
/// [`MaintOutcome`] (bytes); on failure, pass `None` + the error message.
pub(crate) async fn complete_maint(
	db: &mut AsyncPgConnection,
	run_id: i64,
	outcome: Option<&MaintOutcome>,
	error: Option<String>,
) -> Result<(), String> {
	let (run_outcome, error, bytes_reclaimed) = match outcome {
		Some(o) => (RunOutcome::Success, None, o.bytes_reclaimed),
		None => (RunOutcome::Failure, error, None),
	};
	BackupMaintenanceRun::finish(db, run_id, run_outcome, error, bytes_reclaimed)
		.await
		.map_err(|e| e.to_string())
}

/// Advance a group's backup config after its init op finishes. On success the
/// repo goes straight to `ready` (Canopy owns + rotates the passphrase — there
/// is no operator escrow step for either mode). On failure we surface the error
/// and leave the row in `provisioning`.
pub(crate) async fn complete_init(
	db: &mut AsyncPgConnection,
	group_id: Uuid,
	ok: bool,
	error: Option<&str>,
) -> Result<(), String> {
	if ok {
		ServerGroupBackupConfig::set_status(db, group_id, BackupConfigStatus::Ready)
			.await
			.map_err(|e| e.to_string())?;
	} else {
		let msg = error.unwrap_or("init failed (no error reported)");
		ServerGroupBackupConfig::set_last_init_error(db, group_id, msg)
			.await
			.map_err(|e| e.to_string())?;
	}
	Ok(())
}

/// The CORRUPTION check observation (result, single-line title) implied
/// by an inspect result's `verify_ok`. `verify_ok:false` → an observed
/// failure; `verify_ok:true` → a recovery. Pure so the outcome→decision
/// mapping is unit-testable.
pub(crate) fn corruption_decision(verify_ok: bool) -> (CheckResult, Option<&'static str>) {
	if verify_ok {
		(CheckResult::Passed, None)
	} else {
		(CheckResult::Failed, Some("backup repository verify failed"))
	}
}

/// Write the ground truth from a successful inspect: upsert each source's
/// inventory row + the repo stats, then raise/recover the corruption alert off
/// `verify_ok`.
pub(crate) async fn complete_inspect(
	db: &mut AsyncPgConnection,
	group_id: Uuid,
	outcome: &InspectOutcome,
) -> Result<(), String> {
	for e in &outcome.sources {
		let server_id = e.server_id.as_deref().and_then(|s| Uuid::parse_str(s).ok());
		let type_opt = e.type_.as_deref().map(BackupType::from);
		let latest = e
			.latest_snapshot_at
			.as_deref()
			.and_then(|s| Timestamp::from_str(s).ok());
		database::backups::BackupRepoSnapshot::upsert(
			db,
			group_id,
			&e.source,
			server_id,
			type_opt.as_ref(),
			latest,
		)
		.await
		.map_err(|err| err.to_string())?;
	}

	// The itemised set behind those per-source summaries: which snapshots the
	// repo actually holds, by the ids devices report. Reconciliation looks a
	// reported snapshot up in here instead of inferring its fate from
	// timestamps.
	let observed: Vec<database::NewObservedSnapshot> = outcome
		.snapshots
		.iter()
		.map(|s| database::NewObservedSnapshot {
			snapshot_id: s.id.clone(),
			source: s.source.clone(),
			snapshot_at: s
				.snapshot_at
				.as_deref()
				.and_then(|t| Timestamp::from_str(t).ok()),
			replay_start: s.replay_start.clone(),
		})
		.collect();
	database::BackupRepoObservedSnapshot::replace_for_group(db, group_id, &observed)
		.await
		.map_err(|err| err.to_string())?;

	database::backups::BackupRepoStats::upsert_repo_fields(
		db,
		group_id,
		Some(outcome.snapshot_count),
		Some(outcome.source_count),
		Some(outcome.logical_bytes),
		outcome.physical_bytes,
	)
	.await
	.map_err(|err| err.to_string())?;

	// Fill each device run's snapshot size from the repo (write-once, matched by
	// snapshot id). The size-discrepancy check reads it back off `backup_runs`.
	let sizes: Vec<(String, i64)> = outcome
		.snapshots
		.iter()
		.map(|s| (s.id.clone(), s.logical_bytes))
		.collect();
	database::backups::BackupRun::backfill_snapshot_logical_bytes(db, group_id, &sizes)
		.await
		.map_err(|err| err.to_string())?;

	let (observed, title) = corruption_decision(outcome.verify_ok);
	database::issues::file_check(
		db,
		database::issues::CheckFiling {
			source: database::statuses::CANOPY_SOURCE,
			scope: database::issues::Scope::Group(group_id),
			device_id: None,
			check: database::backup::refs::CORRUPTION,
			observed,
			title,
			message: "kopia snapshot verify",
			detail: None,
			default_ceiling: CheckResult::Failed,
			default_escalates: true,
			documentation: Some(database::backup::refs::CORRUPTION_DOC),
		},
	)
	.await
	.map_err(|err| err.to_string())?;
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn corruption_decision_maps_verify_ok() {
		assert_eq!(
			corruption_decision(false),
			(CheckResult::Failed, Some("backup repository verify failed"),)
		);
		assert_eq!(corruption_decision(true), (CheckResult::Passed, None));
	}

	mod db {
		use super::super::*;
		use crate::backup::kopia::{InspectOutcome, MaintOutcome, SourceEntry};
		use commons_tests::db::TestDb;
		use commons_types::backup::{BackupPlacement, BackupRepoMode, MaintenanceKind};
		use database::diesel_async::AsyncPgConnection;
		use diesel::{sql_query, sql_types};
		use diesel_async::RunQueryDsl;

		async fn insert_group(conn: &mut AsyncPgConnection, name: &str) -> Uuid {
			#[derive(diesel::QueryableByName)]
			struct RowId {
				#[diesel(sql_type = sql_types::Uuid)]
				id: Uuid,
			}
			sql_query("INSERT INTO server_groups (name) VALUES ($1) RETURNING id")
				.bind::<sql_types::Text, _>(name)
				.get_result::<RowId>(conn)
				.await
				.expect("insert group")
				.id
		}

		async fn insert_config(conn: &mut AsyncPgConnection, group_id: Uuid) {
			ServerGroupBackupConfig::insert(
				conn,
				database::backups::NewServerGroupBackupConfig {
					group_id,
					bucket: "b".into(),
					prefix: String::new(),
					target_role_arn: "arn".into(),
					maintenance_role_arn: "maint-arn".into(),
					region: None,
					repo_password_ref: "s".into(),
					status: BackupConfigStatus::Provisioning,
					mode: BackupRepoMode::FromBirth,
					placement: BackupPlacement::External,
				},
			)
			.await
			.expect("insert config");
		}

		#[tokio::test(flavor = "multi_thread")]
		async fn init_success_advances_status() {
			TestDb::run(|mut conn, _url| async move {
				let group_id = insert_group(&mut conn, "g").await;
				insert_config(&mut conn, group_id).await;

				complete_init(&mut conn, group_id, true, None)
					.await
					.expect("complete_init ok");

				// init success → ready (no escrow step).
				let config = ServerGroupBackupConfig::get_required(&mut conn, group_id)
					.await
					.unwrap();
				assert_eq!(config.status, BackupConfigStatus::Ready);
				assert!(config.last_init_error.is_none());
			})
			.await;
		}

		#[tokio::test(flavor = "multi_thread")]
		async fn init_failure_records_error() {
			TestDb::run(|mut conn, _url| async move {
				let group_id = insert_group(&mut conn, "g").await;
				insert_config(&mut conn, group_id).await;

				complete_init(&mut conn, group_id, false, Some("boom"))
					.await
					.expect("complete_init err path ok");

				let config = ServerGroupBackupConfig::get_required(&mut conn, group_id)
					.await
					.unwrap();
				assert_eq!(config.status, BackupConfigStatus::Provisioning);
				assert_eq!(config.last_init_error.as_deref(), Some("boom"));
			})
			.await;
		}

		#[tokio::test(flavor = "multi_thread")]
		async fn maint_finish_records_outcome_and_bytes() {
			TestDb::run(|mut conn, _url| async move {
				let group_id = insert_group(&mut conn, "g").await;
				let run_id =
					BackupMaintenanceRun::start(&mut conn, group_id, MaintenanceKind::Quick)
						.await
						.expect("start run");
				assert!(
					BackupMaintenanceRun::is_open(&mut conn, run_id)
						.await
						.unwrap()
				);

				let outcome = MaintOutcome {
					bytes_reclaimed: Some(4096),
				};
				complete_maint(&mut conn, run_id, Some(&outcome), None)
					.await
					.expect("complete_maint ok");

				let runs = BackupMaintenanceRun::list_for_group(&mut conn, group_id, 10)
					.await
					.unwrap();
				let run = runs.iter().find(|r| r.id == run_id).unwrap();
				assert_eq!(run.outcome, Some(RunOutcome::Success));
				assert_eq!(run.bytes_reclaimed, Some(4096));
				assert!(
					!BackupMaintenanceRun::is_open(&mut conn, run_id)
						.await
						.unwrap()
				);
			})
			.await;
		}

		#[tokio::test(flavor = "multi_thread")]
		async fn maint_failure_records_failure() {
			TestDb::run(|mut conn, _url| async move {
				let group_id = insert_group(&mut conn, "g").await;
				let run_id =
					BackupMaintenanceRun::start(&mut conn, group_id, MaintenanceKind::Quick)
						.await
						.expect("start run");

				complete_maint(&mut conn, run_id, None, Some("kopia exploded".into()))
					.await
					.expect("complete_maint failure path ok");

				let runs = BackupMaintenanceRun::list_for_group(&mut conn, group_id, 10)
					.await
					.unwrap();
				let run = runs.iter().find(|r| r.id == run_id).unwrap();
				assert_eq!(run.outcome, Some(RunOutcome::Failure));
				assert!(run.bytes_reclaimed.is_none());
			})
			.await;
		}

		#[tokio::test(flavor = "multi_thread")]
		async fn inspect_verify_failure_files_critical_corruption() {
			TestDb::run(|mut conn, _url| async move {
				let group_id = insert_group(&mut conn, "g").await;

				let outcome = InspectOutcome {
					verify_ok: false,
					snapshot_count: 1,
					source_count: 1,
					logical_bytes: 0,
					physical_bytes: None,
					sources: vec![SourceEntry {
						source: "canopy@srv:tamanu-postgres".into(),
						server_id: None,
						type_: Some("tamanu-postgres".into()),
						latest_snapshot_at: None,
					}],
					snapshots: vec![],
				};
				complete_inspect(&mut conn, group_id, &outcome)
					.await
					.expect("complete_inspect ok");

				#[derive(diesel::QueryableByName)]
				struct CorruptionRow {
					#[diesel(sql_type = sql_types::Nullable<sql_types::Text>)]
					effective_result: Option<String>,
					#[diesel(sql_type = sql_types::Bool)]
					escalates: bool,
					#[diesel(sql_type = sql_types::Bool)]
					active: bool,
				}
				let rows: Vec<CorruptionRow> = sql_query(
					"SELECT effective_result, escalates, active FROM issues \
					 WHERE server_group_id = $1 AND \"ref\" = $2",
				)
				.bind::<sql_types::Uuid, _>(group_id)
				.bind::<sql_types::Text, _>(database::backup::refs::CORRUPTION)
				.get_results(&mut conn)
				.await
				.expect("query corruption issues");
				assert_eq!(rows.len(), 1, "exactly one corruption issue");
				assert_eq!(rows[0].effective_result.as_deref(), Some("failed"));
				assert!(rows[0].escalates);
				assert!(rows[0].active, "corruption issue is active");
			})
			.await;
		}

		fn inspect_outcome(snapshots: Vec<crate::backup::kopia::SnapshotEntry>) -> InspectOutcome {
			InspectOutcome {
				verify_ok: true,
				snapshot_count: snapshots.len() as i32,
				source_count: 1,
				logical_bytes: 0,
				physical_bytes: None,
				sources: vec![],
				snapshots,
			}
		}

		fn snapshot(id: &str, at: &str, size: i64) -> crate::backup::kopia::SnapshotEntry {
			crate::backup::kopia::SnapshotEntry {
				id: id.into(),
				source: "canopy@srv:tamanu-postgres".into(),
				snapshot_at: Some(at.into()),
				logical_bytes: size,
				replay_start: None,
			}
		}

		/// The observed-snapshot set is the repo as it stands: an inspection
		/// records what it found and drops what it no longer finds, so a
		/// snapshot retention has expired stops being matchable.
		#[tokio::test(flavor = "multi_thread")]
		async fn inspect_records_observed_snapshots_and_drops_departed_ones() {
			TestDb::run(|mut conn, _url| async move {
				let group_id = insert_group(&mut conn, "g").await;

				complete_inspect(
					&mut conn,
					group_id,
					&inspect_outcome(vec![
						snapshot("k1", "2026-06-18T12:00:00Z", 10),
						snapshot("k2", "2026-06-18T13:00:00Z", 20),
					]),
				)
				.await
				.expect("first inspect");

				let (ids, observed_at) =
					database::BackupRepoObservedSnapshot::observed_ids_for_group(
						&mut conn, group_id,
					)
					.await
					.expect("read observed ids");
				assert_eq!(ids.len(), 2);
				assert!(ids.contains("k1") && ids.contains("k2"));
				assert!(observed_at.is_some(), "the observation is stamped");

				// k1 has since been expired by retention; k3 is new.
				complete_inspect(
					&mut conn,
					group_id,
					&inspect_outcome(vec![
						snapshot("k2", "2026-06-18T13:00:00Z", 20),
						snapshot("k3", "2026-06-19T13:00:00Z", 30),
					]),
				)
				.await
				.expect("second inspect");

				let (ids, _) = database::BackupRepoObservedSnapshot::observed_ids_for_group(
					&mut conn, group_id,
				)
				.await
				.expect("read observed ids again");
				assert_eq!(ids.len(), 2);
				assert!(
					!ids.contains("k1"),
					"a snapshot the repo no longer holds is not still recorded",
				);
				assert!(ids.contains("k2") && ids.contains("k3"));
			})
			.await;
		}
	}
}
