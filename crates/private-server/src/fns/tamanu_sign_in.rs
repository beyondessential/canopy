//! Signing in to a Tamanu through Canopy (TSI): a person at the PM level or
//! above is issued a one-minute token naming them, signed with the identity
//! provider's keys and encrypted to the key the Tamanu's box last
//! authenticated with, and opens the Tamanu's sign-in address with it.
// spec: TSI

use std::collections::HashMap;

use axum::{Json, extract::State};
use canopy_utoipa_axum::{router::OpenApiRouter, routes};
use commons_errors::{AppError, ProblemDetailsSchema, Result};
use commons_servers::{audit::Audit, tailscale_auth::TailscalePm};
use commons_types::Uuid;
use database::{
	audit::{Action, Record, RecordKind},
	diesel_async::AsyncPgConnection,
	identity::{self, ConfiguredKey, IdentityKey},
	tamanu_sign_in::{self, Address, Target, Unavailable},
};
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::state::AppState;

pub fn routes() -> OpenApiRouter<AppState> {
	OpenApiRouter::new().routes(routes!(read_only, audit(TamanuSignInIssued): issue))
}

/// Sign-in on one of a Tamanu's addresses, where everything a token needs is
/// held.
// spec: TSI#where-it-is-offered
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct SignInOffer {
	/// The address sign-in is chosen beside.
	pub address: Address,
	/// Whether a source reporting on the Tamanu declares it accepts sign-in
	/// tokens. Sign-in is offered where it does; elsewhere only a browser set
	/// for testing offers it.
	pub declared: bool,
}

/// The addresses sign-in can be chosen beside, for each of `applications`
/// that has any. None at all while the Canopy instance cannot sign.
// spec: TSI#where-it-is-offered
pub async fn offers(
	state: &AppState,
	conn: &mut AsyncPgConnection,
	applications: &[Uuid],
) -> Result<HashMap<Uuid, Vec<SignInOffer>>> {
	if state.identity.issuer().is_none() {
		return Ok(HashMap::new());
	}
	Ok(tamanu_sign_in::targets(conn, applications)
		.await?
		.into_iter()
		.filter_map(|(id, target)| {
			let offers: Vec<SignInOffer> = [Address::Public, Address::Tailnet]
				.into_iter()
				.filter(|address| target.sign_in_at(*address).is_ok())
				.map(|address| SignInOffer {
					address,
					declared: target.declared,
				})
				.collect();
			(!offers.is_empty()).then_some((id, offers))
		})
		.collect())
}

/// What to sign in to.
#[derive(Debug, Deserialize, ToSchema)]
pub struct IssueArgs {
	/// The Tamanu central or facility.
	pub application_id: Uuid,
	/// The address sign-in was chosen beside.
	pub address: Address,
}

/// Where to send the person.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct SignIn {
	/// The Tamanu's sign-in address, carrying the token.
	pub url: String,
	/// When the token expires.
	pub expires_at: Timestamp,
}

/// Why sign-in is refused on one of `target`'s addresses, as the person sees
/// it.
fn refusal(target: &Target, why: Unavailable) -> String {
	let name = &target.application_name;
	match why {
		Unavailable::Unnamed => format!(
			"{name} has not been named by its reporter, so it could not tell a token was for it"
		),
		Unavailable::NoKey => format!(
			"the box {name} runs on has not authenticated over mutual TLS with a key that is still active"
		),
		Unavailable::NoHttpsAddress => format!("{name} has no public address served over HTTPS"),
		Unavailable::NoTailnetAddress => format!("{name} has no tailnet address"),
	}
}

