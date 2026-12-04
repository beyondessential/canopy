//! Tailnet grants and machine grants: roles given to everyone who meets a
//! condition.
//!
//! Spec: `ACCGRT`.

use std::collections::HashMap;

use axum::{Json, extract::State};
use canopy_utoipa_axum::{router::OpenApiRouter, routes};
use commons_errors::{ProblemDetailsSchema, Result};
use commons_servers::{
	access::Caller,
	audit::Audit,
	tailnet_directory::{CANOPY_CAP, CANOPY_SERVICE_TAG, ConferringSource},
};
use database::{
	access::{
		effective::HeldHow,
		grants::{
			CapabilityOperator, CapabilityValues, Grant, GrantCondition, GrantOrigin,
			MachineCondition,
		},
		principals::PrincipalKind,
		roles::Role,
	},
	audit::{Action, Record, RecordKind},
};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;
use uuid::Uuid;

use super::principals::sweep;
use crate::{access_guard::AccessGuard, state::AppState};

pub fn routes() -> OpenApiRouter<AppState> {
	OpenApiRouter::new()
		.routes(routes!(read_only, silent, needs(Grants: Read): list))
		.routes(routes!(read_only, silent, needs(Grants: Read): tailnet_policy))
		.routes(routes!(danger(issues), audit(GrantCreated), needs(Grants: Write): create))
		.routes(
			routes!(danger(issues, invalidates), audit(GrantEdited), needs(Grants: Write): update),
		)
		.routes(routes!(danger(invalidates), audit(GrantSuspended), needs(Grants: Write): suspend))
		.routes(routes!(danger(issues), audit(GrantResumed), needs(Grants: Write): resume))
		.routes(
			routes!(danger(irreversible, invalidates), audit(GrantDeleted), needs(Grants: Write): delete),
		)
}

/// A grant's condition as the API carries it.
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ConditionView {
	/// None: the default case, covering every principal of its kind.
	Default,
	/// A key of the Canopy capability value that equals, or contains, a value.
	Tailnet {
		key: String,
		operator: CapabilityOperator,
		#[schema(value_type = Object)]
		value: Value,
	},
	/// A field of a machine that equals a value.
	Machine { condition: MachineCondition },
}

impl From<&GrantCondition> for ConditionView {
	fn from(condition: &GrantCondition) -> Self {
		match condition {
			GrantCondition::Default => Self::Default,
			GrantCondition::Tailnet {
				key,
				operator,
				value,
			} => Self::Tailnet {
				key: key.clone(),
				operator: *operator,
				value: value.clone(),
			},
			GrantCondition::Machine(condition) => Self::Machine {
				condition: condition.clone(),
			},
		}
	}
}

impl From<ConditionView> for GrantCondition {
	fn from(view: ConditionView) -> Self {
		match view {
			ConditionView::Default => Self::Default,
			ConditionView::Tailnet {
				key,
				operator,
				value,
			} => Self::Tailnet {
				key,
				operator,
				value,
			},
			ConditionView::Machine { condition } => Self::Machine(condition),
		}
	}
}

fn describe(condition: &GrantCondition) -> String {
	match condition {
		GrantCondition::Default => "default case".into(),
		GrantCondition::Tailnet {
			key,
			operator,
			value,
		} => format!("{key} {operator} {value}"),
		GrantCondition::Machine(condition) => serde_json::to_string(condition).unwrap_or_default(),
	}
}

fn grant_record(grant: &Grant) -> Record {
	Record::new(
		RecordKind::Grant,
		grant.id,
		grant
			.name
			.clone()
			.unwrap_or_else(|| format!("{} default case", grant.origin)),
	)
}

