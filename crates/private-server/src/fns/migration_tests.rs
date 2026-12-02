use axum::Json;
use axum::extract::State;
use canopy_utoipa_axum::{router::OpenApiRouter, routes};
use commons_errors::{AppError, ProblemDetailsSchema, Result};
use commons_servers::tailscale_auth::{TailscaleAdmin, TailscaleUser};
use commons_types::server::rank::ServerRank;
use database::migration_tests::{GroupVerdict, MigrationTestRequest};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::state::AppState;

pub fn routes() -> OpenApiRouter<AppState> {
	OpenApiRouter::new()
		.routes(routes!(read_only, silent, needs(RestoreReplicas: Read): for_group))
		.routes(routes!(write, silent, needs(RestoreReplicas: Write): request))
}

/// Request body for asking for an environment's data to be migration-tested.
#[derive(Deserialize, ToSchema)]
pub struct RequestMigrationTestArgs {
	/// The group the environment belongs to.
	pub group_id: Uuid,
	/// The environment's rank.
	pub rank: ServerRank,
}

/// Ask for an environment's data to be tested against its open plan's version.
///
/// Every machine in the environment that a testing declaration restores, and
/// whose application the plan applies to, is tested once against its latest
/// snapshot, including one already tested against that snapshot. This is the
/// only thing that dispatches a declaration migrating on request.
// spec: RST#dispatching-a-migration-test
#[utoipa::path(
	post,
	path = "/request",
	operation_id = "migration_tests_request",
	tag = "migration_tests",
	security(("tailscale-admin" = [])),
	request_body = RequestMigrationTestArgs,
	responses(
		(status = 200, description = "How many machines were asked for."),
		(status = 400, body = ProblemDetailsSchema),
		(status = 401, body = ProblemDetailsSchema),
		(status = 403, body = ProblemDetailsSchema),
	),
)]
pub async fn request(
	State(state): State<AppState>,
	admin: TailscaleAdmin,
	Json(args): Json<RequestMigrationTestArgs>,
) -> Result<Json<usize>> {
	let mut conn = state.db.get().await?;
	let TailscaleAdmin(TailscaleUser { login, .. }) = admin;
	// A declaration that builds reporting schemas migrates without testing the
	// plan, so an ask with nothing else covering the environment would wait for
	// good.
	let declared = database::restore::migrating_environments(&mut conn, args.group_id).await?;
	if declared.testing(args.rank).is_none() {
		return Err(AppError::BadRequest(
			"nothing declared tests this environment's plan".into(),
		));
	}
	let made = MigrationTestRequest::request_environment(
		&mut conn,
		args.group_id,
		args.rank,
		&declared,
		Some(&login),
	)
	.await?;
	if made.is_empty() {
		return Err(AppError::BadRequest(
			"that environment has no open plan, or nothing the plan's migrations apply to that a testing declaration restores".into(),
		));
	}
	Ok(Json(made.len()))
}

/// Request body for reading a group's migration-test verdicts.
#[derive(Deserialize, ToSchema)]
pub struct ForGroupArgs {
	/// The group to report on.
	pub group_id: Uuid,
}

/// Where one of a group's applications stands against the version it would take
/// next, and whether anything will test it.
#[derive(Serialize, ToSchema)]
pub struct ServerVerdict {
	/// Where it stands.
	#[serde(flatten)]
	pub verdict: GroupVerdict,
	/// Whether a declaration that tests the plan restores its machine. One
	/// nothing tests stays at not tested for good.
	pub set_up: bool,
	/// The ask for its environment to be tested that this application's machine
	/// has yet to answer, where there is one.
	// spec: RST#dispatching-a-migration-test
	pub test_request: Option<crate::fns::upgrade_plans::TestRequest>,
}

