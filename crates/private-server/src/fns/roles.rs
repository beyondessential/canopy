//! Roles: named sets of permissions, and who holds each.
//!
//! Spec: `ACCROL#roles`.

use std::collections::BTreeSet;

use axum::{Json, extract::State};
use canopy_utoipa_axum::{router::OpenApiRouter, routes};
use commons_errors::{AppError, ProblemDetailsSchema, Result};
use commons_servers::{access::Caller, audit::Audit};
use database::{
	access::{
		catalogue::{Noun, Permission, Section, Verb},
		effective::{EffectivePermissions, HeldHow},
		principals::{Principal, PrincipalKind},
		roles::Role,
	},
	audit::{Action, Record, RecordKind},
};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use super::principals::{EmptyArgs, capabilities_of};
use crate::{access_guard::AccessGuard, state::AppState};

pub fn routes() -> OpenApiRouter<AppState> {
	OpenApiRouter::new()
		.routes(routes!(read_only, silent, needs(Roles: Read): catalogue))
		.routes(routes!(read_only, silent, needs(Roles: Read): list))
		.routes(routes!(read_only, silent, needs(Roles: Read): get))
		.routes(routes!(write, audit(RoleCreated), needs(Roles: Write): create))
		.routes(
			routes!(danger(issues, invalidates), audit(RoleEdited), needs(Roles: Write): update),
		)
		.routes(routes!(danger(invalidates), audit(RoleSuspended), needs(Roles: Write): suspend))
		.routes(routes!(danger(issues), audit(RoleResumed), needs(Roles: Write): resume))
		.routes(
			routes!(danger(irreversible, invalidates), audit(RoleDeleted), needs(Roles: Write): delete),
		)
}

fn role_record(role: &Role) -> Record {
	Record::new(RecordKind::Role, role.id, &role.name)
}

fn describe(permissions: &BTreeSet<Permission>) -> Vec<String> {
	permissions.iter().map(ToString::to_string).collect()
}

fn checked(permissions: Vec<Permission>) -> Result<BTreeSet<Permission>> {
	permissions
		.into_iter()
		.map(|permission| {
			Permission::new(permission.noun, permission.verb).ok_or_else(|| {
				AppError::BadRequest(format!(
					"{} does not accept {}",
					permission.noun.label(),
					permission.verb
				))
			})
		})
		.collect()
}

/// A principal holding a role, and how.
#[derive(Serialize, ToSchema)]
pub struct Member {
	/// The principal.
	pub principal_id: Uuid,
	/// The principal's name.
	pub name: String,
	/// What the principal is.
	pub kind: PrincipalKind,
	/// Whether the principal is suspended.
	pub suspended: bool,
	#[serde(flatten)]
	pub how: HeldHow,
}

/// Every principal that holds `role`, live holding or not of a suspended
/// principal, and how.
async fn members_of(
	conn: &mut database::diesel_async::AsyncPgConnection,
	state: &AppState,
	role: Uuid,
) -> Result<Vec<Member>> {
	let now = Timestamp::now();
	let mut members = Vec::new();
	for kind in [
		PrincipalKind::Person,
		PrincipalKind::Machine,
		PrincipalKind::Service,
		PrincipalKind::CiWorkflow,
		PrincipalKind::FleetQueryAgent,
	] {
		for principal in Principal::list_by_kind(conn, kind).await? {
			let capabilities = capabilities_of(state, &principal).await;
			let effective = EffectivePermissions::of(conn, &principal, now, &capabilities).await?;
			for held in effective
				.roles
				.into_iter()
				.filter(|held| held.role_id == role)
			{
				members.push(Member {
					principal_id: principal.id,
					name: principal.name.clone(),
					kind: principal.kind,
					suspended: !principal.is_live(),
					how: held.how,
				});
			}
		}
	}
	Ok(members)
}

/// A noun of the catalogue, as the role matrix presents it.
#[derive(Serialize, ToSchema)]
pub struct NounInfo {
	/// The noun.
	pub noun: Noun,
	/// What the noun is called.
	pub label: &'static str,
	/// The section of the catalogue it is in.
	pub section: Section,
	/// What the section is called.
	pub section_label: &'static str,
	/// The verbs the noun accepts.
	pub verbs: Vec<Verb>,
}

/// The catalogue of nouns a permission is a verb on, in order.
///
/// Requires Read on roles.
#[utoipa::path(
	post,
	path = "/catalogue",
	operation_id = "roles_catalogue",
	tag = "access",
	security(("tailscale-user" = [])),
	request_body = EmptyArgs,
	responses((status = 200, body = Vec<NounInfo>)),
)]
pub async fn catalogue(_args: Json<EmptyArgs>) -> Json<Vec<NounInfo>> {
	Json(
		Noun::ALL
			.iter()
			.map(|noun| NounInfo {
				noun: *noun,
				label: noun.label(),
				section: noun.section(),
				section_label: noun.section().label(),
				verbs: noun.verbs().collect(),
			})
			.collect(),
	)
}