/// A grant as the pages present it.
#[derive(Serialize, ToSchema)]
pub struct GrantView {
	/// The grant's identifier.
	pub id: Uuid,
	/// Whom the grant gives roles to.
	pub origin: GrantOrigin,
	/// `None` for the default case.
	pub name: Option<String>,
	/// Whether this is the default case of its kind.
	pub is_default: bool,
	/// The condition a principal meets to be covered.
	pub condition: ConditionView,
	/// The roles the grant gives.
	pub role_ids: Vec<Uuid>,
	/// The names of the roles the grant gives.
	pub role_names: Vec<String>,
	/// When it was suspended, if it is.
	#[schema(value_type = Option<String>)]
	pub suspended_at: Option<Timestamp>,
	/// Who suspended it.
	pub suspended_by: Option<String>,
	/// Why it was suspended.
	pub suspended_reason: Option<String>,
	/// When a request last used the grant.
	#[schema(value_type = Option<String>)]
	pub last_used_at: Option<Timestamp>,
	/// How many principals hold roles through it.
	pub holders: usize,
}

async fn holders_by_grant(
	conn: &mut database::diesel_async::AsyncPgConnection,
	state: &AppState,
	origin: GrantOrigin,
) -> Result<HashMap<Uuid, usize>> {
	let kind = match origin {
		GrantOrigin::Tailnet => PrincipalKind::Person,
		GrantOrigin::Machine => PrincipalKind::Machine,
	};
	let mut counts = HashMap::<Uuid, usize>::new();
	for (_, effective) in sweep(conn, state, &[kind]).await? {
		let mut seen = std::collections::HashSet::new();
		for held in effective.roles {
			if let HeldHow::Grant { grant_id, .. } = held.how
				&& seen.insert(grant_id)
			{
				*counts.entry(grant_id).or_default() += 1;
			}
		}
	}
	Ok(counts)
}

async fn view(
	conn: &mut database::diesel_async::AsyncPgConnection,
	grant: Grant,
	roles: &HashMap<Uuid, String>,
	holders: usize,
) -> Result<GrantView> {
	let role_ids = Grant::role_ids(conn, grant.id).await?;
	Ok(viewed(grant, role_ids, roles, holders))
}

/// A grant as the page reads it, its roles already in hand.
fn viewed(
	grant: Grant,
	role_ids: Vec<Uuid>,
	roles: &HashMap<Uuid, String>,
	holders: usize,
) -> GrantView {
	GrantView {
		role_names: role_ids
			.iter()
			.filter_map(|id| roles.get(id).cloned())
			.collect(),
		role_ids,
		condition: ConditionView::from(&grant.condition),
		is_default: grant.is_default(),
		id: grant.id,
		origin: grant.origin,
		name: grant.name,
		suspended_at: grant.suspended_at,
		suspended_by: grant.suspended_by,
		suspended_reason: grant.suspended_reason,
		last_used_at: grant.last_used_at,
		holders,
	}
}

/// Which kind of grant.
#[derive(Deserialize, ToSchema)]
pub struct OriginArgs {
	/// Which kind of grant.
	pub origin: GrantOrigin,
}

/// List the grants of one kind, the default case last.
///
/// Requires Read on grants.
#[utoipa::path(
	post,
	path = "/list",
	operation_id = "grants_list",
	tag = "access",
	security(("tailscale-user" = [])),
	request_body = OriginArgs,
	responses((status = 200, body = Vec<GrantView>)),
)]
pub async fn list(
	State(state): State<AppState>,
	Json(args): Json<OriginArgs>,
) -> Result<Json<Vec<GrantView>>> {
	let mut conn = state.db_read.get().await?;
	let roles: HashMap<Uuid, String> = Role::list(&mut conn)
		.await?
		.into_iter()
		.map(|role| (role.id, role.name))
		.collect();
	let holders = holders_by_grant(&mut conn, &state, args.origin).await?;
	let grants = Grant::list(&mut conn, args.origin).await?;
	// Every grant's roles in one read, not one read per grant.
	let ids: Vec<Uuid> = grants.iter().map(|grant| grant.id).collect();
	let mut role_ids: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
	for (grant, role) in Grant::roles_of(&mut conn, &ids).await? {
		role_ids.entry(grant).or_default().push(role);
	}
	Ok(Json(
		grants
			.into_iter()
			.map(|grant| {
				let count = holders.get(&grant.id).copied().unwrap_or(0);
				let held = role_ids.remove(&grant.id).unwrap_or_default();
				viewed(grant, held, &roles, count)
			})
			.collect(),
	))
}

