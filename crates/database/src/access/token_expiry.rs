//! The rotation alert for bearer tokens nearing their fixed one-year expiry.
//!
//! Spec: `MCP`, "Access tokens".

use commons_errors::{AppError, Result};
use diesel::prelude::*;
use diesel_async::{AsyncPgConnection, RunQueryDsl};
use jiff::{SignedDuration, Timestamp};

/// How far ahead of expiry the fleet-wide rotation alert raises.
pub const EXPIRY_ALERT_LEAD: SignedDuration = SignedDuration::from_hours(15 * 24);

/// The `(CANOPY_SOURCE, ref)` alert key for token rotation. Like the backup
/// refs, this is a contract: silences and Slack messages reference it.
pub const EXPIRY_REF: &str = "mcp-token-expiry";

pub const EXPIRY_DOC: &str = "## Description

One or more fleet query access tokens (bearer tokens agents use against the public /mcp endpoint) are inside the rotation lead window of their fixed one-year expiry.

## Results

- **fail** — an un-revoked token expires soon (or has expired); recovers once every such token is rotated or revoked.

## Solve

Mint a replacement token on its fleet query agent in Settings, update the agent using the old one, then revoke it. The message lists each expiring token by its agent and name.";

/// A live bearer token inside the alert lead of its expiry.
#[derive(Debug)]
pub struct ExpiringToken {
	/// The fleet query agent that holds it.
	pub principal: String,
	/// What the token is called, if it has a name.
	pub name: Option<String>,
	/// Who minted it.
	pub minted_by: Option<String>,
	pub expires_at: Timestamp,
}

/// Un-revoked bearer tokens within [`EXPIRY_ALERT_LEAD`] of expiry, already
/// expired ones included, so a lapsed-but-unrotated token keeps alerting.
pub async fn expiring_soon(db: &mut AsyncPgConnection) -> Result<Vec<ExpiringToken>> {
	use crate::schema::{credentials as c, principals as p};

	let horizon = Timestamp::now()
		.checked_add(EXPIRY_ALERT_LEAD)
		.map_err(|e| AppError::custom(format!("bad alert lead: {e}")))?;
	let rows: Vec<(
		String,
		Option<String>,
		Option<String>,
		Option<jiff_diesel::Timestamp>,
	)> = c::table
		.inner_join(p::table)
		.filter(c::kind.eq("bearer_token"))
		.filter(c::revoked_at.is_null())
		.filter(c::expires_at.lt(jiff_diesel::Timestamp::from(horizon)))
		.order(c::expires_at.asc())
		.select((p::name, c::name, c::created_by, c::expires_at))
		.load(db)
		.await
		.map_err(AppError::from)?;
	rows.into_iter()
		.map(|(principal, name, minted_by, expires_at)| {
			Ok(ExpiringToken {
				principal,
				name,
				minted_by,
				expires_at: expires_at
					.ok_or_else(|| AppError::custom("a bearer token has no expiry"))?
					.to_jiff(),
			})
		})
		.collect()
}

/// Rotation alert, run from the monitor loop: a [self-alert](crate::self_alerts)
/// — one coalescing record, one notification per raise/recovery, never one per
/// group. Active while any un-revoked token is inside [`EXPIRY_ALERT_LEAD`] of
/// its expiry; recovers when none are. Idle sweeps write nothing.
pub async fn sweep_token_expiry(db: &mut AsyncPgConnection) -> Result<usize> {
	use commons_types::status::CheckResult;

	let expiring = expiring_soon(db).await?;

	if expiring.is_empty() {
		return Ok(crate::self_alerts::recover(
			db,
			EXPIRY_REF,
			"all fleet query access tokens rotated or revoked",
		)
		.await?
		.map(|_| 1)
		.unwrap_or(0));
	}

	let now = Timestamp::now();
	let message = expiring
		.iter()
		.map(|token| {
			let days =
				(token.expires_at.duration_since(now).as_secs_f64() / 86_400.0).ceil() as i64;
			let when = token.expires_at.strftime("%Y-%m-%d");
			let relative = if days > 0 {
				format!("in {days} day{}", if days == 1 { "" } else { "s" })
			} else {
				format!("{} days ago", -days)
			};
			let name = token
				.name
				.as_deref()
				.map(|name| format!(" \"{name}\""))
				.unwrap_or_default();
			let by = token
				.minted_by
				.as_deref()
				.map(|by| format!(" (minted by {by})"))
				.unwrap_or_default();
			format!(
				"Access token{name} of fleet query agent {}{by} expires {when} ({relative}); \
				 mint a replacement in Settings and update the agent using it.",
				token.principal,
			)
		})
		.collect::<Vec<_>>()
		.join("\n");

	crate::self_alerts::raise(
		db,
		EXPIRY_REF,
		CheckResult::Failed,
		CheckResult::Failed,
		false,
		Some(EXPIRY_DOC),
		"Fleet query access token nearing expiry",
		&message,
	)
	.await?;
	Ok(1)
}