/// A role as the list presents it.
#[derive(Serialize, ToSchema)]
pub struct RoleRow {
	/// The role.
	pub role: Role,
	/// The permissions the role holds.
	pub permissions: Vec<Permission>,
	/// How many principals hold it directly.
	pub direct: usize,
	/// How many principals hold it through a grant.
	pub through_grants: usize,
}

/// List the roles.
///
/// Requires Read on roles.
#[utoipa::path(
	post,
	path = "/list",
	operation_id = "roles_list",
	tag = "access",
	security(("tailscale-user" = [])),
	request_body = EmptyArgs,
	responses((status = 200, body = Vec<RoleRow>)),
)]
pub async fn list(
	State(state): State<AppState>,
	_args: Json<EmptyArgs>,
) -> Result<Json<Vec<RoleRow>>> {
	let mut conn = state.db_read.get().await?;
	let roles = Role::list(&mut conn).await?;
	let ids: Vec<Uuid> = roles.iter().map(|role| role.id).collect();
	let mut stored = Role::permissions_of(&mut conn, &ids).await?;

	let now = Timestamp::now();
	let mut direct = std::collections::HashMap::<Uuid, usize>::new();
	let mut granted = std::collections::HashMap::<Uuid, usize>::new();
	for kind in [
		PrincipalKind::Person,
		PrincipalKind::Machine,
		PrincipalKind::Service,
		PrincipalKind::CiWorkflow,
		PrincipalKind::FleetQueryAgent,
	] {
		for principal in Principal::list_by_kind(&mut conn, kind).await? {
			let capabilities = capabilities_of(&state, &principal).await;
			let effective =
				EffectivePermissions::of(&mut conn, &principal, now, &capabilities).await?;
			for held in effective.roles {
				let counts = match held.how {
					HeldHow::Direct { .. } => &mut direct,
					HeldHow::Grant { .. } => &mut granted,
				};
				*counts.entry(held.role_id).or_default() += 1;
			}
		}
	}
	Ok(Json(
		roles
			.into_iter()
			.map(|role| RoleRow {
				permissions: stored
					.remove(&role.id)
					.unwrap_or_default()
					.into_iter()
					.collect(),
				direct: direct.get(&role.id).copied().unwrap_or(0),
				through_grants: granted.get(&role.id).copied().unwrap_or(0),
				role,
			})
			.collect(),
	))
}

/// Which role.
#[derive(Deserialize, ToSchema)]
pub struct RoleIdArgs {
	/// The role.
	pub id: Uuid,
}

/// A role's page.
#[derive(Serialize, ToSchema)]
pub struct RoleDetail {
	/// The role.
	pub role: Role,
	/// The permissions the role holds.
	pub permissions: Vec<Permission>,
	/// The principals that hold the role, and how.
	pub members: Vec<Member>,
}

/// One role, with its permissions and its members.
///
/// Requires Read on roles.
#[utoipa::path(
	post,
	path = "/get",
	operation_id = "roles_get",
	tag = "access",
	security(("tailscale-user" = [])),
	request_body = RoleIdArgs,
	responses((status = 200, body = RoleDetail), (status = 404, body = ProblemDetailsSchema)),
)]
pub async fn get(
	State(state): State<AppState>,
	Json(args): Json<RoleIdArgs>,
) -> Result<Json<RoleDetail>> {
	let mut conn = state.db_read.get().await?;
	let role = Role::get(&mut conn, args.id).await?;
	let permissions = Role::permissions_of(&mut conn, &[role.id])
		.await?
		.remove(&role.id)
		.unwrap_or_default()
		.into_iter()
		.collect();
	let members = members_of(&mut conn, &state, role.id).await?;
	Ok(Json(RoleDetail {
		role,
		permissions,
		members,
	}))
}

/// A role to make.
#[derive(Deserialize, ToSchema)]
pub struct CreateRoleArgs {
	/// The name of the role, unique among roles ignoring case.
	pub name: String,
	/// The permissions the role holds.
	pub permissions: Vec<Permission>,
}

/// Create a role.
///
/// Requires Write on roles. Responds 409 if another role has the name, ignoring
/// case.
#[utoipa::path(
	post,
	path = "/create",
	operation_id = "roles_create",
	tag = "access",
	security(("tailscale-admin" = [])),
	request_body = CreateRoleArgs,
	responses((status = 200, body = Role), (status = 400, body = ProblemDetailsSchema), (status = 409, body = ProblemDetailsSchema)),
)]
pub async fn create(audit: Audit, Json(args): Json<CreateRoleArgs>) -> Result<Json<Role>> {
	let permissions = checked(args.permissions)?;
	let mut conn = audit.begin().await?;
	let role = Role::create(&mut conn, &args.name, &permissions).await?;
	conn.record(Action::RoleCreated {
		role: role_record(&role),
		permissions: describe(&permissions),
	})
	.await?;
	Ok(Json(role))
}

