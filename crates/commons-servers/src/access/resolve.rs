//! Matching a request to one principal, by the one means the path it arrives on
//! fixes (spec ACC#requests).

use std::{collections::BTreeMap, time::Duration};

use axum::RequestPartsExt as _;
use axum_client_ip::ClientIp;
use commons_errors::{AppError, Result};
use database::access::{
	credentials::{Credential, CredentialKind, Presented},
	principals::Principal,
};
use diesel_async::AsyncPgConnection;
use http::{HeaderMap, header, request::Parts};
use jiff::Timestamp;
use uuid::Uuid;

use super::{caller::Matched, github::GithubVerifier};
use crate::{
	device_auth::mtls::{self, ClientCertHeader},
	tailnet_directory::{TailnetDirectory, is_tailnet_ip},
};

pub(crate) const TAILSCALE_USER_LOGIN: &str = "Tailscale-User-Login";
const TAILSCALE_USER_NAME: &str = "Tailscale-User-Name";
const TAILSCALE_USER_PROFILE_PIC: &str = "Tailscale-User-Profile-Pic";

/// How stale a principal's or credential's last match may get before a request
/// notes it again, so the request path does not write on every request.
pub const STAMP_EVERY: Duration = Duration::from_secs(60);

/// Debug-only opt-in that makes the operator path authenticate from the real
/// `Tailscale-User-*` request headers instead of acting as a fixed
/// administrator. Setting it lets a test choose its own login per request and
/// resolve its permissions through the real holdings and tailnet policy.
///
/// The `cfg!(debug_assertions)` guard around every use is compiled out of
/// release builds, so this variable has no effect there: production always
/// authenticates, and no misconfiguration can bypass it.
const TRUST_HEADERS_ENV: &str = "CANOPY_TRUST_TAILSCALE_HEADERS";

/// Whether to skip authentication and act as the fixed administrator.
///
/// Only ever true in debug builds, and only when the caller has not opted into
/// trusting real headers. Always false in release.
///
/// Public because the safety-mode boundary defers to it the same way: with the
/// fixed administrator in play a request is treated as holding a danger-mode
/// session, so the existing test suite reaches graded handlers without driving
/// a session.
pub fn use_dev_identity() -> bool {
	cfg!(debug_assertions) && !trust_real_headers()
}

fn trust_real_headers() -> bool {
	std::env::var(TRUST_HEADERS_ENV)
		.map(|v| !v.trim().is_empty())
		.unwrap_or(false)
}

/// A principal and how it was matched.
#[derive(Clone, Debug)]
pub struct Resolved {
	pub principal: Principal,
	pub matched: Matched,
}

fn decoded(value: &http::HeaderValue) -> Result<String> {
	rfc2047_decoder::decode(value.as_bytes()).or_else(|_| {
		value
			.to_str()
			.map_err(|err| AppError::custom(format!("invalid header format: {err}")))
			.map(ToOwned::to_owned)
	})
}

/// The tailnet user identity a request carries.
struct UserIdentity {
	login: String,
	name: String,
	profile_pic: Option<String>,
}

fn user_identity(headers: &HeaderMap) -> Result<UserIdentity> {
	let required = |header: &'static str| {
		headers
			.get(header)
			.ok_or(AppError::AuthMissingHeader(header))
			.and_then(decoded)
	};
	Ok(UserIdentity {
		login: required(TAILSCALE_USER_LOGIN)?,
		name: required(TAILSCALE_USER_NAME)?,
		profile_pic: headers
			.get(TAILSCALE_USER_PROFILE_PIC)
			.map(decoded)
			.transpose()?,
	})
}

