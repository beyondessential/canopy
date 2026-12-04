//! Principals, their credentials and their direct holdings: who Canopy knows and
//! how each may authenticate and act.
//!
//! Spec: `ACC` and `ACCROL#holdings`.
//!
//! Reading is for any caller holding Read on principals; every change is
//! Write on principals, audited, and held to the lockout guard and the
//! self-reduction confirmation where it narrows access.

use std::collections::BTreeMap;

use axum::{Json, extract::State};
use canopy_utoipa_axum::{router::OpenApiRouter, routes};
use commons_errors::{AppError, ProblemDetailsSchema, Result};
use commons_servers::{access::Caller, audit::Audit};
use database::{
	access::{
		credentials::{Credential, CredentialKind},
		effective::{EffectivePermissions, HeldHow},
		grants::{CapabilityValues, GrantOrigin},
		holdings::Holding,
		principals::{Principal, PrincipalKind},
		roles::Role,
	},
	audit::{Action, Record, RecordKind},
};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{access_guard::AccessGuard, state::AppState};

pub fn routes() -> OpenApiRouter<AppState> {
	OpenApiRouter::new()
		.routes(routes!(read_only, silent, needs(Principals: Read): list))
		.routes(routes!(read_only, silent, needs(Principals: Read): get))
		.routes(routes!(write, audit(PrincipalCreated), needs(Principals: Write): create))
		.routes(routes!(danger(irreversible, invalidates), audit(PrincipalDeleted), needs(Principals: Write): delete))
		.routes(routes!(danger(invalidates), audit(PrincipalSuspended), needs(Principals: Write): suspend))
		.routes(routes!(danger(issues), audit(PrincipalResumed), needs(Principals: Write): resume))
		.routes(routes!(danger(issues), audit(CredentialAdded), needs(Principals: Write): add_credential))
		.routes(routes!(write, audit(CredentialEdited), needs(Principals: Write): edit_credential))
		.routes(routes!(danger(invalidates), audit(CredentialRevoked), needs(Principals: Write): revoke_credential))
		.routes(routes!(danger(issues), audit(RoleHoldingGiven), needs(Principals: Write): give_role))
		.routes(routes!(danger(invalidates), audit(RoleHoldingEnded), needs(Principals: Write): end_holding))
}

/// The record of a principal, named as it is now.
pub(crate) fn principal_record(principal: &Principal) -> Record {
	Record::new(RecordKind::Principal, principal.id, &principal.name)
}

pub(crate) fn credential_record(credential: &Credential) -> Record {
	Record::new(
		RecordKind::Credential,
		credential.id,
		credential
			.name
			.clone()
			.unwrap_or_else(|| credential.kind.name().to_owned()),
	)
}

fn role_record(role: &Role) -> Record {
	Record::new(RecordKind::Role, role.id, &role.name)
}

/// The tailnet policy's values for a principal's login, none for a principal
/// that is not a person or a policy not read.
pub(crate) async fn capabilities_of(state: &AppState, principal: &Principal) -> CapabilityValues {
	match (&state.tailnet_directory, principal.kind) {
		(Some(directory), PrincipalKind::Person) => directory
			.capabilities_by_policy(&principal.name)
			.await
			.unwrap_or_default(),
		_ => CapabilityValues::default(),
	}
}

/// Every kind of principal, in the order the pages list them.
pub(crate) const EVERY_KIND: [PrincipalKind; 5] = [
	PrincipalKind::Person,
	PrincipalKind::Machine,
	PrincipalKind::Service,
	PrincipalKind::CiWorkflow,
	PrincipalKind::FleetQueryAgent,
];

