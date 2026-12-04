//! `find_groups` / `get_group` tools.

use std::collections::HashMap;

use commons_types::{
	Uuid,
	backup::{BackupConfigStatus, BackupPlacement, BackupRepoMode},
	server::rank::ServerRank,
	version::VersionStr,
};
use database::{
	access::catalogue::Noun,
	backup::schedules::MachineBackupSchedule,
	backups::{
		BackupMaintenanceRun, BackupRepoSnapshot, BackupRepoStats, BackupRun,
		ServerGroupBackupConfig, ServerGroupBackupSchedule,
	},
	reported_detail::ReportedDetail,
	server_groups::{GroupMatch, NamedProjectDetails, ServerGroup},
	statuses::Status,
	tailscale_users::TailscaleUser,
};
use jiff::Timestamp;
use rmcp::{
	handler::server::{tool::Extension, wrapper::Parameters},
	model::{CallToolResult, ErrorData as McpError},
	tool, tool_router,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{
	CanopyMcp,
	applications::{Retained, ServerSummary, summarize},
	caller::require_read,
	util::{mcp_err, not_found, ok_json, parse_uuid},
};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct FindGroupsArgs {
	/// Free-text term matched against the group's name or id, or its project
	/// details (project, PM in charge, contact on the ground). Omit to list
	/// all.
	pub query: Option<String>,
	/// Max groups to return (default 200, at most 200).
	pub limit: Option<i64>,
}

/// How many groups a search returns where the caller sets no limit.
const DEFAULT_GROUP_LIMIT: i64 = 200;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GroupIdArgs {
	/// The group's id.
	pub group_id: String,
}

#[derive(Serialize)]
struct GroupList {
	total_matched: usize,
	returned: usize,
	/// True when `limit` cut the result short.
	truncated: bool,
	groups: Vec<GroupSummary>,
}

#[derive(Serialize)]
struct GroupSummary {
	id: Uuid,
	name: String,
	member_count: i64,
	effective_version: Option<VersionStr>,
	highest_rank: Option<ServerRank>,
	backup_config: Option<BackupConfigStatus>,
	last_backup_at: Option<Timestamp>,
}

#[derive(Serialize)]
struct BackupConfigOut {
	status: BackupConfigStatus,
	bucket: String,
	prefix: String,
	region: Option<String>,
	mode: BackupRepoMode,
	placement: BackupPlacement,
	last_init_error: Option<String>,
	created_at: Timestamp,
	updated_at: Timestamp,
}

#[derive(Serialize)]
struct GroupBackups {
	config: Option<BackupConfigOut>,
	/// The group's per-type overrides of the fleet-wide default schedule and
	/// retention. A row whose `has_schedule` is false overrides retention only.
	schedules: Vec<ServerGroupBackupSchedule>,
	/// The schedule overrides of the group's machines, which replace the
	/// group's and the fleet default's for those machines.
	machine_schedules: Vec<MachineBackupSchedule>,
	repo_stats: Option<BackupRepoStats>,
	recent_runs: Vec<BackupRun>,
	maintenance_runs: Vec<BackupMaintenanceRun>,
	repo_snapshots: Vec<BackupRepoSnapshot>,
	last_inspected_at: Option<Timestamp>,
}

#[derive(Serialize)]
struct GroupDetail {
	id: Uuid,
	name: String,
	notes: String,
	/// The revision the notes are at, to state when replacing them with
	/// `replace_notes`.
	notes_revision: i64,
	tags: commons_types::server::TagMap,
	/// The project the group serves, its PM in charge (with the display name
	/// Canopy knows for them, where it knows one) and its contact on the
	/// ground.
	project_details: NamedProjectDetails,
	effective_version: Option<VersionStr>,
	created_at: Timestamp,
	updated_at: Timestamp,
	members: Vec<ServerSummary>,
	backups: GroupBackups,
}

#[tool_router(router = groups_router, vis = "pub(crate)")]
impl CanopyMcp {
	#[tool(
		// Every tool reads; none changes anything (see the SAFE spec).
		annotations(read_only_hint = true),
		description = "Find server groups by name, id, or project details (project, PM in charge, \
		               contact on the ground), with live member count, effective version, \
		               highest member rank, backup config state, and last-backup time. Returns \
		               a bounded list and says when it was truncated."
	)]
	async fn find_groups(
		&self,
		parts: Extension<http::request::Parts>,
		Parameters(args): Parameters<FindGroupsArgs>,
	) -> Result<CallToolResult, McpError> {
		require_read(parts, &[Noun::Groups, Noun::Backups])?;
		let mut conn = self.conn().await?;
		// The list is held to the limit in the database, and one more than it
		// is read so even a limit of none carries the count. An empty term
		// matches every group.
		let term = args.query.as_deref().unwrap_or_default();
		let limit = args
			.limit
			.unwrap_or(DEFAULT_GROUP_LIMIT)
			.clamp(0, DEFAULT_GROUP_LIMIT);
		let found = ServerGroup::search(
			&mut conn,
			term,
			GroupMatch::NameOrProjectDetails,
			Some(limit + 1),
		)
		.await
		.map_err(mcp_err)?;
		let total_matched = found.matched as usize;
		let mut groups = found.groups;
		let truncated = total_matched > limit as usize;
		groups.truncate(limit as usize);
		let ids: Vec<Uuid> = groups.iter().map(|g| g.id).collect();
		let counts = ServerGroup::live_server_counts(&mut conn)
			.await
			.map_err(mcp_err)?;
		let ranks = ServerGroup::highest_member_ranks(&mut conn, &ids)
			.await
			.map_err(mcp_err)?;
		let configs = ServerGroupBackupConfig::list(&mut conn)
			.await
			.map_err(mcp_err)?;
		let cfg_status: HashMap<Uuid, BackupConfigStatus> =
			configs.iter().map(|c| (c.group_id, c.status)).collect();

		let last_backups = BackupRun::latest_backup_at_for_groups(&mut conn, &ids)
			.await
			.map_err(mcp_err)?;

		let mut out = Vec::with_capacity(groups.len());
		for g in &groups {
			let last_backup_at = last_backups.get(&g.id).copied();
			out.push(GroupSummary {
				id: g.id,
				name: g.name.clone(),
				member_count: counts.get(&g.id).copied().unwrap_or(0),
				effective_version: g.effective_version.clone(),
				highest_rank: ranks.get(&g.id).cloned(),
				backup_config: cfg_status.get(&g.id).copied(),
				last_backup_at,
			});
		}
		ok_json(&GroupList {
			total_matched,
			returned: out.len(),
			truncated,
			groups: out,
		})
	}

	#[tool(
		// Every tool reads; none changes anything (see the SAFE spec).
		annotations(read_only_hint = true),
		description = "Full detail for one group: project details (project, PM in charge, contact \
		               on the ground), members (with version/health), backup config, schedules, \
		               repo stats, and recent backup/maintenance activity."
	)]
	async fn get_group(
		&self,
		parts: Extension<http::request::Parts>,
		Parameters(args): Parameters<GroupIdArgs>,
	) -> Result<CallToolResult, McpError> {
		require_read(parts, &[Noun::Groups, Noun::Backups])?;
		let mut conn = self.conn().await?;
		let id = parse_uuid(&args.group_id, "group_id")?;
		let Ok(group) = ServerGroup::get_by_id(&mut conn, id).await else {
			return Ok(not_found(format!("no group with id {id}")));
		};

		let members = group.list_servers(&mut conn).await.map_err(mcp_err)?;
		let mids: Vec<Uuid> = members.iter().map(|s| s.id).collect();
		let statuses = Status::latest_for_servers(&mut conn, &mids)
			.await
			.map_err(mcp_err)?;
		let st_by: HashMap<Uuid, &Status> = statuses
			.iter()
			.filter_map(|s| Some((s.server_id?, s)))
			.collect();
		// Same retained-version resolution as `find_servers`: a member quiet
		// for more than the status window still ran something last time
		// anyone heard from it.
		let missed: Vec<Uuid> = mids
			.iter()
			.copied()
			.filter(|id| !st_by.contains_key(id))
			.collect();
		let last_versions = ReportedDetail::last_versions(&mut conn, &missed)
			.await
			.map_err(mcp_err)?;
		let last_reported = ReportedDetail::last_reported_ats(&mut conn, &mids)
			.await
			.map_err(mcp_err)?;
		let member_groups: Vec<(Uuid, Option<Uuid>)> =
			members.iter().map(|s| (s.id, s.group_id)).collect();
		let health = database::issues::health_from_check_state(&mut conn, &member_groups)
			.await
			.map_err(mcp_err)?;
		let member_summaries = members
			.iter()
			.map(|s| {
				summarize(
					s,
					st_by.get(&s.id).copied(),
					Retained {
						version: last_versions.get(&s.id).cloned(),
						last_reported_at: last_reported.get(&s.id).copied(),
					},
					Some(group.name.clone()),
					health.get(&s.id).copied().unwrap_or_default(),
				)
			})
			.collect();

		let config = ServerGroupBackupConfig::get(&mut conn, id)
			.await
			.map_err(mcp_err)?
			.map(|c| BackupConfigOut {
				status: c.status,
				bucket: c.bucket,
				prefix: c.prefix,
				region: c.region,
				mode: c.mode,
				placement: c.placement,
				last_init_error: c.last_init_error,
				created_at: c.created_at,
				updated_at: c.updated_at,
			});
		let schedules = ServerGroupBackupSchedule::list_for_group(&mut conn, id)
			.await
			.map_err(mcp_err)?;
		let machine_schedules = MachineBackupSchedule::list_for_group(&mut conn, id)
			.await
			.map_err(mcp_err)?;
		let repo_stats = BackupRepoStats::get(&mut conn, id).await.map_err(mcp_err)?;
		let recent_runs = BackupRun::list_for_group(&mut conn, id, 10)
			.await
			.map_err(mcp_err)?;
		let maintenance_runs = BackupMaintenanceRun::list_for_group(&mut conn, id, 5)
			.await
			.map_err(mcp_err)?;
		let repo_snapshots = BackupRepoSnapshot::list_for_group(&mut conn, id)
			.await
			.map_err(mcp_err)?;
		let last_inspected_at = BackupRepoSnapshot::last_inspected_at_for_group(&mut conn, id)
			.await
			.map_err(mcp_err)?;

		let notes_revision =
			database::notes_log::current(&mut conn, database::notes_log::NotesRecord::Group(id))
				.await
				.map_err(mcp_err)?
				.revision;

		let pm_names = TailscaleUser::names_ignoring_case(
			&mut conn,
			&group
				.pm_in_charge
				.as_deref()
				.into_iter()
				.collect::<Vec<_>>(),
		)
		.await
		.map_err(mcp_err)?;
		let project_details = group.project_details().named(&pm_names);

		ok_json(&GroupDetail {
			id: group.id,
			name: group.name.clone(),
			notes: group.notes.clone(),
			notes_revision,
			tags: group.tags.clone(),
			project_details,
			effective_version: group.effective_version.clone(),
			created_at: group.created_at,
			updated_at: group.updated_at,
			members: member_summaries,
			backups: GroupBackups {
				config,
				schedules,
				machine_schedules,
				repo_stats,
				recent_runs,
				maintenance_runs,
				repo_snapshots,
				last_inspected_at,
			},
		})
	}
}
