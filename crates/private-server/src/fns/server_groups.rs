use axum::Json;
use axum::extract::State;
use canopy_utoipa_axum::{router::OpenApiRouter, routes};
use commons_errors::{ProblemDetailsSchema, Result};
use commons_servers::{access::Caller, audit::Audit, backup_jobs::BillingLabels};
use commons_types::{
	Uuid,
	server::{TagMap, app_type::ApplicationType, rank::ServerRank},
	status::{HealthState, ShortStatus},
};
use database::access::{
	catalogue::{Noun, Verb},
	effective::EffectivePermissions,
	grants::CapabilityValues,
	principals::{Principal, PrincipalKind, normalise_login},
};
use database::audit::{Action, Record};
use database::notes_log::{self, Author, NotesRecord, NotesRevision, Via};
use database::server_groups::{
	GroupMatch, NamedProjectDetails, NewServerGroup, PartialServerGroup, ProjectDetails,
	ServerGroup,
};
use database::tailscale_users::TailscaleUser as KnownUser;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::fns::audit_notes_change;
use crate::state::AppState;

pub fn routes() -> OpenApiRouter<AppState> {
	OpenApiRouter::new()
		.routes(routes!(read_only, silent, needs(Groups: Read): list))
		.routes(routes!(read_only, silent, needs(Groups: Read): get))
		.routes(routes!(write, audit_optional(NotesChanged), needs(Groups: Write): create))
		.routes(routes!(write, audit_optional(NotesChanged), needs(Groups: Write): update))
		.routes(routes!(write, audit(GroupProjectDetailsChanged), needs(Projects: Write): update_project_details))
		.routes(routes!(read_only, silent, needs(Projects: Read): pm_candidates))
		.routes(routes!(read_only, silent, needs(Projects: Read): projects))
		.routes(routes!(read_only, silent, needs(Groups: Read): notes_history))
		.routes(routes!(write, silent, needs(Groups: Write): delete))
		.routes(routes!(write, silent, needs(Groups: Write): restore))
		.routes(routes!(read_only, silent, needs(Groups: Read): list_archived))
		.routes(routes!(read_only, silent, needs(Groups: Read): server_counts))
		.routes(routes!(read_only, silent, needs(Groups: Read): search))
}

/// List all live server groups.
///
/// Returns every non-archived server group, including its name, notes, tags,
/// Slack notification delay, and effective version information. The request
/// body is ignored; send an empty JSON object.
#[utoipa::path(
	post,
	path = "/list",
	operation_id = "server_groups_list",
	tag = "server_groups",
	security(("tailscale-user" = [])),
	responses(
		(status = 200, body = Vec<ServerGroup>),
	),
)]
pub async fn list(
	State(state): State<AppState>,
	_body: Json<serde_json::Value>,
) -> Result<Json<Vec<ServerGroup>>> {
	let mut conn = state.db.get().await?;
	let groups = ServerGroup::list_all(&mut conn).await?;
	Ok(Json(groups))
}

/// The number of live applications in one server group.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct GroupServerCount {
	/// Identifier of the server group.
	pub server_group_id: Uuid,
	/// Number of live (non-archived) applications currently in the group.
	pub server_count: i64,
}

/// Count live applications per group.
///
/// Returns one entry per server group that has at least one live
/// (non-archived) member server. Groups with no live members are omitted, so
/// treat a missing entry as a count of zero. The request body is ignored;
/// send an empty JSON object.
#[utoipa::path(
	post,
	path = "/server_counts",
	operation_id = "server_groups_server_counts",
	tag = "server_groups",
	security(("tailscale-user" = [])),
	responses(
		(status = 200, body = Vec<GroupServerCount>),
	),
)]
pub async fn server_counts(
	State(state): State<AppState>,
	_body: Json<serde_json::Value>,
) -> Result<Json<Vec<GroupServerCount>>> {
	let mut conn = state.db.get().await?;
	let counts = ServerGroup::live_server_counts(&mut conn).await?;
	Ok(Json(
		counts
			.into_iter()
			.map(|(server_group_id, server_count)| GroupServerCount {
				server_group_id,
				server_count,
			})
			.collect(),
	))
}

/// Identifies the server group to operate on.
#[derive(Deserialize, ToSchema)]
pub struct GroupIdArgs {
	/// Identifier of the server group.
	pub server_group_id: Uuid,
}

/// One effective billing label attributed to a group's cloud resources.
///
/// Labels are computed from the group's configuration: explicit `billing.*`
/// tags on the group are honoured verbatim; otherwise the product comes from
/// the one its live members agree on, the deployment label from the group name in
/// lower-kebab-case, and the stage from the group's highest-ranked live member
/// (for example `prod`). A label with nothing to attribute to is omitted
/// entirely: the stage when the group has no ranked members, and the product
/// when its members span products.
// spec: APP#billing-attribution
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BillingTag {
	/// Label key, for example `billing.product`.
	pub key: String,
	/// Label value.
	pub value: String,
}