/// Where each of a group's applications stands against the version it would take
/// next.
///
/// One entry per server that has a candidate version, which is the version its
/// group's open plan names. A group with no plan, and a server running another
/// product, have nothing to be tested against and are absent.
// spec: RST#verdicts
#[utoipa::path(
	post,
	path = "/for_group",
	operation_id = "migration_tests_for_group",
	tag = "migration_tests",
	security(("tailscale-admin" = [])),
	request_body = ForGroupArgs,
	responses(
		(status = 200, description = "Verdicts, one per server with a candidate.", body = Vec<ServerVerdict>),
		(status = 401, body = ProblemDetailsSchema),
		(status = 403, body = ProblemDetailsSchema),
	),
)]
pub async fn for_group(
	State(state): State<AppState>,
	_admin: TailscaleAdmin,
	Json(args): Json<ForGroupArgs>,
) -> Result<Json<Vec<ServerVerdict>>> {
	let mut conn = state.db.get().await?;
	let applications =
		database::applications::Application::list_live_in_group(&mut conn, args.group_id).await?;
	let declared = database::restore::migrating_environments(&mut conn, args.group_id).await?;
	let verdicts = database::migration_tests::verdicts(&mut conn, applications.clone()).await?;
	let plans =
		database::upgrade_plans::UpgradePlan::open_for_group(&mut conn, args.group_id).await?;
	let plan_ids: Vec<Uuid> = plans.iter().map(|plan| plan.id).collect();
	let requests = MigrationTestRequest::pending_for_plans(&mut conn, &plan_ids).await?;

	let out = verdicts
		.into_iter()
		.map(|verdict| {
			let tested = applications
				.iter()
				.find(|application| application.id == verdict.server_id)
				.filter(|application| {
					application
						.machine_id
						.is_some_and(|machine_id| declared.tests_machine(machine_id))
				});
			let test_request = tested
				.and_then(|application| {
					let plan = plans
						.iter()
						.find(|plan| Some(plan.rank) == application.rank)?;
					requests.iter().find(|request| {
						Some(request.machine_id) == application.machine_id
							&& request.plan_id == plan.id
					})
				})
				.map(|request| crate::fns::upgrade_plans::TestRequest {
					requested_at: request.requested_at,
					requested_by: request.requested_by.clone(),
				});
			ServerVerdict {
				verdict,
				set_up: tested.is_some(),
				test_request,
			}
		})
		.collect();
	Ok(Json(out))
}

/// Whether a restore attempt is under way for a group, for showing beside a
/// verdict.
///
/// Group-level, because credentials are issued per `(group, type)`: RST scopes
/// them that way since one repo holds all of a group's snapshots, so this is the
/// finest granularity the signal honestly has.
// spec: RST#verdicts
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AttemptState {
	/// Credentials were issued and have not expired with no report yet.
	InFlight,
	/// Credentials expired with no report: it ran and never said how it went.
	EndedWithoutReport,
}

/// The state of the newest unreported restore attempt for `group_id`, if any.
///
/// A restore takes hours, so without this a group mid-test reads as untested for
/// the whole window and a consumer that has stopped looks the same as one that
/// never started.
// spec: RST#verdicts
pub async fn attempt_state(
	conn: &mut database::diesel_async::AsyncPgConnection,
	group_id: Uuid,
	now: jiff::Timestamp,
) -> Result<Option<AttemptState>> {
	use database::backups::BackupCredentialIssuance;

	let reports =
		database::restore::BackupRestoreCheck::list_recent_for_group(conn, group_id, 50).await?;
	// Member-box devices restore for their own purposes (clone refreshes,
	// manual restores) and never report; only consumer issuances speak for the
	// pipeline. Same filter as the restore-activity view. An identity belongs to
	// a box, so the members are the group's machines.
	let member_devices: Vec<Uuid> = database::machines::Machine::list_for_group(conn, group_id)
		.await?
		.into_iter()
		.filter_map(|m| m.device_id)
		.collect();
	let since =
		crate::run_pairing::issuance_since(now, reports.iter().map(|c| c.reported_at).min());
	let issuances: Vec<_> =
		BackupCredentialIssuance::list_for_group_since(conn, group_id, since, 200)
			.await?
			.into_iter()
			.filter(|i| {
				i.purpose == commons_types::backup::IssuancePurpose::Restore
					&& !member_devices.contains(&i.device_id)
			})
			.collect();

	let report_refs: Vec<crate::run_pairing::ReportRef> = reports
		.iter()
		.map(|c| crate::run_pairing::ReportRef {
			run_id: c.run_id,
			key: crate::run_pairing::run_key(
				c.consumer_device_id,
				&c.r#type,
				commons_types::backup::BackupPurpose::Restore,
			),
			reported_at: c.reported_at,
		})
		.collect();

	Ok(state_from_issuances(issuances, &report_refs, now))
}