/// A role's new name and permissions.
#[derive(Deserialize, ToSchema)]
pub struct UpdateRoleArgs {
	/// The role to edit.
	pub id: Uuid,
	/// The role's new name.
	pub name: String,
	/// The permissions the role holds.
	pub permissions: Vec<Permission>,
	/// Whether the caller confirms losing the permissions the change takes from them.
	#[serde(default)]
	pub confirmed: bool,
}

/// Edit a role's name and permissions.
///
/// Requires Write on roles. Responds 409 where it would leave nobody able to
/// edit principals and roles, or take a permission from the caller who has not
/// confirmed losing it.
#[utoipa::path(
	post,
	path = "/update",
	operation_id = "roles_update",
	tag = "access",
	security(("tailscale-admin" = [])),
	request_body = UpdateRoleArgs,
	responses((status = 200, body = Role), (status = 409, body = ProblemDetailsSchema)),
)]
pub async fn update(
	State(state): State<AppState>,
	audit: Audit,
	caller: Caller,
	Json(args): Json<UpdateRoleArgs>,
) -> Result<Json<Role>> {
	let permissions = checked(args.permissions)?;
	let mut conn = audit.begin().await?;
	let guard = AccessGuard::begin(&mut conn, state.tailnet_directory.as_ref(), &caller).await?;
	let (role, before) = Role::edit(&mut conn, args.id, &args.name, &permissions).await?;
	guard.finish(&mut conn, args.confirmed).await?;
	conn.record(Action::RoleEdited {
		role: role_record(&role),
		before: describe(&before),
		after: describe(&permissions),
	})
	.await?;
	Ok(Json(role))
}

/// A role to suspend.
#[derive(Deserialize, ToSchema)]
pub struct SuspendRoleArgs {
	/// The role to suspend.
	pub id: Uuid,
	/// Why it is suspended.
	pub reason: String,
	/// Whether the caller confirms losing the permissions the change takes from them.
	#[serde(default)]
	pub confirmed: bool,
}

/// Suspend a role, withholding its permissions from every member.
///
/// Requires Write on roles.
#[utoipa::path(
	post,
	path = "/suspend",
	operation_id = "roles_suspend",
	tag = "access",
	security(("tailscale-admin" = [])),
	request_body = SuspendRoleArgs,
	responses((status = 200, body = Role), (status = 409, body = ProblemDetailsSchema)),
)]
pub async fn suspend(
	State(state): State<AppState>,
	audit: Audit,
	caller: Caller,
	Json(args): Json<SuspendRoleArgs>,
) -> Result<Json<Role>> {
	let mut conn = audit.begin().await?;
	let guard = AccessGuard::begin(&mut conn, state.tailnet_directory.as_ref(), &caller).await?;
	let role = Role::suspend(&mut conn, args.id, caller.name(), &args.reason).await?;
	guard.finish(&mut conn, args.confirmed).await?;
	conn.record(Action::RoleSuspended {
		role: role_record(&role),
		reason: args.reason.trim().to_owned(),
	})
	.await?;
	Ok(Json(role))
}

/// Resume a suspended role.
///
/// Requires Write on roles.
#[utoipa::path(
	post,
	path = "/resume",
	operation_id = "roles_resume",
	tag = "access",
	security(("tailscale-admin" = [])),
	request_body = RoleIdArgs,
	responses((status = 200, body = Role)),
)]
pub async fn resume(audit: Audit, Json(args): Json<RoleIdArgs>) -> Result<Json<Role>> {
	let mut conn = audit.begin().await?;
	let role = Role::resume(&mut conn, args.id).await?;
	conn.record(Action::RoleResumed {
		role: role_record(&role),
	})
	.await?;
	Ok(Json(role))
}

/// A role to delete.
#[derive(Deserialize, ToSchema)]
pub struct DeleteRoleArgs {
	/// The role to delete.
	pub id: Uuid,
	/// Whether the caller confirms losing the permissions the change takes from them.
	#[serde(default)]
	pub confirmed: bool,
}

/// Delete a role, ending every holding of it and removing it from every grant
/// that gives it.
///
/// Requires Write on roles.
#[utoipa::path(
	post,
	path = "/delete",
	operation_id = "roles_delete",
	tag = "access",
	security(("tailscale-admin" = [])),
	request_body = DeleteRoleArgs,
	responses((status = 200, body = ()), (status = 409, body = ProblemDetailsSchema)),
)]
pub async fn delete(
	State(state): State<AppState>,
	audit: Audit,
	caller: Caller,
	Json(args): Json<DeleteRoleArgs>,
) -> Result<Json<()>> {
	let mut conn = audit.begin().await?;
	let guard = AccessGuard::begin(&mut conn, state.tailnet_directory.as_ref(), &caller).await?;
	let (role, holdings_ended, grants_changed) = Role::delete(&mut conn, args.id).await?;
	guard.finish(&mut conn, args.confirmed).await?;
	conn.record(Action::RoleDeleted {
		role: role_record(&role),
		holdings_ended,
		grants_changed,
	})
	.await?;
	Ok(Json(()))
}