/// A group's effective billing labels, for display on the group + server views.
pub(crate) async fn group_billing_labels(
	conn: &mut database::diesel_async::AsyncPgConnection,
	group: &ServerGroup,
) -> Result<Vec<BillingTag>> {
	let highest_rank = ServerGroup::highest_member_ranks(conn, &[group.id])
		.await?
		.get(&group.id)
		.copied();
	// A group names a product only when its members agree on one; naming one
	// of several would attribute shared cost to whichever happened to be
	// picked. A central and a facility are both Tamanu, so the pair agrees.
	// spec: APP#billing-attribution
	let software = ServerGroup::sole_member_software(conn, &[group.id])
		.await?
		.remove(&group.id);
	Ok(
		BillingLabels::from_group(&group.tags, &group.name, software, highest_rank)
			.into_tags()
			.into_iter()
			.map(|(key, value)| BillingTag { key, value })
			.collect(),
	)
}

/// A server group together with its member applications and billing labels.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct GroupDetail {
	/// The group itself.
	pub group: ServerGroup,
	/// The group's project details, the PM in charge with the display name
	/// Canopy knows for them.
	// spec: GRP#project-details
	pub project_details: NamedProjectDetails,
	/// The group's member applications, sorted by name, with current status and
	/// display host included.
	pub applications: Vec<super::applications::ServerInfo>,
	/// The group's member machines, sorted by name. A restore replica and a
	/// maintenance window are both declared over a machine, so an operator
	/// surface offering either needs the boxes rather than the workloads.
	// spec: RST#declared-replicas
	pub machines: Vec<GroupMachine>,
	/// The group's effective `billing.*` labels (product/deployment/stage).
	pub billing_labels: Vec<BillingTag>,
	/// The environments the group has, production first: the ranks its live
	/// applications sit at. Each is a maintenance target of its own.
	// spec: MNT#declaring
	pub environments: Vec<GroupEnvironment>,
	/// Whether a maintenance window (or its settle period) suspends the group.
	pub maintained: bool,
	/// Whether the suspension is only the settle period: the window has
	/// ended and watching resumes when it elapses.
	pub maintenance_settling: bool,
}

/// One of a group's environments: its applications at one rank, and a
/// maintenance target of its own, so the tree can mark the row a window was
/// declared over rather than only the boxes it caught.
// spec: MNT#presentation
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct GroupEnvironment {
	/// The rank its applications sit at.
	pub rank: ServerRank,
	/// Whether a window over this environment (or its settle period) suspends it.
	pub maintained: bool,
	/// Whether that window has ended and watching resumes when the settle
	/// period elapses.
	pub maintenance_settling: bool,
}

/// A group's environments with the maintenance state of each, so every surface
/// that draws the group's tree marks the same rows.
// spec: MNT#presentation
pub(super) async fn group_environments(
	conn: &mut database::diesel_async::AsyncPgConnection,
	group: Uuid,
	suspended: &database::maintenance_windows::SuspendedTargets,
) -> Result<Vec<GroupEnvironment>> {
	Ok(ServerGroup::environment_ranks(conn, &[group])
		.await?
		.into_iter()
		.map(|environment| GroupEnvironment {
			rank: environment.rank,
			maintained: suspended.environment_window(group, environment.rank),
			maintenance_settling: suspended.environment_window_settling(group, environment.rank),
		})
		.collect())
}

/// One of a group's machines, as an operator picks it out of a list.
///
/// Carries the box's own state as well as its name, because the group tree
/// draws each machine as an enclosure around the applications on it and an
/// enclosure with nothing to say is a decoration. A box whose own checks are
/// failing while its workloads are fine is a state only this can show.
// spec: FLT#navigation
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct GroupMachine {
	/// Unique identifier of the machine.
	pub id: Uuid,
	/// The operator-assigned name.
	pub name: String,
	/// The environment the box serves, which the applications on it share.
	/// Absent while it is pending; a box can serve one before anything on it
	/// has reported.
	// spec: GRP#environments
	#[serde(skip_serializing_if = "Option::is_none")]
	pub environment_rank: Option<ServerRank>,
	/// Whether the box is reachable, judged against its own threshold.
	pub up: ShortStatus,
	/// The box's own health, from the checks filed against it. What the
	/// applications on it make of their own checks is each application's.
	pub health: HealthState,
	/// Whether a maintenance window suspends this box, its own or its group's.
	pub maintained: bool,
	/// Whether every window over the box has ended and it is serving out the
	/// settle period.
	pub maintenance_settling: bool,
	/// Whether the window covering this box was declared over the box itself,
	/// as against one reaching it through its environment or its group.
	// spec: MNT#presentation
	pub own_window: bool,
	/// The platform the box reports, where it reports one. The one machine
	/// figure the tree shows: it is what distinguishes two otherwise
	/// identical rows.
	// spec: FIG#machine-figures
	pub platform: Option<String>,
}