/// Choose the one live credential a request matches, and its principal.
///
/// Refuses where the credentials match no principal, match only revoked ones, or
/// match more than one principal, naming each, and where the principal is
/// suspended.
// spec: ACC#requests
async fn pick(
	conn: &mut AsyncPgConnection,
	credentials: Vec<Credential>,
	none: AppError,
) -> Result<(Credential, Principal)> {
	if credentials.is_empty() {
		return Err(none);
	}
	let live: Vec<Credential> = credentials
		.into_iter()
		.filter(Credential::is_live)
		.collect();
	if live.is_empty() {
		return Err(AppError::AuthCredentialRevoked);
	}

	let ids: Vec<Uuid> = live
		.iter()
		.map(|credential| credential.principal_id)
		.collect();
	let principals: BTreeMap<Uuid, Principal> = Principal::get_many(conn, &ids)
		.await?
		.into_iter()
		.map(|principal| (principal.id, principal))
		.collect();
	if principals.len() > 1 {
		let names: Vec<&str> = principals
			.values()
			.map(|principal| principal.name.as_str())
			.collect();
		return Err(AppError::AuthPrincipalsAmbiguous(names.join(", ")));
	}
	let credential = live
		.into_iter()
		.next()
		.expect("a live credential was found above");
	let principal = principals
		.into_values()
		.next()
		.ok_or_else(|| AppError::custom("a credential's principal is missing"))?;
	if !principal.is_live() {
		return Err(AppError::AuthPrincipalSuspended);
	}
	Ok((credential, principal))
}

/// The operator path: the tailnet user identity the request carries.
// spec: ACC#credentials
pub async fn operator(parts: &Parts, conn: &mut AsyncPgConnection) -> Result<Resolved> {
	let user = user_identity(&parts.headers)?;
	let held = Credential::matching(conn, Presented::Login(&user.login)).await?;
	let (credential_id, principal) = if held.is_empty() {
		// The person is made on their first request, with the login credential
		// that matches every one after it.
		let principal = Principal::person_for_login(conn, &user.login).await?;
		let made = Credential::matching(conn, Presented::Login(&user.login))
			.await?
			.into_iter()
			.find(Credential::is_live)
			.map(|credential| credential.id);
		(made, principal)
	} else {
		let (credential, principal) = pick(
			conn,
			held,
			AppError::AuthMissingHeader(TAILSCALE_USER_LOGIN),
		)
		.await?;
		(Some(credential.id), principal)
	};
	if !principal.is_live() {
		return Err(AppError::AuthPrincipalSuspended);
	}
	let Some(credential_id) = credential_id else {
		return Err(AppError::AuthMissingHeader(TAILSCALE_USER_LOGIN));
	};
	Ok(Resolved {
		principal,
		matched: Matched::Person {
			login: user.login,
			name: user.name,
			profile_pic: user.profile_pic,
			credential_id,
		},
	})
}

/// The tailnet device path: the calling node, by its address, matched by its own
/// credential or by one of its tags. `None` where the request is not from a
/// node the tailnet knows.
// spec: ACC#tailnet-tag
pub async fn tailnet(
	parts: &mut Parts,
	conn: &mut AsyncPgConnection,
	directory: &TailnetDirectory,
) -> Result<Option<Resolved>> {
	let Ok(ClientIp(ip)) = parts.extract::<ClientIp>().await else {
		return Ok(None);
	};
	if !is_tailnet_ip(ip) {
		return Ok(None);
	}
	let Some(node) = directory
		.lookup(ip)
		.await
		.map_err(|_| AppError::AuthTailnetDirectoryUnavailable)?
	else {
		return Ok(None);
	};

	let mut credentials = Credential::matching(conn, Presented::Node(&node.node_id)).await?;
	credentials.extend(Credential::matching(conn, Presented::Tags(&node.tags)).await?);
	if credentials.is_empty() {
		return Ok(None);
	}
	let (credential, principal) =
		pick(conn, credentials, AppError::AuthTailnetIdentityMissing).await?;
	let matched = match credential.kind {
		CredentialKind::TailnetTag { .. } => Matched::Tag {
			credential_id: credential.id,
			node_id: node.node_id,
			node_name: node.node_name,
		},
		_ => Matched::Credential {
			credential_id: credential.id,
		},
	};
	Ok(Some(Resolved { principal, matched }))
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
	let (scheme, token) = headers
		.get(header::AUTHORIZATION)?
		.to_str()
		.ok()?
		.split_once(' ')?;
	scheme
		.eq_ignore_ascii_case("bearer")
		.then_some(token.trim())
}

