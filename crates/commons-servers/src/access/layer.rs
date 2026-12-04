//! The layer that decides each request by the caller's effective permissions.

use std::sync::Arc;

use axum::{
	extract::{MatchedPath, Request, State},
	middleware::Next,
	response::Response,
};
use commons_errors::{AppError, Result};
use database::{
	Db,
	access::{
		catalogue::Permission,
		credentials::Credential,
		effective::{EffectivePermissions, HeldHow, HeldRole},
		grants::{CapabilityValues, Grant},
		holdings::Holding,
		principals::{Principal, PrincipalKind},
	},
	devices::NewDeviceConnection,
	tailscale_users::TailscaleUser as CachedTailscaleUser,
};
use jiff::Timestamp;
use tracing::warn;
use uuid::Uuid;

use super::{
	caller::{Caller, DEV_LOGIN, Matched, refusal},
	github::GithubVerifier,
	map::{AccessMap, Binding, Need},
	resolve::{self, Resolved, STAMP_EVERY, use_dev_identity},
};
use crate::{device_auth::mtls::ClientCertHeader, tailnet_directory::TailnetDirectory};

/// Which means a path authenticates by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessPath {
	/// The operator interface: the tailnet user identity.
	Operator,
	/// The device API over the tailnet: the calling node and its tags.
	TailnetDevice,
	/// The device API from the internet: a client certificate, or a GitHub
	/// Actions token.
	InternetDevice,
}

/// What [`enforce`] needs to decide a request.
#[derive(Clone)]
pub struct AccessState {
	pub db: Db,
	pub map: Arc<AccessMap>,
	pub path: AccessPath,
	pub directory: Option<TailnetDirectory>,
	pub cert_header: ClientCertHeader,
	pub github: Option<GithubVerifier>,
	/// Where the routes are mounted beneath, where the declarations are of the
	/// routes without it.
	pub mount: &'static str,
}

/// A request that presented no credential, as against one presenting a
/// credential Canopy would not accept.
fn no_credential(err: &AppError) -> bool {
	matches!(
		err,
		AppError::AuthMissingHeader(_)
			| AppError::AuthMissingCertificate
			| AppError::AuthTailnetIdentityMissing
	)
}

/// The fixed administrator of a debug build, holding every permission.
fn dev_caller() -> Caller {
	let now = Timestamp::now();
	let nil = Uuid::nil();
	Caller {
		principal: Principal {
			id: nil,
			created_at: now,
			updated_at: now,
			kind: PrincipalKind::Person,
			name: DEV_LOGIN.to_owned(),
			suspended_at: None,
			suspended_by: None,
			suspended_reason: None,
			last_matched_at: None,
		},
		permissions: Arc::new(EffectivePermissions {
			roles: vec![HeldRole {
				role_id: nil,
				role_name: "admin".into(),
				how: HeldHow::Direct {
					holding_id: nil,
					ends_at: None,
					reason: Some("debug build".into()),
				},
				permissions: Permission::all().collect(),
			}],
		}),
		matched: Matched::DevShortcut,
	}
}

/// Resolve the request to a caller, or `None` where it presented no credential.
async fn caller_of(
	state: &AccessState,
	parts: &mut http::request::Parts,
	conn: &mut diesel_async::AsyncPgConnection,
) -> Result<Option<Caller>> {
	let resolved: Resolved = match state.path {
		AccessPath::Operator => {
			if use_dev_identity() {
				return Ok(Some(dev_caller()));
			}
			resolve::operator(parts, conn).await?
		}
		AccessPath::TailnetDevice => {
			let directory = state
				.directory
				.as_ref()
				.ok_or(AppError::AuthTailnetDirectoryUnavailable)?;
			match resolve::tailnet(parts, conn, directory).await? {
				Some(resolved) => resolved,
				None => return Ok(None),
			}
		}
		AccessPath::InternetDevice => {
			match resolve::internet(parts, conn, state.cert_header, state.github.as_ref()).await? {
				Some(resolved) => resolved,
				None => return Ok(None),
			}
		}
	};

	let now = Timestamp::now();
	let mut capabilities = CapabilityValues::default();
	if let Matched::Person {
		login,
		name,
		profile_pic,
		..
	} = &resolved.matched
	{
		if let Some(directory) = &state.directory {
			// A configured directory whose policy no read has yet succeeded
			// against knows nothing, which is not the same as a policy that
			// gives nothing: deciding the request on empty values would narrow
			// a policy-granted administrator to the default grant silently.
			// The permissions probe refuses in this state for the same reason,
			// and the two must agree.
			// spec: ACC#reporting-permissions-to-a-caller
			capabilities = directory
				.capabilities_by_policy(login)
				.await
				.ok_or(AppError::AuthTailnetDirectoryUnavailable)?;
		}
		CachedTailscaleUser::upsert(conn, login, name, profile_pic.as_deref()).await?;
	}
	let permissions =
		EffectivePermissions::of(conn, &resolved.principal, now, &capabilities).await?;

	Ok(Some(Caller {
		principal: resolved.principal,
		permissions: Arc::new(permissions),
		matched: resolved.matched,
	}))
}

