//! `find_incidents` / `get_incident` / `find_issues` / `get_issue` tools.

use commons_types::{Uuid, server::rank::ServerRank, status::CheckResult};
use database::{
	access::catalogue::Noun,
	applications::Application,
	diesel_async::AsyncPgConnection,
	issues::{Incident, IncidentStatusFilter, Issue, IssueListFilters},
	notes::{IncidentNote, IssueNote},
	server_groups::ServerGroup,
	slack_outbox::SlackOutbox,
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
	caller::require_read,
	notes::{NOTES_LIMIT, NoteOut},
	util::{
		group_names, mcp_err, not_found, ok_json, parse_opt_uuid, parse_uuid, since_from_days,
		unique,
	},
};

#[derive(Debug, Deserialize, JsonSchema)]
pub struct FindIncidentsArgs {
	/// Look back this many days; returns incidents that were open at any point in
	/// the window (still open, or closed within it). Default 7.
	pub since_days: Option<u32>,
	/// Restrict to one group's id.
	pub group_id: Option<String>,
	/// Filter by status: `open` (not yet closed), `resolved` (operator-resolved),
	/// or `all` (default).
	pub status: Option<String>,
	/// Max incidents to return (default 100).
	pub limit: Option<i64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct IncidentIdArgs {
	/// The incident's id.
	pub incident_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct FindIssuesArgs {
	/// Only currently-active, unresolved issues. Default true.
	pub active_only: Option<bool>,
	/// Filter to issues whose latest effective result is one of these:
	/// `failed`, `warning`, `broken`, `passed`, `skipped`.
	pub results: Option<Vec<String>>,
	/// Restrict to issues whose target is in this group's id: its
	/// applications', its machines', and the group's own.
	pub group_id: Option<String>,
	/// Restrict to one application's id, its own issues only, matching what
	/// that application presents. Ask about the machine it runs on with
	/// `machine_id` for the box's.
	pub application_id: Option<String>,
	/// Restrict to one machine's id, its own issues only. Ask this to find out
	/// what is wrong with a box rather than with any workload on it.
	pub machine_id: Option<String>,
	/// Only issues last seen within this many days.
	pub since_days: Option<u32>,
	/// Max issues to return (default 100).
	pub limit: Option<i64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CheckDocArgs {
	/// The source that reports the check (e.g. `alertd`, `canopy`).
	pub source: String,
	/// The check's presented name, as every other tool returns it in
	/// `qualified_name`: `<type>:<check>` for an application type's check
	/// (`<type>.<check>` is accepted too), the bare name for a machine's or
	/// Canopy's own.
	pub check_name: String,
}

#[derive(Serialize)]
struct CheckDocOut {
	source: String,
	check_name: String,
	/// How the check presents: `<type>:<check>` where it is one application
	/// type's, the bare name otherwise.
	qualified_name: String,
	/// The application type this entry is for, or `null` where the check is the
	/// machine's or a curated source's.
	application_type: Option<String>,
	ceiling: CheckResult,
	escalates: bool,
	/// Operator-authored markdown, or `null` if nobody has documented
	/// this check yet.
	documentation: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct IssueIdArgs {
	/// The issue's id.
	pub issue_id: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CheckRefArg {
	/// The source that reports the check (e.g. `alertd`, `canopy`).
	pub source: String,
	/// The check's name.
	pub check_name: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct CheckStabilityArgs {
	/// The (source, check) pairs to fetch stability for. Up to 32.
	pub checks: Vec<CheckRefArg>,
	/// Restrict to one server's id.
	pub application_id: Option<String>,
	/// Restrict to one group's id (its applications plus its group-scoped
	/// checks).
	pub group_id: Option<String>,
}

#[derive(Serialize)]
struct CheckStabilityRow {
	issue_id: Uuid,
	/// The server the state belongs to; `null` for group- or canopy-wide
	/// states.
	application_id: Option<Uuid>,
	server_name: Option<String>,
	/// The group for group-scoped states; `null` otherwise.
	group_id: Option<Uuid>,
	source: String,
	check_name: Option<String>,
	observed_result: Option<CheckResult>,
	effective_result: Option<CheckResult>,
	active: bool,
	/// The full stability record: observation counters, the
	/// healthy↔degraded transition ring (oldest first), the hour-of-week
	/// duty profile (168 buckets, UTC, Monday 00:00 first), and derived
	/// flap statistics. `null` for states that predate stability
	/// recording.
	stability: Option<database::stability::StabilityData>,
}

#[derive(Serialize)]
struct CheckStabilityOut {
	/// One row per matching check state across all scopes.
	rows: Vec<CheckStabilityRow>,
}

#[derive(Serialize)]
struct IncidentSummary {
	id: Uuid,
	/// The group the incident targets, or `null` for a canopy-wide
	/// incident (aggregating canopy's self-alerts).
	group_id: Option<Uuid>,
	group_name: Option<String>,
	/// Which of the group's environments the incident targets: set for any
	/// incident with a group, `null` for a canopy-wide one.
	rank: Option<ServerRank>,
	/// `open` (not closed), `resolved` (operator-resolved), or `closed`.
	status: &'static str,
	opened_at: Timestamp,
	closed_at: Option<Timestamp>,
	resolved_at: Option<Timestamp>,
	resolved_by: Option<String>,
	resolved_reason: Option<String>,
	/// Whether the incident ever escalated (a critical issue joined).
	escalated: bool,
	/// Whether the incident actually surfaced to operators (its Slack open
	/// notice was delivered): it outlived the group's grace window, or it
	/// escalated. Incidents that flapped shut within the grace never published.
	/// Prefer counting `published` incidents over raw rows.
	published: bool,
	/// How long the incident was (or has been) open, in seconds.
	open_duration_secs: i64,
	issue_count: i64,
}

#[derive(Serialize)]
struct IncidentList {
	count: usize,
	/// How many of `count` actually surfaced to operators (see `published`).
	published_count: usize,
	since: Timestamp,
	incidents: Vec<IncidentSummary>,
}

/// The display names every grain an issue can be filed at, for a batch of them.
///
/// One resolver so the incident view and the issue list cannot disagree about
/// what a scope is called, and so adding a grain is one change rather than two.
async fn scope_labels(
	conn: &mut AsyncPgConnection,
	issues: &[&Issue],
) -> Result<
	(
		std::collections::HashMap<Uuid, database::applications::ApplicationNaming>,
		std::collections::HashMap<Uuid, String>,
		std::collections::HashMap<Uuid, String>,
		std::collections::HashMap<Uuid, String>,
	),
	McpError,
> {
	let applications = Application::names_by_ids(
		conn,
		&unique(issues.iter().filter_map(|i| i.application_id)),
	)
	.await
	.map_err(mcp_err)?;
	let machines = database::machines::Machine::names_by_ids(
		conn,
		&unique(issues.iter().filter_map(|i| i.machine_id)),
	)
	.await
	.map_err(mcp_err)?;
	let groups = group_names(
		conn,
		&unique(issues.iter().filter_map(|i| i.server_group_id)),
	)
	.await?;
	let clusters = database::KubernetesCluster::names_by_ids(
		conn,
		&unique(issues.iter().filter_map(|i| i.kubernetes_cluster_id)),
	)
	.await
	.map_err(mcp_err)?;
	Ok((applications, machines, groups, clusters))
}

/// What an issue is filed against, and what that thing is called.
///
/// One tagged value rather than a row of nullable ids: a client asking "whose
/// failure is this" gets the grain and the name together, and cannot read a
/// machine's issue as an unattributed one because `application_id` was null.
// spec: MCP#incidents-and-issues
#[derive(Serialize)]
#[serde(tag = "grain", rename_all = "snake_case")]
enum IssueScopeOut {
	/// The software: a version, a database connection, a service of its own.
	Application { id: Uuid, name: Option<String> },
	/// The box: its disks, its memory, its clock, its reachability.
	Machine { id: Uuid, name: Option<String> },
	/// The group as a whole, rather than any one of its parts.
	Group { id: Uuid, name: Option<String> },
	/// The Kubernetes cluster: its substrate, read on the cluster itself.
	Cluster { id: Uuid, name: Option<String> },
	/// Canopy watching itself.
	Canopy,
}

impl IssueScopeOut {
	fn of(
		issue: &Issue,
		applications: &std::collections::HashMap<Uuid, database::applications::ApplicationNaming>,
		machines: &std::collections::HashMap<Uuid, String>,
		groups: &std::collections::HashMap<Uuid, String>,
		clusters: &std::collections::HashMap<Uuid, String>,
	) -> Self {
		match database::issues::Scope::from_columns(
			issue.application_id,
			issue.machine_id,
			issue.server_group_id,
			issue.kubernetes_cluster_id,
		) {
			database::issues::Scope::Application(id) => Self::Application {
				id,
				name: applications.get(&id).map(|n| n.name.clone()),
			},
			database::issues::Scope::Machine(id) => Self::Machine {
				id,
				name: machines.get(&id).cloned(),
			},
			database::issues::Scope::Group(id) => Self::Group {
				id,
				name: groups.get(&id).cloned(),
			},
			database::issues::Scope::Cluster(id) => Self::Cluster {
				id,
				name: clusters.get(&id).cloned(),
			},
			database::issues::Scope::Global => Self::Canopy,
		}
	}
}

/// One degraded instance of an issue's check: one of a central's devices, one
/// of a machine's backup types. A check with instances is one issue graded
/// through every instance, so these say which of them are in trouble.
// spec: CHK#checks-with-instances
#[derive(Serialize)]
struct DegradedInstanceOut {
	/// The instance's identity within the check, as its reporter keyed it.
	key: String,
	/// How the instance is named to an operator; `null` where it is named by
	/// its key.
	label: Option<String>,
	/// What policy made of the instance's result.
	effective_result: CheckResult,
}

/// One instance of an issue's check, as its state last held it.
#[derive(Serialize)]
struct InstanceOut {
	key: String,
	label: Option<String>,
	observed_result: CheckResult,
	effective_result: CheckResult,
	/// The instance's own fields; those its check's instances share are the
	/// issue's `detail`.
	detail: Option<serde_json::Value>,
}

/// The degraded instances of an issue's check, most urgent first, or `None`
/// for a check without instances.
fn degraded_instances(issue: &Issue) -> Option<Vec<DegradedInstanceOut>> {
	issue.stored_instances().map(|stored| {
		stored
			.degraded_instances()
			.into_iter()
			.map(|(key, i)| DegradedInstanceOut {
				key: key.to_string(),
				label: i.label.clone(),
				effective_result: i.effective,
			})
			.collect()
	})
}

#[derive(Serialize)]
struct IncidentIssueOut {
	issue_id: Uuid,
	/// What the source reported on the latest filing, before policy.
	observed_result: Option<CheckResult>,
	/// What policy made of it — the result canopy acts on.
	effective_result: Option<CheckResult>,
	/// Whether the check's policy escalates (an effective failure
	/// notifies immediately, bypassing incident grace).
	escalates: bool,
	source: String,
	r#ref: String,
	description: Option<String>,
	message: String,
	/// For a check with instances, the ones in trouble, most urgent first;
	/// absent for a check without them.
	#[serde(skip_serializing_if = "Option::is_none")]
	degraded_instances: Option<Vec<DegradedInstanceOut>>,
	active: bool,
	/// Whose failure this is: the box, the software on it, the group, or
	/// Canopy itself.
	scope: IssueScopeOut,
	first_seen: Timestamp,
	last_seen: Timestamp,
	joined_at: Timestamp,
	/// None = still attached to the incident.
	left_at: Option<Timestamp>,
}

#[derive(Serialize)]
struct IncidentDetail {
	id: Uuid,
	/// The group the incident targets, or `null` for a canopy-wide
	/// incident (aggregating canopy's self-alerts).
	group_id: Option<Uuid>,
	group_name: Option<String>,
	/// Which of the group's environments the incident targets: set for any
	/// incident with a group, `null` for a canopy-wide one.
	rank: Option<ServerRank>,
	status: &'static str,
	opened_at: Timestamp,
	closed_at: Option<Timestamp>,
	resolved_at: Option<Timestamp>,
	resolved_by: Option<String>,
	resolved_reason: Option<String>,
	escalated_at: Option<Timestamp>,
	/// Whether the incident surfaced to operators (Slack open delivered).
	published: bool,
	open_duration_secs: i64,
	created_at: Timestamp,
	updated_at: Timestamp,
	/// Notes on the incident, newest first, deleted ones left out.
	notes: Vec<NoteOut>,
	issues: Vec<IncidentIssueOut>,
}

#[derive(Serialize)]
struct IssueSummary {
	id: Uuid,
	/// Whose failure this is: the box, the software on it, the group, or
	/// Canopy itself.
	scope: IssueScopeOut,
	source: String,
	r#ref: String,
	observed_result: Option<CheckResult>,
	effective_result: Option<CheckResult>,
	escalates: bool,
	description: Option<String>,
	message: String,
	/// For a check with instances, the ones in trouble, most urgent first;
	/// absent for a check without them.
	#[serde(skip_serializing_if = "Option::is_none")]
	degraded_instances: Option<Vec<DegradedInstanceOut>>,
	active: bool,
	first_seen: Timestamp,
	last_seen: Timestamp,
	resolved_at: Option<Timestamp>,
	snoozed_until: Option<Timestamp>,
}

#[derive(Serialize)]
struct IssueList {
	count: usize,
	issues: Vec<IssueSummary>,
}

#[derive(Serialize)]
struct IncidentRefOut {
	incident_id: Uuid,
	opened_at: Timestamp,
	closed_at: Option<Timestamp>,
}

#[derive(Serialize)]
struct IssueDetail {
	id: Uuid,
	/// Whose failure this is: the box, the software on it, the group, or
	/// Canopy itself.
	scope: IssueScopeOut,
	source: String,
	r#ref: String,
	observed_result: Option<CheckResult>,
	effective_result: Option<CheckResult>,
	escalates: bool,
	description: Option<String>,
	message: String,
	/// The check's own fields from its latest filing; for a check with
	/// instances, the fields they share.
	detail: Option<serde_json::Value>,
	/// For a check with instances, every instance its state holds, by key;
	/// absent for a check without them.
	#[serde(skip_serializing_if = "Option::is_none")]
	instances: Option<Vec<InstanceOut>>,
	active: bool,
	first_seen: Timestamp,
	last_seen: Timestamp,
	resolved_at: Option<Timestamp>,
	resolved_by: Option<String>,
	resolved_reason: Option<String>,
	snoozed_until: Option<Timestamp>,
	/// Notes on the issue, newest first, deleted ones left out.
	notes: Vec<NoteOut>,
	incidents: Vec<IncidentRefOut>,
}

#[tool_router(router = incidents_router, vis = "pub(crate)")]
impl CanopyMcp {
	#[tool(
		// Every tool reads; none changes anything (see the SAFE spec).
		annotations(read_only_hint = true),
		description = "List incidents that were open at any point in a recent window (default last \
		               7 days), optionally for one group. Use this for 'incidents open in the past \
		               week'.\n\n\
		               IMPORTANT for summaries/ranking: count `published` incidents, not raw rows. \
		               The window includes a large volume of sub-grace flapping (health checks that \
		               recover/refire, alerts that self-clear in under a minute) that was recorded \
		               but never surfaced to anyone. An incident is `published` only if its Slack \
		               open notice was delivered: it stayed open past the group's grace window \
		               (slack_open_delay, ~3 min by default) OR it escalated (a critical issue \
		               joined, which bypasses the grace). A count dominated by unpublished \
		               short-lived incidents usually means a twitchy alert/health-check \
		               threshold, not a real outage. `published_count` gives the surfaced \
		               subset directly."
	)]
	async fn find_incidents(
		&self,
		parts: Extension<http::request::Parts>,
		Parameters(args): Parameters<FindIncidentsArgs>,
	) -> Result<CallToolResult, McpError> {
		require_read(parts, &[Noun::Incidents])?;
		let mut conn = self.conn().await?;
		let since = since_from_days(args.since_days.unwrap_or(7));
		let group = parse_opt_uuid(&args.group_id, "group_id")?;
		let limit = args.limit.unwrap_or(100);
		let status = match args.status.as_deref().unwrap_or("all") {
			"open" => IncidentStatusFilter::Open,
			"resolved" => IncidentStatusFilter::Resolved,
			_ => IncidentStatusFilter::All,
		};

		let incidents: Vec<Incident> =
			Incident::list_open_since(&mut conn, since, group, status, limit)
				.await
				.map_err(mcp_err)?;

		let group_names = group_names(
			&mut conn,
			&unique(incidents.iter().filter_map(|i| i.server_group_id)),
		)
		.await?;
		let ids: Vec<Uuid> = incidents.iter().map(|i| i.id).collect();
		let stats = Incident::stats_for(&self.db, &ids).await.map_err(mcp_err)?;
		let published = SlackOutbox::delivered_open_ids(&mut conn, &ids)
			.await
			.map_err(mcp_err)?;

		let summaries: Vec<IncidentSummary> = incidents
			.iter()
			.map(|i| {
				let s = stats.get(&i.id);
				IncidentSummary {
					id: i.id,
					group_id: i.server_group_id,
					rank: i.rank,
					group_name: i
						.server_group_id
						.and_then(|gid| group_names.get(&gid).cloned()),
					status: incident_status(i),
					opened_at: i.opened_at,
					closed_at: i.closed_at,
					resolved_at: i.resolved_at,
					resolved_by: i.resolved_by.clone(),
					resolved_reason: i.resolved_reason.clone(),
					escalated: i.escalated_at.is_some(),
					published: published.contains(&i.id),
					open_duration_secs: open_duration_secs(i),
					issue_count: s.map_or(0, |s| s.issue_count),
				}
			})
			.collect();

		ok_json(&IncidentList {
			count: summaries.len(),
			published_count: summaries.iter().filter(|s| s.published).count(),
			since,
			incidents: summaries,
		})
	}

	#[tool(
		// Every tool reads; none changes anything (see the SAFE spec).
		annotations(read_only_hint = true),
		description = "Full detail for one incident: timing, status, and the issues attached to it \
		               (with their severities and messages)."
	)]
	async fn get_incident(
		&self,
		parts: Extension<http::request::Parts>,
		Parameters(args): Parameters<IncidentIdArgs>,
	) -> Result<CallToolResult, McpError> {
		require_read(parts, &[Noun::Incidents, Noun::Notes])?;
		let mut conn = self.conn().await?;
		let id = parse_uuid(&args.incident_id, "incident_id")?;
		let Ok((incident, rows)) = Incident::get_with_issues(&mut conn, id).await else {
			return Ok(not_found(format!("no incident with id {id}")));
		};
		let group = match incident.server_group_id {
			Some(gid) => ServerGroup::get_by_id(&mut conn, gid).await.ok(),
			None => None,
		};
		let published = SlackOutbox::delivered_open_ids(&mut conn, &[incident.id])
			.await
			.map_err(mcp_err)?
			.contains(&incident.id);
		let (names, machine_names, group_names_map, cluster_names_map) =
			scope_labels(&mut conn, &rows.iter().map(|(_, i)| i).collect::<Vec<_>>()).await?;

		let issues = rows
			.iter()
			.map(|(link, iss)| IncidentIssueOut {
				issue_id: iss.id,
				observed_result: iss.observed_result,
				effective_result: iss.effective_result,
				escalates: iss.escalates,
				source: iss.source.clone(),
				r#ref: iss.r#ref.clone(),
				description: iss.description.clone(),
				message: iss.message.clone(),
				degraded_instances: degraded_instances(iss),
				active: iss.active,
				scope: IssueScopeOut::of(
					iss,
					&names,
					&machine_names,
					&group_names_map,
					&cluster_names_map,
				),
				first_seen: iss.first_seen,
				last_seen: iss.last_seen,
				joined_at: link.joined_at,
				left_at: link.left_at,
			})
			.collect();

		ok_json(&IncidentDetail {
			id: incident.id,
			group_id: incident.server_group_id,
			rank: incident.rank,
			group_name: group.as_ref().map(|g| g.name.clone()),
			status: incident_status(&incident),
			opened_at: incident.opened_at,
			closed_at: incident.closed_at,
			resolved_at: incident.resolved_at,
			resolved_by: incident.resolved_by.clone(),
			resolved_reason: incident.resolved_reason.clone(),
			escalated_at: incident.escalated_at,
			published,
			open_duration_secs: open_duration_secs(&incident),
			created_at: incident.created_at,
			updated_at: incident.updated_at,
			notes: IncidentNote::list_for_incident(&mut conn, id, NOTES_LIMIT, false)
				.await
				.map_err(mcp_err)?
				.into_iter()
				.map(NoteOut::from)
				.collect(),
			issues,
		})
	}

	#[tool(
		// Every tool reads; none changes anything (see the SAFE spec).
		annotations(read_only_hint = true),
		description = "List issues across the fleet, filtered by active state, effective result, \
		               group, server, and recency. Issues are the per-(server,source,check) conditions \
		               that make up incidents."
	)]
	async fn find_issues(
		&self,
		parts: Extension<http::request::Parts>,
		Parameters(args): Parameters<FindIssuesArgs>,
	) -> Result<CallToolResult, McpError> {
		require_read(parts, &[Noun::Status])?;
		let mut conn = self.conn().await?;
		let results = parse_results(&args.results)?;
		let group = parse_opt_uuid(&args.group_id, "group_id")?;
		let server = parse_opt_uuid(&args.application_id, "application_id")?;
		let machine = parse_opt_uuid(&args.machine_id, "machine_id")?;
		let since = args.since_days.map(since_from_days);
		let limit = args.limit.unwrap_or(100);

		let issues = Issue::list(
			&mut conn,
			IssueListFilters {
				active_only: args.active_only.unwrap_or(true),
				results,
				server_group_id: group,
				application_id: server,
				machine_id: machine,
				since,
			},
			limit,
		)
		.await
		.map_err(mcp_err)?;

		let (names, machine_names, group_names_map, cluster_names_map) =
			scope_labels(&mut conn, &issues.iter().collect::<Vec<_>>()).await?;
		let summaries: Vec<IssueSummary> = issues
			.iter()
			.map(|i| {
				issue_summary(
					i,
					&names,
					&machine_names,
					&group_names_map,
					&cluster_names_map,
				)
			})
			.collect();
		ok_json(&IssueList {
			count: summaries.len(),
			issues: summaries,
		})
	}