/// The principal that holds `key` as an enrolled key credential: by a client
/// certificate on the device API, and by the connection a Kubernetes cluster's
/// relay makes.
// spec: ACC#credentials
pub async fn enrolled_key(conn: &mut AsyncPgConnection, key: &[u8]) -> Result<Resolved> {
	let credentials = Credential::matching(conn, Presented::Key(key)).await?;
	let (credential, principal) =
		pick(conn, credentials, AppError::AuthCertificateNotFound).await?;
	Ok(Resolved {
		principal,
		matched: Matched::Credential {
			credential_id: credential.id,
		},
	})
}

/// The internet device path: a client certificate by its public key, or with no
/// certificate a GitHub Actions identity token. `None` where the request
/// presents neither.
// spec: ACC#github-actions-claim
pub async fn internet(
	parts: &Parts,
	conn: &mut AsyncPgConnection,
	trusted: ClientCertHeader,
	github: Option<&GithubVerifier>,
) -> Result<Option<Resolved>> {
	if let Some(key) = mtls::spki_from_headers(&parts.headers, trusted)? {
		return enrolled_key(conn, &key).await.map(Some);
	}

	// A fleet query access token is not admitted to the device API.
	let Some(token) = bearer(&parts.headers)
		.filter(|token| !token.starts_with(database::access::credentials::TOKEN_PREFIX))
	else {
		return Ok(None);
	};
	let Some(github) = github else {
		return Err(AppError::AuthGithubTokenRefused(
			"this Canopy instance does not accept GitHub Actions tokens".into(),
		));
	};
	let claims = github.verify(token).await?;
	let credentials: Vec<Credential> = Credential::matching(
		conn,
		Presented::GithubWorkflow {
			repository: &claims.repository,
			workflow_file: &claims.workflow_file,
		},
	)
	.await?
	.into_iter()
	.filter(|credential| match &credential.kind {
		CredentialKind::GithubActions { environment, .. } => {
			environment.is_none() || *environment == claims.environment
		}
		_ => false,
	})
	.collect();
	let (credential, principal) = pick(
		conn,
		credentials,
		AppError::AuthGithubTokenRefused(format!(
			"no credential names the workflow {} of {}{}",
			claims.workflow_file,
			claims.repository,
			claims
				.environment
				.as_deref()
				.map(|environment| format!(" in {environment}"))
				.unwrap_or_default()
		)),
	)
	.await?;
	Ok(Some(Resolved {
		principal,
		matched: Matched::Credential {
			credential_id: credential.id,
		},
	}))
}

/// The internet path of the fleet query interface: a fleet query access token.
// spec: MCP#access
pub async fn fleet_query_token(
	conn: &mut AsyncPgConnection,
	token: &str,
	now: Timestamp,
) -> Result<Resolved> {
	use database::access::principals::PrincipalKind;

	let digest = database::access::credentials::token_digest(token);
	let credentials: Vec<Credential> = Credential::matching(conn, Presented::Token(&digest))
		.await?
		.into_iter()
		.filter(|credential| match &credential.kind {
			CredentialKind::BearerToken { expires_at, .. } => *expires_at > now,
			_ => false,
		})
		.collect();
	let (credential, principal) = pick(conn, credentials, AppError::AuthTokenNotValid).await?;
	if principal.kind != PrincipalKind::FleetQueryAgent {
		return Err(AppError::AuthTokenNotValid);
	}
	Ok(Resolved {
		principal,
		matched: Matched::Credential {
			credential_id: credential.id,
		},
	})
}
