//! Who can do a thing: the principals whose effective permissions hold a
//! permission, and through which role.
//!
//! Spec: `ACC#query-permissions`.

use axum::{Json, extract::State};
use canopy_utoipa_axum::{router::OpenApiRouter, routes};
use commons_errors::{AppError, ProblemDetailsSchema, Result};
use database::access::{
	catalogue::{Noun, Permission, Verb},
	effective::{EffectivePermissions, HeldHow},
	principals::{Principal, PrincipalKind},
};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use super::principals::capabilities_of;
use crate::state::AppState;

pub fn routes() -> OpenApiRouter<AppState> {
	OpenApiRouter::new().routes(routes!(read_only, silent, needs(Principals: Read): ask))
}

/// The question: who can `verb` `noun`?
#[derive(Deserialize, ToSchema)]
pub struct AskArgs {
	/// The noun asked about.
	pub noun: Noun,
	/// The verb asked about.
	pub verb: Verb,
}

/// One way a principal holds the permission.
#[derive(Serialize, ToSchema)]
pub struct Way {
	/// The role.
	pub role_id: Uuid,
	/// The role's name.
	pub role_name: String,
	#[serde(flatten)]
	pub how: HeldHow,
}

/// A principal that holds the permission.
#[derive(Serialize, ToSchema)]
pub struct Holder {
	/// The principal.
	pub principal_id: Uuid,
	/// The principal's name.
	pub name: String,
	/// What the principal is.
	pub kind: PrincipalKind,
	/// The roles it comes through, and how each is held.
	pub ways: Vec<Way>,
	/// When a request last matched the principal.
	#[schema(value_type = Option<String>)]
	pub last_matched_at: Option<Timestamp>,
	/// Why the principal is suspended, where it is.
	pub suspended_reason: Option<String>,
}

/// The answer.
#[derive(Serialize, ToSchema)]
pub struct Answer {
	/// The live principals other than machines.
	pub holders: Vec<Holder>,
	/// The suspended principals that would otherwise hold it.
	pub suspended: Vec<Holder>,
	/// How many live machine principals hold it.
	pub machines: usize,
}

/// Who holds a permission.
///
/// Requires Read on principals. Machine principals are counted, not listed.
#[utoipa::path(
	post,
	path = "/ask",
	operation_id = "query_permissions_ask",
	tag = "access",
	security(("tailscale-user" = [])),
	request_body = AskArgs,
	responses((status = 200, body = Answer), (status = 400, body = ProblemDetailsSchema)),
)]
pub async fn ask(State(state): State<AppState>, Json(args): Json<AskArgs>) -> Result<Json<Answer>> {
	let permission = Permission::new(args.noun, args.verb).ok_or_else(|| {
		AppError::BadRequest(format!(
			"{} does not accept {}",
			args.noun.label(),
			args.verb
		))
	})?;
	let mut conn = state.db_read.get().await?;
	let now = Timestamp::now();
	let mut answer = Answer {
		holders: Vec::new(),
		suspended: Vec::new(),
		machines: 0,
	};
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
			let ways: Vec<Way> = effective
				.roles
				.into_iter()
				.filter(|held| held.permissions.contains(&permission))
				.map(|held| Way {
					role_id: held.role_id,
					role_name: held.role_name,
					how: held.how,
				})
				.collect();
			if ways.is_empty() {
				continue;
			}
			if principal.is_live() && principal.kind == PrincipalKind::Machine {
				answer.machines += 1;
				continue;
			}
			let holder = Holder {
				principal_id: principal.id,
				name: principal.name.clone(),
				kind: principal.kind,
				ways,
				last_matched_at: principal.last_matched_at,
				suspended_reason: principal.suspended_reason.clone(),
			};
			if principal.is_live() {
				answer.holders.push(holder);
			} else {
				answer.suspended.push(holder);
			}
		}
	}
	Ok(Json(answer))
}