/// Get a server group with its members.
///
/// Returns the group, its member applications (sorted by name, with current status
/// and display host), and the group's effective billing labels. Responds 404
/// if no group exists with the given identifier.
#[utoipa::path(
	post,
	path = "/get",
	operation_id = "server_groups_get",
	tag = "server_groups",
	security(("tailscale-user" = [])),
	request_body = GroupIdArgs,
	responses(
		(status = 200, body = GroupDetail),
		(status = 404, body = ProblemDetailsSchema),
	),
)]
pub async fn get(
	State(state): State<AppState>,
	Json(args): Json<GroupIdArgs>,
) -> Result<Json<GroupDetail>> {
	let mut conn = state.db.get().await?;
	let group = ServerGroup::get_by_id(&mut conn, args.server_group_id).await?;
	let (applications, machines) = tree_members(&mut conn, &group).await?;
	let billing_labels = group_billing_labels(&mut conn, &group).await?;
	let suspended =
		database::maintenance_windows::MaintenanceWindow::suspended_targets(&mut conn).await?;
	let environments = group_environments(&mut conn, args.server_group_id, &suspended).await?;
	let maintained = database::maintenance_windows::MaintenanceWindow::suspends(
		&mut conn,
		None,
		None,
		Some(args.server_group_id),
	)
	.await?;
	let maintenance_settling = maintained
		&& database::maintenance_windows::MaintenanceWindow::open_for(
			&mut conn,
			database::issues::Scope::Group(args.server_group_id),
			None,
		)
		.await?
		.is_none();
	let project_details = named_project_details(&mut conn, &group).await?;

	Ok(Json(GroupDetail {
		group,
		project_details,
		applications,
		machines,
		maintained,
		maintenance_settling,
		billing_labels,
		environments,
	}))
}

/// A group's whole membership, in the shape the group tree renders it: every
/// live application in the group, decorated with its status and display host,
/// and every machine in it.
///
/// Both detail pages end with the same tree the group page shows, so all three
/// read the membership from here rather than each assembling its own.
// spec: FLT
pub async fn tree_members(
	conn: &mut database::diesel_async::AsyncPgConnection,
	group: &ServerGroup,
) -> Result<(Vec<super::applications::ServerInfo>, Vec<GroupMachine>)> {
	let members = group.list_servers(conn).await?;
	let group_name = group.name.clone();
	let mut applications: Vec<super::applications::ServerInfo> = members
		.into_iter()
		.map(|s| {
			let mut info = super::applications::server_to_info(s);
			info.group_name = Some(group_name.clone());
			info
		})
		.collect();
	applications.sort_by(|a, b| {
		a.name
			.as_deref()
			.unwrap_or("")
			.cmp(b.name.as_deref().unwrap_or(""))
	});
	super::applications::decorate_with_status(conn, &mut applications).await?;
	super::applications::fill_display_hosts(conn, &mut applications).await?;

	// The boxes, with the state the tree draws on each enclosure. Read in
	// batch: a group has as many machines as workloads, and asking per box
	// would put four round trips on every one of them.
	// spec: FLT#navigation
	let boxes = database::machines::Machine::list_for_group(conn, group.id).await?;
	let machine_ids: Vec<Uuid> = boxes.iter().map(|m| m.id).collect();
	let machine_health = database::issues::machine_health_from_check_state(
		conn,
		&boxes.iter().map(|m| (m.id, m.group_id)).collect::<Vec<_>>(),
	)
	.await?;
	let machine_reports =
		database::reported_detail::MachineReportedDetail::latest_for_machines(conn, &machine_ids)
			.await?;
	let machine_detail = database::reported_detail::MachineReportedDetail::merge_by_machine(
		database::reported_detail::MachineReportedDetail::for_machines(conn, &machine_ids).await?,
	);
	// A window is declared over a machine or a group, and a box is suspended
	// by either.
	// spec: MNT#presentation
	let suspended =
		database::maintenance_windows::MaintenanceWindow::suspended_targets(conn).await?;
	let machines: Vec<GroupMachine> = boxes
		.into_iter()
		.map(|m| GroupMachine {
			up: m.reachability(machine_reports.get(&m.id).copied()),
			health: machine_health.get(&m.id).copied().unwrap_or_default(),
			maintained: suspended.suspends(m.id, m.group_id),
			maintenance_settling: suspended.settling(m.id, m.group_id),
			own_window: suspended.machine_window(m.id),
			// A box's platform is its own reports' or nothing: the fallback
			// through an application's Postgres banner belongs to the
			// application grain, not here.
			platform: machine_detail.get(&m.id).and_then(|d| d.os_platform()),
			environment_rank: m.environment_rank(),
			id: m.id,
			name: m.name,
		})
		.collect();

	Ok((applications, machines))
}