/// Every principal of `kinds`, in list order, with what it may do now.
///
/// The permissions of the whole fleet are resolved in one set-based sweep, so a
/// page that needs them all costs a handful of queries rather than five per
/// principal.
pub(crate) async fn sweep(
	conn: &mut database::diesel_async::AsyncPgConnection,
	state: &AppState,
	kinds: &[PrincipalKind],
) -> Result<Vec<(Principal, EffectivePermissions)>> {
	let mut principals = Vec::new();
	for kind in kinds {
		principals.extend(Principal::list_by_kind(conn, *kind).await?);
	}
	// The principals are in hand, so the capability values are built from them
	// rather than listing every person again.
	let capabilities =
		crate::access_guard::capabilities_of(&principals, state.tailnet_directory.as_ref()).await;
	let mut effective =
		EffectivePermissions::of_many(conn, &principals, Timestamp::now(), &capabilities).await?;
	Ok(principals
		.into_iter()
		.map(|principal| {
			let held = effective.remove(&principal.id).unwrap_or_default();
			(principal, held)
		})
		.collect())
}

/// How a role is held, as the principals list presents it.
#[derive(Serialize, ToSchema)]
pub struct HeldSummary {
	/// The role.
	pub role_id: Uuid,
	/// The role's name.
	pub role_name: String,
	#[serde(flatten)]
	pub how: HeldHow,
}

/// One principal as the list presents it.
#[derive(Serialize, ToSchema)]
pub struct PrincipalRow {
	/// The principal.
	pub principal: Principal,
	/// The kinds of credential it holds live.
	pub credential_kinds: Vec<String>,
	/// Whether any credential of it is revoked.
	pub has_revoked_credential: bool,
	/// The live roles it holds, and how.
	pub roles: Vec<HeldSummary>,
	/// The soonest end of a direct holding, if one ends.
	#[schema(value_type = Option<String>)]
	pub holding_ends_at: Option<Timestamp>,
}

/// Whether the row is one the list holds back: a machine, or a person whose
/// only role comes through the default tailnet grant. The fleet's machines are
/// most of the principals and say nothing an operator reads this list for.
// spec: ACC#principals-list
fn held_back(row: &PrincipalRow) -> bool {
	match row.principal.kind {
		PrincipalKind::Machine => true,
		PrincipalKind::Person => {
			!row.roles.is_empty()
				&& row.roles.iter().all(|held| {
					matches!(
						&held.how,
						HeldHow::Grant {
							name: None, origin, ..
						} if *origin == GrantOrigin::Tailnet
					)
				})
		}
		_ => false,
	}
}

/// Whether the row is one the list puts first.
// spec: ACC#principals-list
fn needs_attention(row: &PrincipalRow, now: Timestamp) -> bool {
	row.principal.suspended_at.is_some()
		|| row.has_revoked_credential
		|| row
			.holding_ends_at
			.is_some_and(|ends| ends < now + jiff::SignedDuration::from_hours(24 * 7))
}

/// The principals list: those it shows, and how many it holds back.
#[derive(Serialize, ToSchema)]
pub struct PrincipalsList {
	/// The principals to show, those needing attention first.
	pub shown: Vec<PrincipalRow>,
	/// How many machine principals are held back.
	pub held_back_machines: usize,
	/// How many people holding only the default role are held back.
	pub held_back_people: usize,
}

/// Which principals to list.
#[derive(Deserialize, ToSchema)]
pub struct ListArgs {
	/// Answer with the principals the list holds back instead of the ones it
	/// shows: the fleet's machines, and the people holding only the default
	/// role. Read when the operator asks to see them.
	#[serde(default)]
	pub held_back: bool,
	/// How many of the held-back principals to answer with. They are the fleet,
	/// so they come a page at a time; the shown ones are few and come whole.
	#[serde(default)]
	pub limit: Option<i64>,
	/// Where to start among the held-back principals.
	#[serde(default)]
	pub offset: Option<i64>,
}

