#[cfg(feature = "ui")]
use axum::extract::State;
use canopy_utoipa_axum::router::OpenApiRouter;

use crate::state::AppState;

pub mod applications;
pub mod artifacts;
pub mod backup;
pub mod bestool;
pub mod calendar;
pub mod enrollment;
pub mod identity;
pub mod machines;
pub mod mcp;
pub mod names;
pub mod openapi;
pub mod packages;
#[cfg(feature = "ui")]
pub mod password;
pub mod ratelimit;
pub mod restore;
#[cfg(feature = "ui")]
pub mod server_versions;
pub mod state;
pub mod statuses;
pub mod tags;
#[cfg(feature = "ui")]
pub mod timesync;
pub mod versions;

/// Put the audit layer over the device API's routes, returning them, with the
/// [`pages`] beside them, and the OpenAPI document they declare.
///
/// The declarations are read out of that document, so there is one place each is
/// written. The pages are outside the document and outside the audited surface,
/// so they are merged in beside the layer rather than beneath it, and every route
/// beneath it must declare.
pub fn audited(
	router: OpenApiRouter<AppState>,
	state: &AppState,
) -> (axum::Router<AppState>, utoipa::openapi::OpenApi) {
	audited_under(router, state, "")
}

/// As [`audited`], for routes mounted beneath `mount` on another server.
///
/// The access layer is outermost: it matches each request to a principal and
/// holds it to the permission the route declares, and the audit layer within it
/// names that principal as the actor. The device API is reached over the tailnet
/// where the server holds a directory of it, and from the internet where it does
/// not.
pub fn audited_under(
	router: OpenApiRouter<AppState>,
	state: &AppState,
	mount: &'static str,
) -> (axum::Router<AppState>, utoipa::openapi::OpenApi) {
	use commons_servers::{
		access::{AccessMap, AccessPath, AccessState, enforce as enforce_access},
		audit::{AuditMap, AuditState, enforce},
	};

	let (router, spec) = router.split_for_parts();
	let audit = AuditState {
		db: state.db.clone(),
		map: std::sync::Arc::new(AuditMap::from_openapi(&spec)),
		mount,
	};
	let access = AccessState {
		db: state.db.clone(),
		map: std::sync::Arc::new(AccessMap::from_openapi(&spec)),
		path: if state.tailnet_directory.is_some() {
			AccessPath::TailnetDevice
		} else {
			AccessPath::InternetDevice
		},
		directory: state.tailnet_directory.clone(),
		cert_header: state.client_cert_header,
		github: state.github_actions.clone(),
		mount,
	};
	(
		router
			.layer(axum::middleware::from_fn_with_state(audit, enforce))
			.layer(axum::middleware::from_fn_with_state(
				access.clone(),
				enforce_access,
			))
			// The pages are outside the document, so no permission is declared for
			// them; a caller that presents a credential is still named, for the
			// ones that answer a device for its own group.
			.merge(pages().layer(axum::middleware::from_fn_with_state(
				access,
				commons_servers::access::identify,
			))),
		spec,
	)
}

pub fn routes() -> OpenApiRouter<AppState> {
	OpenApiRouter::new()
		.merge(backup::routes())
		.merge(restore::routes())
		.merge(identity::routes())
		.merge(packages::routes())
		.nest("/artifacts", artifacts::routes())
		.nest("/bestool", bestool::routes())
		.nest("/certificates", names::certificate_routes())
		.nest("/names", names::routes())
		.nest("/machines", machines::routes())
		.nest("/applications", applications::alias_routes())
		.nest(
			"/servers",
			// Enrolment is the machine's, but fielded agents call it here.
			applications::routes().merge(enrollment::routes()),
		)
		.nest("/status", statuses::routes())
		.nest("/tags", tags::routes())
		.nest("/versions", versions::routes())
}

/// The routes served beside the API that are not part of its OpenAPI document:
/// the artifact download proxy, and with the `ui` feature the pages.
pub fn pages() -> axum::Router<AppState> {
	#[cfg_attr(not(feature = "ui"), expect(unused_mut))]
	let mut router = axum::Router::new().nest("/versions", versions::pages());

	#[cfg(feature = "ui")]
	{
		use axum::routing::get;
		use tower_http::services::ServeDir;
		router = router
			.route("/", get(index))
			.route("/errors/{slug}", get(error))
			.merge(timesync::routes())
			.merge(password::routes())
			.nest_service("/static", ServeDir::new("static"))
			// Mount server-versions route (secret is checked in the handler)
			.nest("/server-versions", server_versions::routes());
	}

	router
}

