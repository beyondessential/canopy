use axum::Json;
use axum::extract::State;
use canopy_utoipa_axum::{router::OpenApiRouter, routes};
use commons_errors::{ProblemDetailsSchema, Result};
use commons_servers::access::Caller;
use commons_types::server::app_type::{ApplicationType, Caps};
use serde::Serialize;
use utoipa::ToSchema;

use crate::state::AppState;

pub fn routes() -> OpenApiRouter<AppState> {
	OpenApiRouter::new()
		.routes(routes!(read_only, silent, needs(open): public_url))
		.routes(routes!(read_only, silent, needs(open): server_versions_url))
		.routes(routes!(read_only, silent, needs(open): calendar_url))
		.routes(routes!(read_only, silent, needs(open): current_principal))
		.routes(routes!(read_only, silent, needs(open): products))
}

/// One product canopy monitors, with what canopy does for its applications and the
/// roles it defines.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ApplicationTypeInfo {
	/// The type itself.
	pub r#type: ApplicationType,
	/// What Canopy does for applications of this type.
	pub caps: Caps,
	/// How the type reads when nothing has named the application.
	pub label: String,
}

/// Describe every application type Canopy monitors.
///
/// The operator UI reads this to decide what to present for an application —
/// whether a version applies and whether it can be graded, whether the
/// public-name field is meaningful — rather than restating the mapping
/// client-side, where it would drift as types are added. It offers no roles to
/// choose from: a type is reported, never entered.
// spec: APP#capabilities
#[utoipa::path(
	post,
	path = "/products",
	tag = "commons",
	responses(
		(status = 200, description = "Every application type and its capabilities.", body = Vec<ApplicationTypeInfo>),
		(status = 500, body = ProblemDetailsSchema),
	),
)]
pub async fn products(State(state): State<AppState>) -> Result<Json<Vec<ApplicationTypeInfo>>> {
	let mut conn = state.db_read.get().await?;
	// The types Canopy has handling for, plus the ones the fleet is actually
	// running. The set is open, so a constant list would leave a reported type
	// without a label or capabilities anywhere the SPA presents it.
	// spec: APP#type-origin
	let mut types: Vec<ApplicationType> = ApplicationType::KNOWN.to_vec();
	for in_use in database::applications::Application::distinct_types(&mut conn).await? {
		if !types.contains(&in_use) {
			types.push(in_use);
		}
	}
	// Alphabetical, everywhere types are listed. An invented precedence is
	// surprising to read and is one more thing to maintain as types appear.
	types.sort_by_key(ToString::to_string);

	Ok(Json(
		types
			.into_iter()
			.map(|r#type| ApplicationTypeInfo {
				caps: r#type.caps(),
				label: r#type.label(),
				r#type,
			})
			.collect(),
	))
}

/// Get the configured public API base URL.
///
/// Returns the base URL of the device-facing public API for this Canopy
/// instance, or `null` if none is configured. Used by the operator UI to
/// build links out to device-facing resources.
#[utoipa::path(
	post,
	path = "/public_url",
	tag = "commons",
	responses(
		(status = 200, description = "Public-server URL, if configured.", body = Option<String>),
		(status = 500, body = ProblemDetailsSchema),
	),
)]
pub async fn public_url() -> Result<Json<Option<String>>> {
	Ok(Json(std::env::var("PUBLIC_URL").ok()))
}

/// Get a ready-to-share link to the public server-versions page.
///
/// Returns a full URL to the public server-versions status page, with its
/// access secret already embedded in the query string, so it can be shared
/// and opened directly without further configuration. Returns `null` if the
/// public API base URL or the server-versions secret is not configured.
#[utoipa::path(
	post,
	path = "/server_versions_url",
	tag = "commons",
	responses(
		(status = 200, description = "Application-versions URL with embedded auth secret, if configured.", body = Option<String>),
		(status = 500, body = ProblemDetailsSchema),
	),
)]
pub async fn server_versions_url() -> Result<Json<Option<String>>> {
	let url = (|| {
		let public_url = std::env::var("PUBLIC_URL").ok()?;
		let secret = std::env::var("SERVER_VERSIONS_SECRET").ok()?;
		Some(format!("{public_url}/server-versions?s={secret}"))
	})();
	Ok(Json(url))
}

/// Get the subscription URL of the planned-upgrades calendar feed.
///
/// Returns the feed's full URL, secret included, so it can be handed to a
/// calendar application or shared as-is. Returns `null` if the public API base
/// URL or the secret gating the public reads is not configured.
// spec: UPG#the-calendar-feed
#[utoipa::path(
	post,
	path = "/calendar_url",
	tag = "commons",
	responses(
		(status = 200, description = "Calendar feed URL with its embedded secret, if configured.", body = Option<String>),
		(status = 500, body = ProblemDetailsSchema),
	),
)]
pub async fn calendar_url() -> Result<Json<Option<String>>> {
	let url = (|| {
		let public_url = std::env::var("PUBLIC_URL").ok()?;
		let secret = std::env::var("SERVER_VERSIONS_SECRET").ok()?;
		Some(format!("{public_url}/calendar/{secret}/upgrades.ics"))
	})();
	Ok(Json(url))
}

/// The caller's principal and effective permissions.
///
/// Reports the principal the request was matched to and the permissions it holds
/// as they stand, each with the role it comes through and how that role is held.
/// A caller bearing no tailnet identity at all is answered `null`. This endpoint
/// intentionally requires no permission of its own, since it exists so a client
/// can decide which controls to offer before doing anything else.
///
/// A failure that isn't an authorisation outcome (a database blip, or a
/// tailnet policy that cannot be read) is reported as an error, not as narrower
/// permissions, because a caller cannot tell a wrongly-narrow answer from a real
/// one.
// No `security` block: the handler intentionally accepts unauthenticated
// callers and reports `null`. Marking it user-gated would make Swagger UI
// demand auth before letting you call it, defeating the point of the probe.
// spec: ACC#reporting-permissions-to-a-caller
#[utoipa::path(
	post,
	path = "/current_principal",
	tag = "commons",
	responses(
		(status = 200, description = "The caller's principal and effective permissions, or `null` when no identity is present.", body = Option<CurrentPrincipal>, content_type = "application/json"),
		(status = 500, description = "The caller's permissions could not be determined. Distinct from any answer: retry rather than treating the caller as holding fewer permissions.", body = ProblemDetailsSchema),
	),
)]
pub async fn current_principal(
	State(state): State<AppState>,
	caller: Option<Caller>,
) -> Result<Json<Option<CurrentPrincipal>>> {
	let Some(caller) = caller else {
		return Ok(Json(None));
	};
	if let (Some(directory), Some(login)) = (&state.tailnet_directory, caller.login())
		&& !caller.matched_dev()
		&& directory.capabilities_by_policy(login).await.is_none()
	{
		return Err(commons_errors::AppError::AuthTailnetDirectoryUnavailable);
	}
	Ok(Json(Some(CurrentPrincipal {
		principal: caller.principal.clone(),
		effective: (*caller.permissions).clone(),
	})))
}

/// The principal a request was matched to, and what it may do.
#[derive(Serialize, ToSchema)]
pub struct CurrentPrincipal {
	/// The principal the request was matched to.
	pub principal: database::access::principals::Principal,
	/// What the principal may do, and the role each permission comes through.
	pub effective: database::access::effective::EffectivePermissions,
}