/// List the principals.
///
/// Answers the principals the list shows, those needing attention first, and
/// how many it holds back; or, with `held_back`, those it holds back. The
/// fleet's machines are most of the principals, so the list an operator opens
/// does not carry them.
///
/// Requires Read on principals.
// spec: ACC#principals-list
#[utoipa::path(
	post,
	path = "/list",
	operation_id = "principals_list",
	tag = "access",
	security(("tailscale-user" = [])),
	request_body = ListArgs,
	responses((status = 200, body = PrincipalsList)),
)]
pub async fn list(
	State(state): State<AppState>,
	Json(args): Json<ListArgs>,
) -> Result<Json<PrincipalsList>> {
	let mut conn = state.db_read.get().await?;
	let swept = sweep(&mut conn, &state, &EVERY_KIND).await?;
	let ids: Vec<Uuid> = swept.iter().map(|(principal, _)| principal.id).collect();
	let mut credentials_by_principal = Credential::summaries_of(&mut conn, &ids).await?;
	let mut rows = Vec::new();
	for (principal, effective) in swept {
		let credentials = credentials_by_principal
			.remove(&principal.id)
			.unwrap_or_default();
		let holding_ends_at = effective
			.roles
			.iter()
			.filter_map(|held| match &held.how {
				HeldHow::Direct { ends_at, .. } => *ends_at,
				HeldHow::Grant { .. } => None,
			})
			.min();
		rows.push(PrincipalRow {
			has_revoked_credential: credentials.has_revoked,
			credential_kinds: credentials.live_kinds,
			roles: effective
				.roles
				.iter()
				.map(|held| HeldSummary {
					role_id: held.role_id,
					role_name: held.role_name.clone(),
					how: held.how.clone(),
				})
				.collect(),
			holding_ends_at,
			principal,
		});
	}

	let now = Timestamp::now();
	let (back, mut shown): (Vec<PrincipalRow>, Vec<PrincipalRow>) = rows
		.into_iter()
		.partition(|row| held_back(row) && !needs_attention(row, now));
	if args.held_back {
		let offset = args.offset.unwrap_or(0).max(0) as usize;
		let page: Vec<PrincipalRow> = match args.limit {
			Some(limit) if limit > 0 => {
				back.into_iter().skip(offset).take(limit as usize).collect()
			}
			_ => back.into_iter().skip(offset).collect(),
		};
		return Ok(Json(PrincipalsList {
			shown: page,
			held_back_machines: 0,
			held_back_people: 0,
		}));
	}
	// Those needing attention first, each group keeping the order the sweep
	// gave it.
	shown.sort_by_key(|row| !needs_attention(row, now));
	Ok(Json(PrincipalsList {
		held_back_machines: back
			.iter()
			.filter(|row| row.principal.kind == PrincipalKind::Machine)
			.count(),
		held_back_people: back
			.iter()
			.filter(|row| row.principal.kind == PrincipalKind::Person)
			.count(),
		shown,
	}))
}

/// No arguments.
#[derive(Deserialize, ToSchema)]
pub struct EmptyArgs {}

/// Which principal.
#[derive(Deserialize, ToSchema)]
pub struct PrincipalIdArgs {
	/// The principal.
	pub id: Uuid,
}

/// A direct holding with the role it gives.
#[derive(Serialize, ToSchema)]
pub struct DirectHolding {
	/// The holding.
	pub holding: Holding,
	/// The role's name.
	pub role_name: String,
}

/// A principal's page.
#[derive(Serialize, ToSchema)]
pub struct PrincipalDetail {
	/// The principal.
	pub principal: Principal,
	/// Its credentials, live and revoked.
	pub credentials: Vec<Credential>,
	/// The roles it holds directly.
	pub direct: Vec<DirectHolding>,
	/// What it may do, and the role each permission comes through.
	pub effective: EffectivePermissions,
}

/// One principal, with its credentials, holdings and effective permissions.
///
/// Requires Read on principals.
#[utoipa::path(
	post,
	path = "/get",
	operation_id = "principals_get",
	tag = "access",
	security(("tailscale-user" = [])),
	request_body = PrincipalIdArgs,
	responses((status = 200, body = PrincipalDetail), (status = 404, body = ProblemDetailsSchema)),
)]
pub async fn get(
	State(state): State<AppState>,
	Json(args): Json<PrincipalIdArgs>,
) -> Result<Json<PrincipalDetail>> {
	let mut conn = state.db_read.get().await?;
	let principal = Principal::get(&mut conn, args.id).await?;
	let capabilities = capabilities_of(&state, &principal).await;
	let effective =
		EffectivePermissions::of(&mut conn, &principal, Timestamp::now(), &capabilities).await?;
	let roles: BTreeMap<Uuid, String> = Role::list(&mut conn)
		.await?
		.into_iter()
		.map(|role| (role.id, role.name))
		.collect();
	let direct = Holding::list_for(&mut conn, principal.id)
		.await?
		.into_iter()
		.map(|holding| DirectHolding {
			role_name: roles.get(&holding.role_id).cloned().unwrap_or_default(),
			holding,
		})
		.collect();
	Ok(Json(PrincipalDetail {
		credentials: Credential::list_for(&mut conn, principal.id).await?,
		principal,
		direct,
		effective,
	}))
}