/// Sign in to a Tamanu.
///
/// Issues a token naming the caller, valid for a minute, for one Tamanu
/// central or facility at the address chosen, and returns that Tamanu's
/// sign-in address carrying it. Each call issues a token of its own.
///
/// - **404**: no live Tamanu central or facility on a machine has that id.
/// - **409**: sign-in is not offered on that address, with why.
/// - **429**: the caller or the Tamanu is at its limit on signing in.
/// - **502**: Canopy cannot sign or encrypt the token.
// spec: TSI#signing-in
#[utoipa::path(
	post,
	path = "/issue",
	operation_id = "tamanu_sign_in_issue",
	tag = "tamanu_sign_in",
	security(("tailscale-pm" = [])),
	request_body = IssueArgs,
	responses(
		(status = 200, body = SignIn),
		(status = 404, body = ProblemDetailsSchema),
		(status = 409, body = ProblemDetailsSchema),
		(status = 429, body = ProblemDetailsSchema),
		(status = 502, body = ProblemDetailsSchema),
	),
)]
pub async fn issue(
	State(state): State<AppState>,
	audit: Audit,
	TailscalePm(user): TailscalePm,
	Json(args): Json<IssueArgs>,
) -> Result<Json<SignIn>> {
	let mut conn = state.db.get().await?;
	let target = tamanu_sign_in::targets(&mut conn, &[args.application_id])
		.await?
		.remove(&args.application_id)
		.ok_or_else(|| {
			AppError::NotFound("no live Tamanu central or facility on a machine has this id".into())
		})?;
	let at = target
		.sign_in_at(args.address)
		.map_err(|why| AppError::ConflictStated(refusal(&target, why)))?;
	let Some(issuer) = state.identity.issuer() else {
		return Err(AppError::ConflictStated(
			"this Canopy instance has no issuer and signing key configured".into(),
		));
	};
	let origin = at.origin.to_owned();
	let device_key = at.key;

	// spec: TSI#signing-in
	let since = Timestamp::now()
		- SignedDuration::try_from(tamanu_sign_in::RATE_WINDOW).expect("the window fits");
	// Checked here too so a caller at a limit is refused before the key
	// service's round trip; the check that holds is the one in the audited
	// transaction below.
	if !tamanu_sign_in::within_limits(&mut conn, &user.login, target.application_id, since).await? {
		return Err(AppError::RateLimited);
	}

	let keys = issuer.keyring.keys().await;
	let observed = IdentityKey::all(&mut conn).await?;
	// Not held across the key service's round trip: the issuance is recorded in
	// the audited transaction.
	drop(conn);
	let configured: Vec<ConfiguredKey> = keys
		.iter()
		.map(|(key_ref, key)| ConfiguredKey {
			key_ref,
			kid: key.as_ref().map(|k| k.kid()),
		})
		.collect();
	// spec: TSI#signed-token
	let key = identity::signing(&configured, &observed, Timestamp::now())
		.map_err(|cannot| cannot.describe())
		.and_then(|i| {
			keys[i].1.clone().ok_or_else(|| {
				format!(
					"the signing key {} cannot be read from the key service",
					keys[i].0
				)
			})
		})
		.map_err(|why| {
			tracing::error!(%why, "tamanu-sign-in: no signing key is available");
			AppError::Upstream("no signing key is available".into())
		})?;

	// Whole seconds, as `exp` carries it, so the expiry reported and recorded
	// is the token's own.
	let now = Timestamp::from_second(Timestamp::now().as_second())
		.expect("the current second is a timestamp");
	let expires_at =
		now + SignedDuration::try_from(oidc::SIGN_IN_LIFETIME).expect("the lifetime fits");
	let sub = oidc::SignInClaims::person(&user.login);
	let jti = Uuid::new_v4().to_string();
	let claims = oidc::SignInClaims {
		iss: issuer.issuer.clone(),
		iat: now.as_second(),
		nbf: now.as_second(),
		exp: expires_at.as_second(),
		jti: jti.clone(),
		sub: sub.clone(),
		origin: origin.clone(),
		application_key: at.reported_key.to_owned(),
		application_type: target.r#type.to_string(),
	};
	let signed = oidc::encode(&key, oidc::SIGN_IN_TOKEN_TYPE, &claims)
		.await
		.map_err(|err| {
			tracing::error!(kid = key.kid(), %err, "tamanu-sign-in: signing failed");
			AppError::Upstream("the key service could not sign".into())
		})?;
	// spec: TSI#encryption
	let encrypt = || {
		Ok::<_, oidc::Error>((
			oidc::jwe::encrypt(&device_key.key_data, "JWT", signed.as_bytes())?,
			oidc::jwe::thumbprint(&device_key.key_data)?,
		))
	};
	let (token, encrypted_to) = encrypt().map_err(|err| {
		tracing::error!(key = %device_key.id, %err, "tamanu-sign-in: encryption failed");
		AppError::Upstream("the token could not be encrypted to the box's key".into())
	})?;

	// Written with the issuance and committed before the response leaves, so a
	// token whose entry cannot be written is never handed out.
	// spec: TSI#recording
	let mut tx = audit.begin().await?;
	// Counted again under the limits' locks, which this transaction holds until
	// the issuance is recorded, so concurrent issuances cannot all pass on one
	// count.
	tamanu_sign_in::lock_limits(&mut tx, &user.login, target.application_id).await?;
	if !tamanu_sign_in::within_limits(&mut tx, &user.login, target.application_id, since).await? {
		return Err(AppError::RateLimited);
	}
	if observed
		.get(key.kid())
		.is_none_or(|row| row.first_signed_at.is_none())
	{
		IdentityKey::mark_signed(&mut tx, key.kid(), &key.key_ref).await?;
	}
	tx.record(Action::TamanuSignInIssued {
		application: Record::new(
			RecordKind::Application,
			target.application_id,
			target.application_name.clone(),
		),
		machine: Record::new(
			RecordKind::Machine,
			target.machine_id,
			target.machine_name.clone(),
		),
		sub,
		jti,
		kid: key.kid().to_owned(),
		expires_at,
		encrypted_to,
		origin: origin.clone(),
	})
	.await?;

	Ok(Json(SignIn {
		url: format!("{origin}/login?token={token}"),
		expires_at,
	}))
}