/// Request to create a new server group.
#[derive(Deserialize, ToSchema)]
pub struct ServerGroupsCreateArgs {
	/// Display name for the new group.
	pub name: String,
	/// Free-form notes about the group. Defaults to empty.
	#[serde(default)]
	pub notes: String,
	/// Tags to set on the group, as an object of string keys to string
	/// values. Keys with the reserved `canopy:` prefix cannot be set.
	/// Defaults to empty.
	#[serde(default)]
	pub tags: TagMap,
	/// Optional initial delay, in whole seconds, before an "incident opened"
	/// Slack notification for this group is delivered; an incident that
	/// resolves within the window never notifies. Omit to accept the default.
	#[serde(default)]
	#[schema(value_type = Option<i64>, format = "int64")]
	pub slack_open_delay: Option<database::pg_duration::PgDuration>,
	/// Optional linger window, in whole seconds: how long an incident stays
	/// open after its last failure recovers, so a failure returning within
	/// the window continues the same incident instead of opening (and
	/// notifying about) a new one. Omit to accept the default.
	#[serde(default)]
	#[schema(value_type = Option<i64>, format = "int64")]
	pub slack_close_delay: Option<database::pg_duration::PgDuration>,
}

/// Create a server group.
///
/// Creates a new, empty server group and returns it. Requires the caller to
/// be on the admin allow-list. Responds 400 if the request is invalid.
#[utoipa::path(
	post,
	path = "/create",
	operation_id = "server_groups_create",
	tag = "server_groups",
	security(("tailscale-admin" = [])),
	request_body = ServerGroupsCreateArgs,
	responses(
		(status = 200, body = ServerGroup),
		(status = 400, body = ProblemDetailsSchema),
	),
)]
pub async fn create(
	audit: Audit,
	admin: Caller,
	Json(args): Json<ServerGroupsCreateArgs>,
) -> Result<Json<ServerGroup>> {
	let mut conn = audit.begin().await?;
	let group = ServerGroup::create_by(
		&mut conn,
		NewServerGroup {
			name: args.name,
			notes: args.notes,
			tags: args.tags,
			slack_open_delay: args.slack_open_delay,
			slack_close_delay: args.slack_close_delay,
		},
		Some(Author::operator(&admin.name())),
	)
	.await?;
	audit_notes_change(&mut conn, NotesRecord::Group(group.id), Via::Operator, 0).await?;
	Ok(Json(group))
}

/// Request to update a server group.
#[derive(Deserialize, ToSchema)]
pub struct ServerGroupsUpdateArgs {
	/// Identifier of the group to update.
	pub server_group_id: Uuid,
	/// The fields to change. Any field omitted is left unchanged.
	pub data: PartialServerGroup,
}

/// Update a server group.
///
/// Applies a partial update: only the fields present in `data` (name, notes,
/// tags, Slack notification delay) are changed. Returns the updated group.
/// Requires the caller to be on the admin allow-list. Responds 404 if the
/// group does not exist and 400 if the request is invalid.
#[utoipa::path(
	post,
	path = "/update",
	operation_id = "server_groups_update",
	tag = "server_groups",
	security(("tailscale-admin" = [])),
	request_body = ServerGroupsUpdateArgs,
	responses(
		(status = 200, body = ServerGroup),
		(status = 400, body = ProblemDetailsSchema),
		(status = 404, body = ProblemDetailsSchema),
	),
)]
pub async fn update(
	audit: Audit,
	admin: Caller,
	Json(args): Json<ServerGroupsUpdateArgs>,
) -> Result<Json<ServerGroup>> {
	let mut conn = audit.begin().await?;
	let record = NotesRecord::Group(args.server_group_id);
	let before = notes_log::current(&mut conn, record).await?.revision;
	let group = ServerGroup::update_by(
		&mut conn,
		args.server_group_id,
		args.data,
		Some(Author::operator(&admin.name())),
	)
	.await?;
	audit_notes_change(&mut conn, record, Via::Operator, before).await?;
	Ok(Json(group))
}

/// A group's project details, the PM in charge with the display name Canopy
/// knows for their login.
// spec: GRP#project-details
pub(crate) async fn named_project_details(
	conn: &mut database::diesel_async::AsyncPgConnection,
	group: &ServerGroup,
) -> Result<NamedProjectDetails> {
	let logins: Vec<&str> = group.pm_in_charge.as_deref().into_iter().collect();
	let names = KnownUser::names_ignoring_case(conn, &logins).await?;
	Ok(group.project_details().named(&names))
}