/// A principal to make.
#[derive(Deserialize, ToSchema)]
pub struct CreateArgs {
	/// A service, a CI workflow or a fleet query agent.
	pub kind: PrincipalKind,
	/// The name of the principal, unique among principals ignoring case.
	pub name: String,
}

/// Create a principal of a kind an administrator creates.
///
/// Requires Write on principals. Responds 409 if another principal has the
/// name, ignoring case.
#[utoipa::path(
	post,
	path = "/create",
	operation_id = "principals_create",
	tag = "access",
	security(("tailscale-admin" = [])),
	request_body = CreateArgs,
	responses((status = 200, body = Principal), (status = 400, body = ProblemDetailsSchema), (status = 409, body = ProblemDetailsSchema)),
)]
pub async fn create(audit: Audit, Json(args): Json<CreateArgs>) -> Result<Json<Principal>> {
	let mut conn = audit.begin().await?;
	let principal = Principal::create(&mut conn, args.kind, &args.name).await?;
	conn.record(Action::PrincipalCreated {
		principal: principal_record(&principal),
		kind: principal.kind.to_string(),
	})
	.await?;
	Ok(Json(principal))
}

/// A change that narrows access, with whether the caller has confirmed losing
/// what it takes from them.
#[derive(Deserialize, ToSchema)]
pub struct NarrowingArgs {
	/// The principal or credential the change acts on.
	pub id: Uuid,
	/// Whether the caller confirms losing the permissions the change takes from them.
	#[serde(default)]
	pub confirmed: bool,
}

/// Delete a principal an administrator created, revoking its credentials and
/// ending its holdings.
///
/// Requires Write on principals. Responds 409 where it would leave nobody able
/// to edit principals and roles, or take a permission from the caller who has
/// not confirmed losing it.
#[utoipa::path(
	post,
	path = "/delete",
	operation_id = "principals_delete",
	tag = "access",
	security(("tailscale-admin" = [])),
	request_body = NarrowingArgs,
	responses((status = 200, body = ()), (status = 409, body = ProblemDetailsSchema)),
)]
pub async fn delete(
	State(state): State<AppState>,
	audit: Audit,
	caller: Caller,
	Json(args): Json<NarrowingArgs>,
) -> Result<Json<()>> {
	let mut conn = audit.begin().await?;
	let guard = AccessGuard::begin(&mut conn, state.tailnet_directory.as_ref(), &caller).await?;
	let (principal, credentials_revoked, holdings_ended) =
		Principal::delete(&mut conn, args.id).await?;
	guard.finish(&mut conn, args.confirmed).await?;
	conn.record(Action::PrincipalDeleted {
		principal: principal_record(&principal),
		kind: principal.kind.to_string(),
		credentials_revoked,
		holdings_ended,
	})
	.await?;
	Ok(Json(()))
}

/// A principal to suspend.
#[derive(Deserialize, ToSchema)]
pub struct SuspendArgs {
	/// The principal to suspend.
	pub id: Uuid,
	/// Why it is suspended.
	pub reason: String,
	/// Whether the caller confirms losing the permissions the change takes from them.
	#[serde(default)]
	pub confirmed: bool,
}