	#[tool(
		// Every tool reads; none changes anything (see the SAFE spec).
		annotations(read_only_hint = true),
		description = "Full detail for one issue: its fields, the check's detail, and the incidents \
		               it is or was part of. A check with instances (one check graded across \
		               several instances of its condition, such as one per device) lists every \
		               instance with its own result; find_issues and get_incident carry only the \
		               degraded ones."
	)]
	async fn get_issue(
		&self,
		parts: Extension<http::request::Parts>,
		Parameters(args): Parameters<IssueIdArgs>,
	) -> Result<CallToolResult, McpError> {
		require_read(parts, &[Noun::Status, Noun::Incidents, Noun::Notes])?;
		let mut conn = self.conn().await?;
		let id = parse_uuid(&args.issue_id, "issue_id")?;
		let Ok(issue) = Issue::get_by_id(&mut conn, id).await else {
			return Ok(not_found(format!("no issue with id {id}")));
		};
		let inc = Incident::for_issues(&mut conn, &[id])
			.await
			.map_err(mcp_err)?;
		let (applications, machines, groups, clusters) = scope_labels(&mut conn, &[&issue]).await?;
		let scope = IssueScopeOut::of(&issue, &applications, &machines, &groups, &clusters);

		let incidents = inc
			.get(&id)
			.into_iter()
			.flatten()
			.map(|r| IncidentRefOut {
				incident_id: r.incident_id,
				opened_at: r.opened_at,
				closed_at: r.closed_at,
			})
			.collect();

		ok_json(&IssueDetail {
			id: issue.id,
			scope,
			source: issue.source.clone(),
			r#ref: issue.r#ref.clone(),
			observed_result: issue.observed_result,
			effective_result: issue.effective_result,
			escalates: issue.escalates,
			description: issue.description.clone(),
			message: issue.message.clone(),
			detail: issue.detail.clone(),
			instances: issue.stored_instances().map(|stored| {
				stored
					.0
					.into_iter()
					.map(|(key, i)| InstanceOut {
						key,
						label: i.label,
						observed_result: i.observed,
						effective_result: i.effective,
						detail: i.detail,
					})
					.collect()
			}),
			active: issue.active,
			first_seen: issue.first_seen,
			last_seen: issue.last_seen,
			resolved_at: issue.resolved_at,
			resolved_by: issue.resolved_by.clone(),
			resolved_reason: issue.resolved_reason.clone(),
			snoozed_until: issue.snoozed_until,
			notes: IssueNote::list_for_issue(&mut conn, id, NOTES_LIMIT, false)
				.await
				.map_err(mcp_err)?
				.into_iter()
				.map(NoteOut::from)
				.collect(),
			incidents,
		})
	}

	#[tool(
		// Every tool reads; none changes anything (see the SAFE spec).
		annotations(read_only_hint = true),
		description = "Get the operator-authored documentation for a (source, check): what the \
		               check observes, what each result means, and hints for solving a failure. \
		               Name the check as other tools present it (`qualified_name`): \
		               `<type>:<check>` for an application type's check, the bare name otherwise. \
		               Prefer this curated knowledge over inferring what a check does from its \
		               name. Also returns the check's current policy (ceiling, escalates)."
	)]
	async fn get_check_documentation(
		&self,
		parts: Extension<http::request::Parts>,
		Parameters(args): Parameters<CheckDocArgs>,
	) -> Result<CallToolResult, McpError> {
		require_read(parts, &[Noun::Checks])?;
		use commons_types::namespace::Namespace;
		use database::check_policies::CheckPolicy;
		let mut conn = self.conn().await?;

		// A presented name names one entry. An application type's check carries
		// its type as a prefix; read the prefix as a type only where the catalog
		// holds that type's entry, since a reported check name may contain the
		// separator without naming a type at all.
		// spec: MCP#incidents-and-issues
		let mut policies = Vec::new();
		if let Some((ty, check)) = Namespace::split_presented(&args.check_name) {
			let typed = Namespace::Application(ty);
			policies = CheckPolicy::get_across_namespaces(&mut conn, &args.source, check)
				.await
				.map_err(mcp_err)?
				.into_iter()
				.filter(|policy| policy.namespace().ok().as_ref() == Some(&typed))
				.collect();
		}
		if policies.is_empty() {
			let named =
				CheckPolicy::get_across_namespaces(&mut conn, &args.source, &args.check_name)
					.await
					.map_err(mcp_err)?;
			let (typed, untyped): (Vec<_>, Vec<_>) = named
				.into_iter()
				.partition(|policy| matches!(policy.namespace(), Ok(Namespace::Application(_))));
			if untyped.is_empty() && !typed.is_empty() {
				let candidates: Vec<String> =
					typed.iter().map(|policy| policy.qualified_name()).collect();
				return Err(McpError::invalid_params(
					format!(
						"{} names a check of several application types; ask again with one of: {}",
						args.check_name,
						candidates.join(", "),
					),
					None,
				));
			}
			policies = untyped;
		}
		if policies.is_empty() {
			return Ok(not_found(format!(
				"no catalog entry for ({}, {}) — that source has never reported that check",
				args.source, args.check_name
			)));
		}
		let out: Vec<CheckDocOut> = policies
			.into_iter()
			.map(|policy| {
				let namespace = policy.namespace().ok();
				CheckDocOut {
					qualified_name: namespace.as_ref().map_or_else(
						|| policy.check_name.clone(),
						|ns| ns.qualified_name(&policy.check_name),
					),
					application_type: namespace
						.as_ref()
						.and_then(|ns| ns.application_type())
						.map(|t| t.to_string()),
					source: policy.source,
					check_name: policy.check_name,
					ceiling: policy.ceiling,
					escalates: policy.escalates,
					documentation: policy.documentation,
				}
			})
			.collect();
		ok_json(&out)
	}

	#[tool(
		// Every tool reads; none changes anything (see the SAFE spec).
		annotations(read_only_hint = true),
		description = "Full stability records for a set of checks, one row per (target, source, \
		               check) state: observation counts, the recent healthy<->degraded transition \
		               ring, an hour-of-week degradation profile (168 buckets, UTC, Monday 00:00 \
		               first), and derived flap statistics (recent flip counts, typical \
		               degraded-run and healthy-gap durations). Built from observed results, \
		               before policy, so grading never distorts it. The raw material for telling \
		               a flap from a load-dependent pattern from a real change in behaviour. \
		               Optionally narrow to one server or one group."
	)]
	async fn get_check_stability(
		&self,
		parts: Extension<http::request::Parts>,
		Parameters(args): Parameters<CheckStabilityArgs>,
	) -> Result<CallToolResult, McpError> {
		require_read(parts, &[Noun::Status])?;
		if args.checks.is_empty() {
			return Err(McpError::invalid_params(
				"checks must name at least one (source, check_name) pair".to_string(),
				None,
			));
		}
		if args.checks.len() > 32 {
			return Err(McpError::invalid_params(
				"too many checks: at most 32 (source, check_name) pairs per call".to_string(),
				None,
			));
		}
		let application_id = parse_opt_uuid(&args.application_id, "application_id")?;
		let group_id = parse_opt_uuid(&args.group_id, "group_id")?;
		let pairs: Vec<(String, String)> = args
			.checks
			.into_iter()
			.map(|c| (c.source, c.check_name))
			.collect();

		let mut conn = self.conn().await?;
		let states =
			database::stability::states_for_checks(&mut conn, &pairs, application_id, group_id)
				.await
				.map_err(mcp_err)?;

		let server_ids: Vec<Uuid> = unique(states.iter().filter_map(|(st, _)| st.application_id));
		let names = Application::names_by_ids(&mut conn, &server_ids)
			.await
			.map_err(mcp_err)?;
		let now = Timestamp::now();
		let rows: Vec<CheckStabilityRow> = states
			.into_iter()
			.map(|(st, stability)| CheckStabilityRow {
				issue_id: st.id,
				application_id: st.application_id,
				server_name: st
					.application_id
					.and_then(|sid| names.get(&sid))
					.map(|n| n.name.clone()),
				group_id: st.server_group_id,
				source: st.source,
				check_name: st.check_name,
				observed_result: st.observed_result,
				effective_result: st.effective_result,
				active: st.active,
				stability: stability
					.map(|row| database::stability::StabilityData::from_row(&row, now)),
			})
			.collect();
		ok_json(&CheckStabilityOut { rows })
	}
}