/// Request to set a group's project details.
#[derive(Deserialize, ToSchema)]
pub struct UpdateProjectDetailsArgs {
	/// Identifier of the group.
	pub server_group_id: Uuid,
	/// The group's project details. Each replaces what is held; an absent or
	/// empty one clears it.
	pub details: ProjectDetails,
}

/// Set a group's project details.
///
/// Replaces the group's project, PM in charge and contact on the ground,
/// from the PM level up, on any group. An empty detail is cleared. Responds
/// 400 when the PM in charge doesn't have text either side of an `@`, and 404
/// when the group does not exist. A save that leaves the details as they were
/// records nothing.
// spec: GRP#project-details
#[utoipa::path(
	post,
	path = "/update_project_details",
	operation_id = "server_groups_update_project_details",
	tag = "server_groups",
	security(("tailscale-pm" = [])),
	request_body = UpdateProjectDetailsArgs,
	responses(
		(status = 200, body = NamedProjectDetails),
		(status = 400, body = ProblemDetailsSchema),
		(status = 404, body = ProblemDetailsSchema),
	),
)]
pub async fn update_project_details(
	audit: Audit,
	Json(args): Json<UpdateProjectDetailsArgs>,
) -> Result<Json<NamedProjectDetails>> {
	let mut conn = audit.begin().await?;
	let change =
		ServerGroup::update_project_details(&mut conn, args.server_group_id, args.details).await?;
	if change.is_empty() {
		audit.unchanged();
	} else {
		let group = Record::group(&mut conn, args.server_group_id).await?;
		conn.record(Action::GroupProjectDetailsChanged {
			group,
			project: change.project,
			pm_in_charge: change.pm_in_charge,
			ground_contact: change.ground_contact,
		})
		.await?;
	}
	let group = ServerGroup::get_by_id(&mut conn, args.server_group_id).await?;
	let details = named_project_details(&mut conn, &group).await?;
	Ok(Json(details))
}

/// Someone the project details form suggests for the PM in charge.
// spec: GRP#project-details
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PmCandidate {
	/// Their login, which the PM in charge is set to.
	pub login: String,
	/// Their display name.
	pub name: String,
	/// Their profile picture's address, where one is known.
	pub profile_pic: Option<String>,
}

/// List the people to suggest for a group's PM in charge.
///
/// The people who hold the PM level, through the PM list or a `pm` grant in the
/// tailnet policy, each once by login ignoring case, in order of display name.
/// An administrator is among them only where also on the PM list or granted
/// `pm`. Each is named as the tailnet knows them, else as Canopy last saw them,
/// else by their login. Without a tailnet API configured, or before the policy
/// has been read, the PM list alone gives them.
// spec: GRP#project-details
#[utoipa::path(
	post,
	path = "/pm_candidates",
	operation_id = "server_groups_pm_candidates",
	tag = "server_groups",
	security(("tailscale-pm" = [])),
	responses(
		(status = 200, body = Vec<PmCandidate>),
	),
)]
pub async fn pm_candidates(State(state): State<AppState>) -> Result<Json<Vec<PmCandidate>>> {
	let mut conn = state.db.get().await?;
	// The people to suggest are those who hold Write on projects. Making the
	// people the policy names is the monitor loop's, and the first request each
	// of them makes: this route is graded read-only and records nothing, so it
	// writes nothing.
	// spec: GRP#project-details
	let now = jiff::Timestamp::now();
	let mut pms: std::collections::BTreeSet<String> = Default::default();
	for person in Principal::list_by_kind(&mut conn, PrincipalKind::Person).await? {
		if !person.is_live() {
			continue;
		}
		let capabilities = match &state.tailnet_directory {
			Some(directory) => directory
				.capabilities_by_policy(&person.name)
				.await
				.unwrap_or_default(),
			None => CapabilityValues::default(),
		};
		let effective = EffectivePermissions::of(&mut conn, &person, now, &capabilities).await?;
		if effective.holds(Noun::Projects, Verb::Write)
			&& !effective.holds(Noun::Principals, Verb::Write)
		{
			pms.insert(normalise_login(&person.name));
		}
	}
	let known = KnownUser::all(&mut conn).await?;
	let members = match &state.tailnet_directory {
		Some(directory) => directory.users().await,
		None => Vec::new(),
	};
	Ok(Json(merge_candidates(&pms, known, members)))
}