/// Suspend a principal, refusing every request it makes from the next.
///
/// Requires Write on principals. Neither its credentials nor its holdings
/// change.
#[utoipa::path(
	post,
	path = "/suspend",
	operation_id = "principals_suspend",
	tag = "access",
	security(("tailscale-admin" = [])),
	request_body = SuspendArgs,
	responses((status = 200, body = Principal), (status = 409, body = ProblemDetailsSchema)),
)]
pub async fn suspend(
	State(state): State<AppState>,
	audit: Audit,
	caller: Caller,
	Json(args): Json<SuspendArgs>,
) -> Result<Json<Principal>> {
	let mut conn = audit.begin().await?;
	let guard = AccessGuard::begin(&mut conn, state.tailnet_directory.as_ref(), &caller).await?;
	let principal = Principal::suspend(&mut conn, args.id, caller.name(), &args.reason).await?;
	guard.finish(&mut conn, args.confirmed).await?;
	conn.record(Action::PrincipalSuspended {
		principal: principal_record(&principal),
		reason: args.reason.trim().to_owned(),
	})
	.await?;
	Ok(Json(principal))
}

/// Resume a suspended principal.
///
/// Requires Write on principals.
#[utoipa::path(
	post,
	path = "/resume",
	operation_id = "principals_resume",
	tag = "access",
	security(("tailscale-admin" = [])),
	request_body = PrincipalIdArgs,
	responses((status = 200, body = Principal)),
)]
pub async fn resume(audit: Audit, Json(args): Json<PrincipalIdArgs>) -> Result<Json<Principal>> {
	let mut conn = audit.begin().await?;
	let principal = Principal::resume(&mut conn, args.id).await?;
	conn.record(Action::PrincipalResumed {
		principal: principal_record(&principal),
	})
	.await?;
	Ok(Json(principal))
}

/// A credential to add, by kind.
#[derive(Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CredentialSpec {
	/// One public key, in PublicKeyInfo form, as base64.
	EnrolledKey { key_data: String },
	/// One tailnet node.
	TailnetNode {
		node_id: String,
		node_name: Option<String>,
		tailnet: Option<String>,
	},
	/// Every tailnet node carrying one tag.
	TailnetTag { tag: String },
	/// Runs of one workflow file of one repository, in one environment where it
	/// names one.
	GithubActions {
		repository: String,
		workflow_file: String,
		environment: Option<String>,
	},
	/// A bearer token, minted for a fleet query agent.
	BearerToken {},
}

/// A credential to add.
#[derive(Deserialize, ToSchema)]
pub struct AddCredentialArgs {
	/// The principal.
	pub principal_id: Uuid,
	/// What the credential is called.
	pub name: Option<String>,
	/// The credential to add, by kind.
	pub credential: CredentialSpec,
}

/// A credential added, and its secret where Canopy minted one.
#[derive(Serialize, ToSchema)]
pub struct AddedCredential {
	/// The credential added.
	pub credential: Credential,
	/// A minted bearer token's secret, presented only in this response.
	pub secret: Option<String>,
}