/// Hold the caller to what the route needs.
async fn admit(
	conn: &mut diesel_async::AsyncPgConnection,
	caller: &Caller,
	need: Need,
) -> Result<()> {
	let Need::Permission {
		permission,
		binding,
	} = need
	else {
		return Ok(());
	};
	if let Some(binding) = binding {
		let bound = Principal::is_bound(conn, caller.principal.id).await?;
		match (binding, bound) {
			(Binding::Bound, false) => return Err(AppError::DeviceHasNoServer),
			(Binding::Unbound, true) => return Err(refusal(permission)),
			_ => {}
		}
	}
	if !caller.holds(permission.noun, permission.verb) {
		return Err(refusal(permission));
	}
	Ok(())
}

/// Note that the principal and its credential matched a request, which is not a
/// condition of the request.
async fn note_matched(conn: &mut diesel_async::AsyncPgConnection, caller: &Caller) {
	let now = Timestamp::now();
	if matches!(caller.matched, Matched::DevShortcut) {
		return;
	}
	if let Err(err) = Principal::stamp_matched(conn, caller.principal.id, now, STAMP_EVERY).await {
		warn!(principal = %caller.principal.id, "failed to note a principal's match: {err}");
	}
	let credential = match &caller.matched {
		Matched::Credential { credential_id }
		| Matched::Tag { credential_id, .. }
		| Matched::Person { credential_id, .. } => Some(*credential_id),
		Matched::DevShortcut => None,
	};
	if let Some(id) = credential
		&& let Err(err) = Credential::stamp_matched(conn, id, now, STAMP_EVERY).await
	{
		warn!(credential = %id, "failed to note a credential's match: {err}");
	}

	note_permissions_used(conn, &caller.permissions, now).await;
}

/// Note that the grants and holdings a request's permissions came through were
/// used, which is what the grants and roles pages report. Not a condition of the
/// request, so a failure is logged. A role held both ways notes both.
///
/// What every surface that decides a request by effective permissions calls, so
/// the pages read the same whichever surface served it.
pub async fn note_permissions_used(
	conn: &mut diesel_async::AsyncPgConnection,
	permissions: &EffectivePermissions,
	now: Timestamp,
) {
	let (mut grants, mut holdings) = (Vec::new(), Vec::new());
	for role in &permissions.roles {
		match role.how {
			HeldHow::Grant { grant_id, .. } => grants.push(grant_id),
			HeldHow::Direct { holding_id, .. } => holdings.push(holding_id),
		}
	}
	grants.sort_unstable();
	grants.dedup();
	holdings.sort_unstable();
	holdings.dedup();
	if let Err(err) = Grant::stamp_used(conn, &grants, now, STAMP_EVERY).await {
		warn!("failed to note the grants a request was held through: {err}");
	}
	if let Err(err) = Holding::stamp_used(conn, &holdings, now, STAMP_EVERY).await {
		warn!("failed to note the holdings a request was held through: {err}");
	}
}