/// The people to suggest for the PM in charge: each of `pms`, the lowercased
/// logins holding the PM level, named from the tailnet's members and from
/// those who have used Canopy (`known`, least recently updated first).
///
/// Each PM's login is spelled as the tailnet spells it, else as Canopy last
/// saw it. Their name is the tailnet's, Canopy's where the tailnet gives none,
/// and their login where neither does; their picture the tailnet's, Canopy's
/// filling a gap. In order of name, then login, ignoring case.
// spec: GRP#project-details
fn merge_candidates(
	pms: &std::collections::BTreeSet<String>,
	known: Vec<KnownUser>,
	members: Vec<commons_servers::tailnet_directory::TailnetUser>,
) -> Vec<PmCandidate> {
	let known: std::collections::HashMap<String, KnownUser> = known
		.into_iter()
		.map(|known| (normalise_login(&known.login), known))
		.collect();
	let members: std::collections::HashMap<
		String,
		commons_servers::tailnet_directory::TailnetUser,
	> = members
		.into_iter()
		.map(|member| (normalise_login(&member.login), member))
		.collect();

	let named = |name: Option<&str>| {
		name.filter(|name| !name.trim().is_empty())
			.map(str::to_owned)
	};
	let mut candidates: Vec<PmCandidate> = pms
		.iter()
		.map(|pm| {
			let member = members.get(pm);
			let known = known.get(pm);
			let login = member
				.map(|member| member.login.clone())
				.or_else(|| known.map(|known| known.login.clone()))
				.unwrap_or_else(|| pm.clone());
			let name = named(member.map(|member| member.name.as_str()))
				.or_else(|| named(known.map(|known| known.name.as_str())))
				.unwrap_or_else(|| login.clone());
			let profile_pic = member
				.and_then(|member| member.profile_pic.clone())
				.or_else(|| known.and_then(|known| known.profile_pic.clone()));
			PmCandidate {
				login,
				name,
				profile_pic,
			}
		})
		.collect();
	candidates.sort_by_cached_key(|candidate| {
		(
			candidate.name.to_lowercase(),
			candidate.login.to_lowercase(),
		)
	});
	candidates
}

#[cfg(test)]
mod merge_candidates_tests {
	use super::{KnownUser, PmCandidate, merge_candidates};
	use commons_servers::tailnet_directory::TailnetUser;
	use std::collections::BTreeSet;

	fn known(login: &str, name: &str, pic: Option<&str>) -> KnownUser {
		KnownUser {
			login: login.into(),
			name: name.into(),
			profile_pic: pic.map(Into::into),
			created_at: jiff::Timestamp::UNIX_EPOCH,
			updated_at: jiff::Timestamp::UNIX_EPOCH,
		}
	}

	fn member(login: &str, name: &str, pic: Option<&str>) -> TailnetUser {
		TailnetUser {
			login: login.into(),
			name: name.into(),
			profile_pic: pic.map(Into::into),
		}
	}

	fn pms(logins: &[&str]) -> BTreeSet<String> {
		logins.iter().map(|login| login.to_string()).collect()
	}

	fn shown(candidates: &[PmCandidate]) -> Vec<(&str, &str, Option<&str>)> {
		candidates
			.iter()
			.map(|c| (c.login.as_str(), c.name.as_str(), c.profile_pic.as_deref()))
			.collect()
	}

	// spec: GRP#project-details
	#[test]
	fn only_pms_are_suggested() {
		let merged = merge_candidates(
			&pms(&["pat@example.com"]),
			vec![known("sam@example.com", "Sam Canopy", None)],
			vec![
				member("pat@example.com", "Pat Smith", None),
				member("lee@example.com", "Lee Tailnet", None),
			],
		);
		assert_eq!(shown(&merged), [("pat@example.com", "Pat Smith", None)]);
	}

	// spec: GRP#project-details
	#[test]
	fn the_tailnet_names_a_pm_and_canopy_fills_its_gaps() {
		let merged = merge_candidates(
			&pms(&["pat@example.com", "sam@example.com"]),
			vec![
				known("Pat@Example.com", "Pat (old)", Some("canopy-pic")),
				known("sam@example.com", "Sam Canopy", Some("sam-canopy-pic")),
			],
			vec![
				member("pat@example.com", "Pat Smith", None),
				member("SAM@example.com", "", Some("sam-tailnet-pic")),
			],
		);
		assert_eq!(
			shown(&merged),
			[
				("pat@example.com", "Pat Smith", Some("canopy-pic")),
				("SAM@example.com", "Sam Canopy", Some("sam-tailnet-pic")),
			]
		);
	}

	// spec: GRP#project-details
	#[test]
	fn a_pm_the_tailnet_does_not_list_is_named_as_canopy_last_saw_them() {
		let merged = merge_candidates(
			&pms(&["jo@example.com"]),
			vec![
				known("jo@example.com", "Jo Older", None),
				known("Jo@Example.com", "Jo Newer", None),
			],
			vec![],
		);
		assert_eq!(shown(&merged), [("Jo@Example.com", "Jo Newer", None)]);
	}