/// Add a credential to a principal.
///
/// Requires Write on principals. Responds 400 where the principal's kind may not
/// hold the credential, and 409 where another principal holds an identical live
/// one. A bearer token's secret is in this response alone.
#[utoipa::path(
	post,
	path = "/add_credential",
	operation_id = "principals_add_credential",
	tag = "access",
	security(("tailscale-admin" = [])),
	request_body = AddCredentialArgs,
	responses((status = 200, body = AddedCredential), (status = 400, body = ProblemDetailsSchema), (status = 409, body = ProblemDetailsSchema)),
)]
pub async fn add_credential(
	audit: Audit,
	caller: Caller,
	Json(args): Json<AddCredentialArgs>,
) -> Result<Json<AddedCredential>> {
	use base64::Engine as _;

	let mut conn = audit.begin().await?;
	let principal = Principal::get(&mut conn, args.principal_id).await?;
	let name = args
		.name
		.as_deref()
		.map(str::trim)
		.filter(|name| !name.is_empty());
	let by = caller.name();
	let (credential, secret) = match args.credential {
		CredentialSpec::BearerToken {} => {
			let (credential, secret) =
				Credential::mint_token(&mut conn, &principal, name, by).await?;
			(credential, Some(secret))
		}
		spec => {
			let kind = match spec {
				CredentialSpec::EnrolledKey { key_data } => {
					let der = base64::engine::general_purpose::STANDARD
						.decode(key_data.trim())
						.map_err(|_| AppError::BadRequest("the key is not base64".into()))?;
					// Only a key that reads as subject public key info can ever
					// match a certificate, so a mistyped paste is refused here
					// rather than looking granted and never authenticating.
					// spec: DTR#authentication
					commons_servers::device_auth::keygen::validate_spki_der(&der)?;
					CredentialKind::EnrolledKey { key_data: der }
				}
				CredentialSpec::TailnetNode {
					node_id,
					node_name,
					tailnet,
				} => CredentialKind::TailnetNode {
					node_id,
					node_name,
					tailnet,
				},
				CredentialSpec::TailnetTag { tag } => CredentialKind::TailnetTag { tag },
				CredentialSpec::GithubActions {
					repository,
					workflow_file,
					environment,
				} => CredentialKind::GithubActions {
					repository,
					workflow_file,
					environment: environment.filter(|environment| !environment.trim().is_empty()),
				},
				CredentialSpec::BearerToken {} => unreachable!("minted above"),
			};
			(
				Credential::add(&mut conn, &principal, name, by, kind).await?,
				None,
			)
		}
	};
	conn.record(Action::CredentialAdded {
		principal: principal_record(&principal),
		credential: credential_record(&credential),
		kind: credential.kind.name().to_owned(),
	})
	.await?;
	Ok(Json(AddedCredential { credential, secret }))
}

/// A credential to rename.
#[derive(Deserialize, ToSchema)]
pub struct EditCredentialArgs {
	/// The credential to rename.
	pub id: Uuid,
	/// What to call the credential, or `null` to clear it.
	pub name: Option<String>,
}

/// Rename a credential.
///
/// Requires Write on principals.
#[utoipa::path(
	post,
	path = "/edit_credential",
	operation_id = "principals_edit_credential",
	tag = "access",
	security(("tailscale-admin" = [])),
	request_body = EditCredentialArgs,
	responses((status = 200, body = Credential)),
)]
pub async fn edit_credential(
	audit: Audit,
	Json(args): Json<EditCredentialArgs>,
) -> Result<Json<Credential>> {
	let mut conn = audit.begin().await?;
	let name = args
		.name
		.as_deref()
		.map(str::trim)
		.filter(|name| !name.is_empty());
	let credential = Credential::rename(&mut conn, args.id, name).await?;
	let principal = Principal::get(&mut conn, credential.principal_id).await?;
	conn.record(Action::CredentialEdited {
		principal: principal_record(&principal),
		credential: credential_record(&credential),
		kind: credential.kind.name().to_owned(),
	})
	.await?;
	Ok(Json(credential))
}

/// Revoke a credential, refusing the next request presented with it.
///
/// Requires Write on principals. The credential stays on its principal, marked
/// revoked.
#[utoipa::path(
	post,
	path = "/revoke_credential",
	operation_id = "principals_revoke_credential",
	tag = "access",
	security(("tailscale-admin" = [])),
	request_body = NarrowingArgs,
	responses((status = 200, body = Credential), (status = 409, body = ProblemDetailsSchema)),
)]
pub async fn revoke_credential(
	State(state): State<AppState>,
	audit: Audit,
	caller: Caller,
	Json(args): Json<NarrowingArgs>,
) -> Result<Json<Credential>> {
	let mut conn = audit.begin().await?;
	let guard = AccessGuard::begin(&mut conn, state.tailnet_directory.as_ref(), &caller).await?;
	let credential = Credential::revoke(&mut conn, args.id, caller.name()).await?;
	guard.finish(&mut conn, args.confirmed).await?;
	let principal = Principal::get(&mut conn, credential.principal_id).await?;
	conn.record(Action::CredentialRevoked {
		principal: principal_record(&principal),
		credential: credential_record(&credential),
		kind: credential.kind.name().to_owned(),
	})
	.await?;
	Ok(Json(credential))
}