/// How long the incident was (or has been) open, in seconds.
fn open_duration_secs(i: &Incident) -> i64 {
	let end = i.closed_at.unwrap_or_else(Timestamp::now);
	end.duration_since(i.opened_at).as_secs().max(0)
}

fn incident_status(i: &Incident) -> &'static str {
	if i.resolved_at.is_some() {
		"resolved"
	} else if i.closed_at.is_some() {
		"closed"
	} else {
		"open"
	}
}

fn parse_results(v: &Option<Vec<String>>) -> Result<Option<Vec<CheckResult>>, McpError> {
	match v {
		Some(list) if !list.is_empty() => {
			let mut out = Vec::with_capacity(list.len());
			for s in list {
				out.push(
					s.parse::<CheckResult>().map_err(|_| {
						McpError::invalid_params(format!("invalid result: {s}"), None)
					})?,
				);
			}
			Ok(Some(out))
		}
		_ => Ok(None),
	}
}

fn issue_summary(
	i: &Issue,
	names: &std::collections::HashMap<Uuid, database::applications::ApplicationNaming>,
	machines: &std::collections::HashMap<Uuid, String>,
	groups: &std::collections::HashMap<Uuid, String>,
	clusters: &std::collections::HashMap<Uuid, String>,
) -> IssueSummary {
	IssueSummary {
		id: i.id,
		scope: IssueScopeOut::of(i, names, machines, groups, clusters),
		source: i.source.clone(),
		r#ref: i.r#ref.clone(),
		observed_result: i.observed_result,
		effective_result: i.effective_result,
		escalates: i.escalates,
		description: i.description.clone(),
		message: i.message.clone(),
		degraded_instances: degraded_instances(i),
		active: i.active,
		first_seen: i.first_seen,
		last_seen: i.last_seen,
		resolved_at: i.resolved_at,
		snoozed_until: i.snoozed_until,
	}
}