	// spec: GRP#project-details
	#[test]
	fn a_pm_no_one_names_reads_as_their_login_and_all_sort_by_name() {
		let merged = merge_candidates(
			&pms(&[
				"zed@example.com",
				"nameless@example.com",
				"amy@example.com",
				"new@example.com",
			]),
			vec![known("zed@example.com", "zed", None)],
			vec![
				member("nameless@example.com", " ", None),
				member("amy@example.com", "Amy", None),
			],
		);
		assert_eq!(
			shown(&merged),
			[
				("amy@example.com", "Amy", None),
				("nameless@example.com", "nameless@example.com", None),
				("new@example.com", "new@example.com", None),
				("zed@example.com", "zed", None),
			]
		);
	}
}

/// A group the projects view lists: a live group with a live production
/// environment.
// spec: PRJ#group-entries
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ProjectGroup {
	/// Identifier of the group.
	pub id: Uuid,
	/// The group's name.
	pub name: String,
	/// The group's project details, the PM in charge with the display name
	/// Canopy knows for them.
	pub project_details: NamedProjectDetails,
	/// Whether the caller is the group's PM in charge, matched on their tailnet
	/// login ignoring case, so the view sets the caller's own groups apart.
	// spec: PRJ#listed-groups
	pub yours: bool,
	/// The Tamanu in the group's production environment: its central first,
	/// then each facility in order of name. Empty where the production
	/// environment holds neither.
	pub tamanu: Vec<ProjectTamanu>,
}

/// A production Tamanu central or facility, with the addresses it is reached
/// at.
// spec: PRJ#group-entries
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ProjectTamanu {
	/// Identifier of the application.
	pub application_id: Uuid,
	/// Whether it is a central or a facility.
	pub r#type: ApplicationType,
	/// The application's own name, where an operator gave it one. Without
	/// one it presents as its type.
	pub name: Option<String>,
	/// The machine it runs on, which tells apart facilities sharing a name.
	/// Absent for an application hosted on a cluster.
	pub machine_id: Option<Uuid>,
	/// The name of the machine it runs on. Absent for an application hosted
	/// on a cluster.
	pub machine_name: Option<String>,
	/// Its public address: the application's configured URL, where it has
	/// one.
	pub url: Option<String>,
	/// Its tailnet address: the tailnet name of the device bound to its
	/// machine, to link over HTTPS at that MagicDNS name. Absent for an
	/// application hosted on a cluster, or a machine with no bound device.
	// spec: SVC
	pub tailnet_name: Option<String>,
	/// The addresses sign-in can be chosen beside.
	// spec: TSI#sign-in-offer
	pub sign_in: Vec<super::tamanu_sign_in::SignInOffer>,
}

/// List the fleet's projects.
///
/// Every live group with a live production environment, in order of name,
/// each with its project details, whether the caller is its PM in charge, and
/// its production Tamanu central and facilities.
// spec: PRJ
#[utoipa::path(
	post,
	path = "/projects",
	operation_id = "server_groups_projects",
	tag = "server_groups",
	security(("tailscale-user" = [])),
	responses(
		(status = 200, body = Vec<ProjectGroup>),
	),
)]
pub async fn projects(
	State(state): State<AppState>,
	user: Caller,
) -> Result<Json<Vec<ProjectGroup>>> {
	let mut conn = state.db.get().await?;
	let viewer = user.name().to_lowercase();
	let groups = ServerGroup::with_production_environment(&mut conn).await?;
	let ids: Vec<Uuid> = groups.iter().map(|group| group.id).collect();
	let logins: Vec<&str> = groups
		.iter()
		.filter_map(|group| group.details.pm_in_charge.as_deref())
		.collect();
	let names = KnownUser::names_ignoring_case(&mut conn, &logins).await?;
	let mut tamanu: std::collections::HashMap<Uuid, Vec<ProjectTamanu>> =
		std::collections::HashMap::new();
	let mut found = ServerGroup::production_tamanu(&mut conn, &ids).await?;
	let application_ids: Vec<Uuid> = found.iter().map(|app| app.application_id).collect();
	let mut sign_in = super::tamanu_sign_in::offers(&state, &mut conn, &application_ids).await?;
	// Central first, then facilities by the name each presents, the machine
	// telling apart two sharing one.
	// spec: PRJ#group-entries
	found.sort_by_cached_key(|app| {
		(
			app.r#type != ApplicationType::TamanuCentral,
			app.name
				.clone()
				.unwrap_or_else(|| app.r#type.to_string().replace('-', " "))
				.to_lowercase(),
			app.machine_name.clone().unwrap_or_default().to_lowercase(),
			app.application_id,
		)
	});
	for app in found {
		tamanu.entry(app.group_id).or_default().push(ProjectTamanu {
			application_id: app.application_id,
			r#type: app.r#type,
			name: app.name,
			machine_id: app.machine_id,
			machine_name: app.machine_name,
			url: app.url.map(|url| url.0.to_string()),
			tailnet_name: app.tailnet_name,
			sign_in: sign_in.remove(&app.application_id).unwrap_or_default(),
		});
	}
	Ok(Json(
		groups
			.into_iter()
			.map(|group| ProjectGroup {
				yours: group
					.details
					.pm_in_charge
					.as_deref()
					.is_some_and(|pm| pm.to_lowercase() == viewer),
				project_details: group.details.named(&names),
				tamanu: tamanu.remove(&group.id).unwrap_or_default(),
				id: group.id,
				name: group.name,
			})
			.collect(),
	))
}

/// A group's notes revision log.
///
/// Every change to the group's notes with who made it, how, and when, newest
/// first.
#[utoipa::path(
	post,
	path = "/notes_history",
	operation_id = "server_groups_notes_history",
	tag = "server_groups",
	security(("tailscale-user" = [])),
	request_body = GroupIdArgs,
	responses(
		(status = 200, body = Vec<NotesRevision>),
		(status = 404, body = ProblemDetailsSchema),
	),
)]
pub async fn notes_history(
	State(state): State<AppState>,
	Json(args): Json<GroupIdArgs>,
) -> Result<Json<Vec<NotesRevision>>> {
	let mut conn = state.db_read.get().await?;
	ServerGroup::get_by_id(&mut conn, args.server_group_id).await?;
	Ok(Json(
		notes_log::history(&mut conn, NotesRecord::Group(args.server_group_id)).await?,
	))
}