#[cfg(feature = "ui")]
async fn index(
	State(db): State<database::Db>,
	State(tera): State<std::sync::Arc<tera::Tera>>,
) -> commons_errors::Result<axum::response::Html<String>> {
	use commons_types::version::VersionStatus;
	use database::version_known_issues::VersionKnownIssue;
	use database::versions::Version;
	use serde::Serialize;
	use std::collections::BTreeMap;
	use tera::Context;

	#[derive(Debug, Clone, Serialize)]
	struct VersionData {
		major: i32,
		minor: i32,
		patch: i32,
		status: String,
		created_at: jiff::Timestamp,
		#[serde(rename = "created_at")]
		formatted_created_at: String,
	}

	#[derive(Debug, Clone, Serialize)]
	struct MinorVersionGroup {
		major: i32,
		minor: i32,
		count: usize,
		latest_patch: i32,
		first_created_at: jiff::Timestamp,
		#[serde(rename = "first_created_at")]
		formatted_first_created_at: String,
		versions: Vec<VersionData>,
	}

	let mut db = db.get().await?;
	let versions = Version::get_all_including_drafts(&mut db).await?;

	// Public listing only exposes ready versions, matching the JSON
	// endpoints and the per-version detail pages (which 404 for
	// non-ready versions via latest_matching_ready).
	let version_ids: Vec<_> = versions.iter().map(|v| v.id).collect();
	let affected = VersionKnownIssue::affected_versions(&mut db, &version_ids).await?;
	let versions: Vec<Version> = versions
		.into_iter()
		.filter(|v| !affected.contains(&v.id))
		.collect();

	let mut grouped: BTreeMap<(i32, i32), Vec<Version>> = BTreeMap::new();
	for version in versions {
		grouped
			.entry((version.major, version.minor))
			.or_default()
			.push(version);
	}

	let mut groups: Vec<MinorVersionGroup> = grouped
		.into_iter()
		.filter_map(|((major, minor), mut versions)| {
			// Filter to only published versions
			versions.retain(|v| v.status == VersionStatus::Published);

			// Skip groups with no published versions
			if versions.is_empty() {
				return None;
			}

			versions.sort_by(|a, b| b.patch.cmp(&a.patch));

			let count = versions.len();
			let latest_patch = versions.first().map(|v| v.patch).unwrap_or(0);

			let first_created_at = versions
				.iter()
				.find(|v| v.patch == 0)
				.map(|v| v.created_at)
				.unwrap_or_else(|| versions.last().map(|v| v.created_at).unwrap());

			let formatted_first_created_at = first_created_at.strftime("%Y-%m-%d").to_string();

			let version_data: Vec<VersionData> = versions
				.into_iter()
				.map(|v| VersionData {
					major: v.major,
					minor: v.minor,
					patch: v.patch,
					status: v.status.to_string().to_lowercase(),
					created_at: v.created_at,
					formatted_created_at: v.created_at.strftime("%Y-%m-%d").to_string(),
				})
				.collect();

			Some(MinorVersionGroup {
				major,
				minor,
				count,
				latest_patch,
				first_created_at,
				formatted_first_created_at,
				versions: version_data,
			})
		})
		.collect();

	groups.sort_by(|a, b| b.major.cmp(&a.major).then_with(|| b.minor.cmp(&a.minor)));

	let env = std::env::vars().collect::<std::collections::BTreeMap<String, String>>();
	let mut context = Context::new();
	context.insert("groups", &groups);
	context.insert("env", &env);
	let html = tera.render("versions", &context)?;
	Ok(axum::response::Html(html))
}

#[cfg(feature = "ui")]
async fn error(axum::extract::Path(slug): axum::extract::Path<String>) -> axum::response::Redirect {
	axum::response::Redirect::temporary(&format!(
		"https://github.com/beyondessential/canopy/blob/main/ERRORS.md#{slug}",
	))
}