/// A value the tailnet policy gives that no tailnet grant's condition meets.
#[derive(Serialize, ToSchema)]
pub struct UncoveredValue {
	/// The key of the Canopy capability value.
	pub key: String,
	/// The value the key holds.
	#[schema(value_type = Object)]
	pub value: Value,
	/// The sources of the policy grant that gives it.
	pub sources: Vec<ConferringSource>,
}

/// The sources the policy writes for the policy grants a tailnet grant covers.
#[derive(Serialize, ToSchema)]
pub struct GrantSources {
	/// The tailnet grant.
	pub grant_id: Uuid,
	/// The sources the policy writes for the policy grants the grant covers.
	pub sources: Vec<ConferringSource>,
}

/// What the tailnet policy gives on Canopy, for the tailnet grants page.
#[derive(Serialize, ToSchema)]
pub struct TailnetPolicyView {
	/// The capability the policy grants Canopy values under.
	pub capability: &'static str,
	/// The destination those policy grants name.
	pub destination: &'static str,
	/// Whether Canopy is configured to read the policy.
	pub configured: bool,
	/// When the policy was last read, if it has been.
	#[schema(value_type = Option<String>)]
	pub read_at: Option<Timestamp>,
	/// For each tailnet grant, the sources of the policy grants it covers.
	pub sources: Vec<GrantSources>,
	/// The keys and values the policy gives that meet no grant's condition,
	/// leaving out `home` and `priority`.
	pub uncovered: Vec<UncoveredValue>,
}

/// What the tailnet policy gives on Canopy, against the tailnet grants.
///
/// Requires Read on grants.
#[utoipa::path(
	post,
	path = "/tailnet_policy",
	operation_id = "grants_tailnet_policy",
	tag = "access",
	security(("tailscale-user" = [])),
	request_body = super::principals::EmptyArgs,
	responses((status = 200, body = TailnetPolicyView)),
)]
pub async fn tailnet_policy(
	State(state): State<AppState>,
	_args: Json<super::principals::EmptyArgs>,
) -> Result<Json<TailnetPolicyView>> {
	let mut conn = state.db_read.get().await?;
	let grants = Grant::list(&mut conn, GrantOrigin::Tailnet).await?;
	let summary = match &state.tailnet_directory {
		Some(directory) => Some(directory.policy_summary().await),
		None => None,
	};

	let mut sources: HashMap<Uuid, Vec<ConferringSource>> = HashMap::new();
	let mut uncovered = Vec::new();
	if let Some(summary) = &summary {
		for policy_value in &summary.values {
			for (key, value) in &policy_value.value {
				if database::access::grants::HOMEPAGE_KEYS.contains(&key.as_str()) {
					continue;
				}
				let single =
					CapabilityValues(vec![[(key.clone(), value.clone())].into_iter().collect()]);
				let mut met = false;
				for grant in grants.iter().filter(|grant| !grant.is_default()) {
					if grant.condition.met_by_capabilities(&single) {
						met = true;
						let entry = sources.entry(grant.id).or_default();
						for source in &policy_value.sources {
							if !entry.iter().any(|known| known.source == source.source) {
								entry.push(source.clone());
							}
						}
					}
				}
				if !met {
					uncovered.push(UncoveredValue {
						key: key.clone(),
						value: value.clone(),
						sources: policy_value.sources.clone(),
					});
				}
			}
		}
	}
	Ok(Json(TailnetPolicyView {
		capability: CANOPY_CAP,
		destination: CANOPY_SERVICE_TAG,
		configured: summary.is_some(),
		read_at: summary.and_then(|summary| summary.read_at),
		sources: sources
			.into_iter()
			.map(|(grant_id, sources)| GrantSources { grant_id, sources })
			.collect(),
		uncovered,
	}))
}