/// A role to give a principal directly.
#[derive(Deserialize, ToSchema)]
pub struct GiveRoleArgs {
	/// The principal to give it to.
	pub principal_id: Uuid,
	/// The role to give.
	pub role_id: Uuid,
	/// When the holding ends, if it does.
	#[serde(default)]
	#[schema(value_type = Option<String>)]
	pub ends_at: Option<Timestamp>,
	/// Why the role is given.
	pub reason: Option<String>,
	/// Whether the caller has confirmed losing a permission by it: giving a
	/// role can narrow access, since it replaces the end date of a holding the
	/// principal already has.
	#[serde(default)]
	pub confirmed: bool,
}

/// Give a principal a role directly.
///
/// Requires Write on principals. Giving a role already held directly replaces its
/// end date and reason.
#[utoipa::path(
	post,
	path = "/give_role",
	operation_id = "principals_give_role",
	tag = "access",
	security(("tailscale-admin" = [])),
	request_body = GiveRoleArgs,
	responses((status = 200, body = Holding)),
)]
pub async fn give_role(
	State(state): State<AppState>,
	audit: Audit,
	caller: Caller,
	Json(args): Json<GiveRoleArgs>,
) -> Result<Json<Holding>> {
	let mut conn = audit.begin().await?;
	// An end date that has passed would give a holding that is over before it
	// is made, which is an ending dressed as a giving.
	if let Some(ends_at) = args.ends_at
		&& ends_at <= jiff::Timestamp::now()
	{
		return Err(AppError::BadRequest(
			"a holding ends in the future, or does not end".into(),
		));
	}
	let principal = Principal::get(&mut conn, args.principal_id).await?;
	let role = Role::get(&mut conn, args.role_id).await?;
	let reason = args
		.reason
		.as_deref()
		.map(str::trim)
		.filter(|reason| !reason.is_empty());
	// Giving a role replaces the end date of a holding the principal already
	// has, so it can narrow access and is guarded like every other change that
	// can. spec: ACC#guards
	let guard = AccessGuard::begin(&mut conn, state.tailnet_directory.as_ref(), &caller).await?;
	let holding = Holding::give(
		&mut conn,
		principal.id,
		role.id,
		args.ends_at,
		reason,
		caller.name(),
	)
	.await?;
	guard.finish(&mut conn, args.confirmed).await?;
	conn.record(Action::RoleHoldingGiven {
		principal: principal_record(&principal),
		role: role_record(&role),
		ends_at: args.ends_at.map(|at| at.to_string()),
		reason: reason.map(str::to_owned),
	})
	.await?;
	Ok(Json(holding))
}

/// A direct holding to end.
#[derive(Deserialize, ToSchema)]
pub struct EndHoldingArgs {
	/// The holding to end.
	pub holding_id: Uuid,
	/// Whether the caller confirms losing the permissions the change takes from them.
	#[serde(default)]
	pub confirmed: bool,
}

/// End a direct holding of a role.
///
/// Requires Write on principals.
#[utoipa::path(
	post,
	path = "/end_holding",
	operation_id = "principals_end_holding",
	tag = "access",
	security(("tailscale-admin" = [])),
	request_body = EndHoldingArgs,
	responses((status = 200, body = ()), (status = 409, body = ProblemDetailsSchema)),
)]
pub async fn end_holding(
	State(state): State<AppState>,
	audit: Audit,
	caller: Caller,
	Json(args): Json<EndHoldingArgs>,
) -> Result<Json<()>> {
	let mut conn = audit.begin().await?;
	let guard = AccessGuard::begin(&mut conn, state.tailnet_directory.as_ref(), &caller).await?;
	let holding = Holding::end(&mut conn, args.holding_id).await?;
	guard.finish(&mut conn, args.confirmed).await?;
	let principal = Principal::get(&mut conn, holding.principal_id).await?;
	let role = Role::get(&mut conn, holding.role_id).await?;
	conn.record(Action::RoleHoldingEnded {
		principal: principal_record(&principal),
		role: role_record(&role),
	})
	.await?;
	Ok(Json(()))
}