/// Archive a server group.
///
/// Soft-deletes the group: it disappears from live listings but is kept and
/// can be restored later. Requires the caller to be on the admin allow-list.
/// Responds 409 if the group still has live member applications; move or archive
/// those first.
#[utoipa::path(
	post,
	path = "/delete",
	operation_id = "server_groups_delete",
	tag = "server_groups",
	security(("tailscale-admin" = [])),
	request_body = GroupIdArgs,
	responses(
		(status = 200),
		(status = 409, body = ProblemDetailsSchema),
	),
)]
pub async fn delete(
	State(state): State<AppState>,
	Json(args): Json<GroupIdArgs>,
) -> Result<Json<()>> {
	let mut conn = state.db.get().await?;
	ServerGroup::soft_delete(&mut conn, args.server_group_id).await?;
	Ok(Json(()))
}

/// Restore an archived server group.
///
/// Un-archives a previously deleted group so it reappears in live listings.
/// Requires the caller to be on the admin allow-list. Responds 404 if the
/// group does not exist.
#[utoipa::path(
	post,
	path = "/restore",
	operation_id = "server_groups_restore",
	tag = "server_groups",
	security(("tailscale-admin" = [])),
	request_body = GroupIdArgs,
	responses(
		(status = 200),
		(status = 404, body = ProblemDetailsSchema),
	),
)]
pub async fn restore(
	State(state): State<AppState>,
	Json(args): Json<GroupIdArgs>,
) -> Result<Json<()>> {
	let mut conn = state.db.get().await?;
	ServerGroup::restore(&mut conn, args.server_group_id).await?;
	Ok(Json(()))
}

/// List archived server groups.
///
/// Returns every group that has been archived (soft-deleted) and can be
/// restored. The request body is ignored; send an empty JSON object.
#[utoipa::path(
	post,
	path = "/list_archived",
	operation_id = "server_groups_list_archived",
	tag = "server_groups",
	security(("tailscale-user" = [])),
	responses(
		(status = 200, body = Vec<ServerGroup>),
	),
)]
pub async fn list_archived(
	State(state): State<AppState>,
	_body: Json<serde_json::Value>,
) -> Result<Json<Vec<ServerGroup>>> {
	let mut conn = state.db.get().await?;
	let groups = ServerGroup::list_archived(&mut conn).await?;
	Ok(Json(groups))
}

/// Search terms for finding server groups.
#[derive(Deserialize, ToSchema)]
pub struct ServerGroupsSearchArgs {
	/// Free-text search query.
	pub query: String,
}

/// Search live server groups.
///
/// Returns non-archived groups matching the free-text query.
#[utoipa::path(
	post,
	path = "/search",
	operation_id = "server_groups_search",
	tag = "server_groups",
	security(("tailscale-user" = [])),
	request_body = ServerGroupsSearchArgs,
	responses(
		(status = 200, body = Vec<ServerGroup>),
	),
)]
pub async fn search(
	State(state): State<AppState>,
	Json(args): Json<ServerGroupsSearchArgs>,
) -> Result<Json<Vec<ServerGroup>>> {
	let mut conn = state.db.get().await?;
	// The group picker shows a short list to choose from.
	let groups = ServerGroup::search(&mut conn, &args.query, GroupMatch::Name, Some(50))
		.await?
		.groups;
	Ok(Json(groups))
}