/// A grant to make.
#[derive(Deserialize, ToSchema)]
pub struct CreateGrantArgs {
	/// Whom the grant gives roles to: people by the tailnet policy, or machines by their fields.
	pub origin: GrantOrigin,
	/// The name of the grant, unique among the grants of its kind ignoring case.
	pub name: String,
	/// The condition a principal meets to be covered.
	pub condition: ConditionView,
	/// The roles the grant gives.
	pub role_ids: Vec<Uuid>,
}

/// The names of `ids`, in the order given, in one read. A role the id does not
/// name is left out, as reading each on its own would have failed on.
async fn role_names(
	conn: &mut database::diesel_async::AsyncPgConnection,
	ids: &[Uuid],
) -> Result<Vec<String>> {
	let by_id: HashMap<Uuid, String> = Role::named_by_id(conn, ids).await?;
	Ok(ids.iter().filter_map(|id| by_id.get(id).cloned()).collect())
}

/// Create a grant.
///
/// Requires Write on grants. Responds 409 if another grant of its kind has the
/// name, ignoring case.
#[utoipa::path(
	post,
	path = "/create",
	operation_id = "grants_create",
	tag = "access",
	security(("tailscale-admin" = [])),
	request_body = CreateGrantArgs,
	responses((status = 200, body = GrantView), (status = 400, body = ProblemDetailsSchema), (status = 409, body = ProblemDetailsSchema)),
)]
pub async fn create(audit: Audit, Json(args): Json<CreateGrantArgs>) -> Result<Json<GrantView>> {
	let condition = GrantCondition::from(args.condition);
	let mut conn = audit.begin().await?;
	let roles = role_names(&mut conn, &args.role_ids).await?;
	let grant = Grant::create(
		&mut conn,
		args.origin,
		&args.name,
		&condition,
		&args.role_ids,
	)
	.await?;
	conn.record(Action::GrantCreated {
		grant: grant_record(&grant),
		origin: grant.origin.to_string(),
		condition: describe(&condition),
		roles: roles.clone(),
	})
	.await?;
	let all: HashMap<Uuid, String> = Role::list(&mut conn)
		.await?
		.into_iter()
		.map(|role| (role.id, role.name))
		.collect();
	Ok(Json(view(&mut conn, grant, &all, 0).await?))
}

/// A grant's new name, condition and roles. A default case takes its roles
/// alone.
#[derive(Deserialize, ToSchema)]
pub struct UpdateGrantArgs {
	/// The grant to edit.
	pub id: Uuid,
	/// The grant's new name; omitted for a default case.
	pub name: Option<String>,
	/// The grant's new condition; omitted for a default case.
	pub condition: Option<ConditionView>,
	/// The roles the grant gives.
	pub role_ids: Vec<Uuid>,
	/// Whether the caller confirms losing the permissions the change takes from them.
	#[serde(default)]
	pub confirmed: bool,
}

/// Edit a grant.
///
/// Requires Write on grants. Responds 409 where it would leave nobody able to
/// edit principals and roles, or take a permission from the caller who has not
/// confirmed losing it.
#[utoipa::path(
	post,
	path = "/update",
	operation_id = "grants_update",
	tag = "access",
	security(("tailscale-admin" = [])),
	request_body = UpdateGrantArgs,
	responses((status = 200, body = GrantView), (status = 400, body = ProblemDetailsSchema), (status = 409, body = ProblemDetailsSchema)),
)]
pub async fn update(
	State(state): State<AppState>,
	audit: Audit,
	caller: Caller,
	Json(args): Json<UpdateGrantArgs>,
) -> Result<Json<GrantView>> {
	let condition = args.condition.map(GrantCondition::from);
	let mut conn = audit.begin().await?;
	let guard = AccessGuard::begin(&mut conn, state.tailnet_directory.as_ref(), &caller).await?;
	let roles = role_names(&mut conn, &args.role_ids).await?;
	let grant = Grant::edit(
		&mut conn,
		args.id,
		args.name.as_deref(),
		condition.as_ref(),
		&args.role_ids,
	)
	.await?;
	guard.finish(&mut conn, args.confirmed).await?;
	conn.record(Action::GrantEdited {
		grant: grant_record(&grant),
		origin: grant.origin.to_string(),
		condition: describe(&grant.condition),
		roles,
	})
	.await?;
	let all: HashMap<Uuid, String> = Role::list(&mut conn)
		.await?
		.into_iter()
		.map(|role| (role.id, role.name))
		.collect();
	Ok(Json(view(&mut conn, grant, &all, 0).await?))
}