/// The state of the newest unreported attempt among `issuances`, given the
/// reports that have arrived.
///
/// A chain whose first issuance predates the newest report *on its own pipeline*
/// is history: that pipeline has reported since, so the chain says nothing about
/// where it is now, however long its credentials were re-minted for. A group's
/// other replicas report on their own schedules, and a multi-hour test would
/// otherwise disappear the moment one of them did.
fn state_from_issuances(
	issuances: Vec<database::backups::BackupCredentialIssuance>,
	report_refs: &[crate::run_pairing::ReportRef],
	now: jiff::Timestamp,
) -> Option<AttemptState> {
	let (_starts, attempts) = crate::run_pairing::pair_issuances(issuances, report_refs);

	let newest_report = |attempt: &crate::run_pairing::Attempt| {
		let key = crate::run_pairing::run_key(
			attempt.first.device_id,
			&attempt.first.r#type,
			attempt.purpose,
		);
		report_refs
			.iter()
			.filter(|r| r.key == key)
			.map(|r| r.reported_at)
			.max()
	};
	let attempts: Vec<_> = attempts
		.into_iter()
		.filter(|a| newest_report(a).is_none_or(|newest| a.first.issued_at > newest))
		.collect();

	// An in-flight attempt is the more useful of the two to report, since it
	// says the pipeline is working right now.
	let in_flight = attempts
		.iter()
		.any(|a| matches!(a.status(now), crate::run_pairing::RunStatus::InProgress));
	if in_flight {
		return Some(AttemptState::InFlight);
	}
	if attempts.is_empty() {
		return None;
	}
	Some(AttemptState::EndedWithoutReport)
}

#[cfg(test)]
mod tests {
	use commons_types::backup::{BackupPurpose, BackupType};
	use database::backups::BackupCredentialIssuance;
	use jiff::Timestamp;
	use uuid::Uuid;

	use super::*;

	fn ts(secs: i64) -> Timestamp {
		Timestamp::from_second(secs).unwrap()
	}

	fn issuance(id: i64, issued: i64, expires: i64) -> BackupCredentialIssuance {
		BackupCredentialIssuance {
			id,
			device_id: Uuid::from_u128(1),
			group_id: Uuid::from_u128(2),
			r#type: BackupType::TamanuPostgres,
			issued_at: ts(issued),
			expires_at: ts(expires),
			purpose: commons_types::backup::IssuancePurpose::Restore,
			sts_assumed_role: String::new(),
			sts_request_id: None,
			access_key_id: None,
			bucket: String::new(),
			prefix: String::new(),
			// Correlated, and to a different run than any report here: the chain
			// is what a run that never reported leaves behind.
			run_id: Some(Uuid::from_u128(7)),
		}
	}

	/// A report from the same pipeline the issuances belong to.
	fn report(reported: i64) -> crate::run_pairing::ReportRef {
		report_from(1, reported)
	}

	/// A report from another replica in the same group.
	fn other_report(reported: i64) -> crate::run_pairing::ReportRef {
		report_from(3, reported)
	}

	fn report_from(device: u128, reported: i64) -> crate::run_pairing::ReportRef {
		crate::run_pairing::ReportRef {
			run_id: Some(Uuid::from_u128(9)),
			key: crate::run_pairing::run_key(
				Uuid::from_u128(device),
				&BackupType::TamanuPostgres,
				BackupPurpose::Restore,
			),
			reported_at: ts(reported),
		}
	}

	#[test]
	fn chain_started_before_the_newest_report_is_history() {
		// Re-minting keeps pushing the chain's expiry past the report that landed.
		let issuances = vec![
			issuance(1, 1_000, 4_600),
			issuance(2, 1_030, 4_630),
			issuance(3, 1_060, 4_660),
		];
		assert_eq!(
			state_from_issuances(issuances, &[report(2_000)], ts(3_000)),
			None
		);
	}

	#[test]
	fn chain_started_after_the_newest_report_and_still_valid_is_in_flight() {
		let issuances = vec![issuance(1, 2_500, 6_100)];
		assert_eq!(
			state_from_issuances(issuances, &[report(2_000)], ts(3_000)),
			Some(AttemptState::InFlight)
		);
	}

	#[test]
	fn another_replicas_report_does_not_bury_a_run_still_going() {
		// A migration test takes hours; the group's other replicas report on
		// their own schedules throughout.
		let issuances = vec![issuance(1, 1_000, 6_000)];
		assert_eq!(
			state_from_issuances(issuances, &[other_report(2_000)], ts(3_000)),
			Some(AttemptState::InFlight)
		);
	}

	#[test]
	fn chain_started_after_the_newest_report_and_expired_ended_without_report() {
		let issuances = vec![issuance(1, 2_500, 2_900)];
		assert_eq!(
			state_from_issuances(issuances, &[report(2_000)], ts(3_000)),
			Some(AttemptState::EndedWithoutReport)
		);
	}
}