/// Decide the request by the caller's effective permissions, and leave the
/// [`Caller`] in its extensions.
// spec: ACC#requests
pub async fn enforce(
	State(state): State<AccessState>,
	request: Request,
	next: Next,
) -> Result<Response> {
	let path = request
		.extensions()
		.get::<MatchedPath>()
		.map(|matched| matched.as_str().to_owned())
		.unwrap_or_else(|| request.uri().path().to_owned());
	let path = path
		.strip_prefix(state.mount)
		.map(str::to_owned)
		.unwrap_or(path);

	let Some(need) = state.map.need(request.method(), &path) else {
		// A route that declares nothing is the server failing to recognise its
		// own route, not one that asks nothing of its caller: refused. A path
		// the surface serves under another method is the router's to refuse.
		if state.map.knows_path(&path) {
			return Ok(next.run(request).await);
		}
		tracing::error!(%path, method = %request.method(), "no permission declaration for this route; refusing");
		return Err(AppError::custom(format!(
			"no permission is declared for {path}"
		)));
	};

	if matches!(need, Need::Anonymous) {
		return Ok(next.run(request).await);
	}

	let (mut parts, body) = request.into_parts();
	let mut conn = state.db.get().await?;
	let caller = match caller_of(&state, &mut parts, &mut conn).await {
		Ok(Some(caller)) => Some(caller),
		Ok(None) => None,
		Err(err) if matches!(need, Need::Open) && no_credential(&err) => None,
		Err(err) => return Err(err),
	};

	let Some(caller) = caller else {
		return match need {
			Need::Open | Need::Anonymous => {
				drop(conn);
				Ok(next.run(Request::from_parts(parts, body)).await)
			}
			Need::Permission { .. } => Err(match state.path {
				AccessPath::Operator => AppError::AuthMissingHeader("Tailscale-User-Login"),
				AccessPath::TailnetDevice => AppError::AuthTailnetIdentityMissing,
				AccessPath::InternetDevice => AppError::AuthMissingCertificate,
			}),
		};
	};

	admit(&mut conn, &caller, need).await?;
	note_matched(&mut conn, &caller).await;

	// Recording the connection is part of accepting the request, not a
	// condition of it: history the caller cannot influence must not decide it.
	// spec: HST#recording-a-connection
	if state.path != AccessPath::Operator {
		let ip = {
			use axum::RequestPartsExt as _;
			parts
				.extract::<axum_client_ip::ClientIp>()
				.await
				.map(|ip| ip.0)
				.unwrap_or(std::net::IpAddr::V6(std::net::Ipv6Addr::UNSPECIFIED))
		};
		let user_agent = parts
			.headers
			.get(http::header::USER_AGENT)
			.and_then(|value| value.to_str().ok())
			.map(ToOwned::to_owned);
		if let Err(err) = (NewDeviceConnection {
			device_id: caller.principal.id,
			ip: ip.into(),
			user_agent,
		})
		.create(&mut conn)
		.await
		{
			warn!(principal = %caller.principal.id, "failed to record a connection: {err}");
		}
	}
	drop(conn);

	parts.extensions.insert(Arc::new(caller));
	Ok(next.run(Request::from_parts(parts, body)).await)
}

/// Leave the [`Caller`] in the extensions of a request that presents a
/// credential, for a route outside the documented API that answers a caller it
/// does not require. A request that presents none goes through without one; one
/// that presents a credential Canopy refuses is refused.
pub async fn identify(
	State(state): State<AccessState>,
	request: Request,
	next: Next,
) -> Result<Response> {
	let (mut parts, body) = request.into_parts();
	let mut conn = state.db.get().await?;
	match caller_of(&state, &mut parts, &mut conn).await {
		Ok(Some(caller)) => {
			note_matched(&mut conn, &caller).await;
			parts.extensions.insert(Arc::new(caller));
		}
		Ok(None) => {}
		Err(err) if no_credential(&err) => {}
		Err(err) => return Err(err),
	}
	drop(conn);
	Ok(next.run(Request::from_parts(parts, body)).await)
}

/// Refuse a request to the operator surface that carries no operator identity,
/// without matching it to a principal.
///
/// For what sits beside the documented API and reaches no handler of it: the
/// API document, which names the permission every route needs, the Swagger UI
/// over it, and the SPA. The API itself is held to a permission by [`enforce`],
/// which reads the identity properly; this only keeps a caller that is not an
/// operator at all, a tagged device among them, from reading the surface. It
/// looks at the header alone, so serving the SPA stays one response and not a
/// permission resolution per asset.
// spec: ACC#requests
pub async fn require_operator_identity(request: Request, next: Next) -> Result<Response> {
	if resolve::use_dev_identity()
		|| request
			.headers()
			.contains_key(resolve::TAILSCALE_USER_LOGIN)
	{
		return Ok(next.run(request).await);
	}
	Err(AppError::AuthMissingHeader(resolve::TAILSCALE_USER_LOGIN))
}

/// Match the request to a principal and leave the [`Caller`] in its extensions,
/// without holding the request to a permission: for a mount whose handlers
/// decide what the caller may do, as the fleet query interface's tools do.
// spec: ACC#requests
pub async fn authenticate(
	State(state): State<AccessState>,
	request: Request,
	next: Next,
) -> Result<Response> {
	let (mut parts, body) = request.into_parts();
	let mut conn = state.db.get().await?;
	let Some(caller) = caller_of(&state, &mut parts, &mut conn).await? else {
		return Err(match state.path {
			AccessPath::Operator => AppError::AuthMissingHeader("Tailscale-User-Login"),
			AccessPath::TailnetDevice => AppError::AuthTailnetIdentityMissing,
			AccessPath::InternetDevice => AppError::AuthMissingCertificate,
		});
	};
	note_matched(&mut conn, &caller).await;
	drop(conn);
	parts.extensions.insert(Arc::new(caller));
	Ok(next.run(Request::from_parts(parts, body)).await)
}