/// A grant to suspend.
#[derive(Deserialize, ToSchema)]
pub struct SuspendGrantArgs {
	/// The grant to suspend.
	pub id: Uuid,
	/// Why it is suspended.
	pub reason: String,
	/// Whether the caller confirms losing the permissions the change takes from them.
	#[serde(default)]
	pub confirmed: bool,
}

/// Suspend a grant, ending every holding through it from the next request.
///
/// Requires Write on grants.
#[utoipa::path(
	post,
	path = "/suspend",
	operation_id = "grants_suspend",
	tag = "access",
	security(("tailscale-admin" = [])),
	request_body = SuspendGrantArgs,
	responses((status = 200, body = ()), (status = 409, body = ProblemDetailsSchema)),
)]
pub async fn suspend(
	State(state): State<AppState>,
	audit: Audit,
	caller: Caller,
	Json(args): Json<SuspendGrantArgs>,
) -> Result<Json<()>> {
	let mut conn = audit.begin().await?;
	let guard = AccessGuard::begin(&mut conn, state.tailnet_directory.as_ref(), &caller).await?;
	let grant = Grant::suspend(&mut conn, args.id, caller.name(), &args.reason).await?;
	guard.finish(&mut conn, args.confirmed).await?;
	conn.record(Action::GrantSuspended {
		grant: grant_record(&grant),
		reason: args.reason.trim().to_owned(),
	})
	.await?;
	Ok(Json(()))
}

/// Which grant.
#[derive(Deserialize, ToSchema)]
pub struct GrantIdArgs {
	/// The grant.
	pub id: Uuid,
}

/// Resume a suspended grant.
///
/// Requires Write on grants.
#[utoipa::path(
	post,
	path = "/resume",
	operation_id = "grants_resume",
	tag = "access",
	security(("tailscale-admin" = [])),
	request_body = GrantIdArgs,
	responses((status = 200, body = ())),
)]
pub async fn resume(audit: Audit, Json(args): Json<GrantIdArgs>) -> Result<Json<()>> {
	let mut conn = audit.begin().await?;
	let grant = Grant::resume(&mut conn, args.id).await?;
	conn.record(Action::GrantResumed {
		grant: grant_record(&grant),
	})
	.await?;
	Ok(Json(()))
}

/// A grant to delete.
#[derive(Deserialize, ToSchema)]
pub struct DeleteGrantArgs {
	/// The grant to delete.
	pub id: Uuid,
	/// Whether the caller confirms losing the permissions the change takes from them.
	#[serde(default)]
	pub confirmed: bool,
}

/// Delete a grant. A default case cannot be deleted.
///
/// Requires Write on grants.
#[utoipa::path(
	post,
	path = "/delete",
	operation_id = "grants_delete",
	tag = "access",
	security(("tailscale-admin" = [])),
	request_body = DeleteGrantArgs,
	responses((status = 200, body = ()), (status = 400, body = ProblemDetailsSchema), (status = 409, body = ProblemDetailsSchema)),
)]
pub async fn delete(
	State(state): State<AppState>,
	audit: Audit,
	caller: Caller,
	Json(args): Json<DeleteGrantArgs>,
) -> Result<Json<()>> {
	let mut conn = audit.begin().await?;
	let guard = AccessGuard::begin(&mut conn, state.tailnet_directory.as_ref(), &caller).await?;
	let (grant, role_ids) = Grant::delete(&mut conn, args.id).await?;
	guard.finish(&mut conn, args.confirmed).await?;
	let roles = role_names(&mut conn, &role_ids).await.unwrap_or_default();
	conn.record(Action::GrantDeleted {
		grant: grant_record(&grant),
		origin: grant.origin.to_string(),
		roles,
	})
	.await?;
	Ok(Json(()))
}
