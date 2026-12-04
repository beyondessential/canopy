//! The guards over any change to access: the lockout guard and the
//! self-reduction confirmation.
//!
//! Spec: `ACC#guards`. One comparison of what every principal may do before the
//! change and after it serves both, whatever the change is.

use axum::http::StatusCode;
use commons_errors::{AppError, Result};
use commons_servers::{access::Caller, tailnet_directory::TailnetDirectory};
use database::access::{
	effective::CapabilitiesByLogin,
	guards::{Comparison, Snapshot},
	principals::{Principal, PrincipalKind},
};
use database::diesel_async::AsyncPgConnection;
use jiff::Timestamp;
use uuid::Uuid;

/// The slug of the problem that asks the caller to confirm a reduction. Its
/// detail is the [`Comparison`] as JSON.
pub const UNCONFIRMED: &str = "/errors/access-reduction-unconfirmed";

/// What everyone could do before a change, held until it is made.
pub struct AccessGuard {
	before: Snapshot,
	caller: Option<Uuid>,
	directory: Option<TailnetDirectory>,
}

/// What the tailnet policy gives each person principal, by normalised login,
/// for resolving every principal's permissions in one sweep.
pub async fn capabilities_by_login(
	conn: &mut AsyncPgConnection,
	directory: Option<&TailnetDirectory>,
) -> Result<CapabilitiesByLogin> {
	let people = match directory {
		Some(_) => Principal::list_by_kind(conn, PrincipalKind::Person).await?,
		None => Vec::new(),
	};
	Ok(capabilities_of(&people, directory).await)
}

/// As [`capabilities_by_login`], for a caller that already holds the principals:
/// the sweep and the guard's snapshot each list them, so they do not list them
/// again here.
pub async fn capabilities_of(
	principals: &[Principal],
	directory: Option<&TailnetDirectory>,
) -> CapabilitiesByLogin {
	let mut by_login = CapabilitiesByLogin::default();
	let Some(directory) = directory else {
		return by_login;
	};
	for person in principals
		.iter()
		.filter(|principal| principal.kind == PrincipalKind::Person)
	{
		if let Some(values) = directory.capabilities_by_policy(&person.name).await {
			by_login.0.insert(
				database::access::principals::normalise_login(&person.name),
				values,
			);
		}
	}
	by_login
}

/// What everyone may do now, with the tailnet policy's values for each person
/// taken from the principals the snapshot itself reads.
async fn snapshot(
	conn: &mut AsyncPgConnection,
	directory: Option<&TailnetDirectory>,
) -> Result<Snapshot> {
	Snapshot::take_with(conn, Timestamp::now(), async |all| {
		let capabilities = capabilities_of(&all, directory).await;
		(all, capabilities)
	})
	.await
}

impl AccessGuard {
	/// Take what everyone may do now.
	pub async fn begin(
		conn: &mut AsyncPgConnection,
		directory: Option<&TailnetDirectory>,
		caller: &Caller,
	) -> Result<Self> {
		// Every access change takes this before it reads, so two at once cannot
		// each see the administrator the other is about to take away.
		// spec: ACC#guards
		database::access::guards::lock_access(conn).await?;
		Ok(Self {
			before: snapshot(conn, directory).await?,
			caller: (!caller.matched_dev()).then_some(caller.principal.id),
			directory: directory.cloned(),
		})
	}

	/// Compare what everyone may do now with what they could, and refuse the
	/// change, which the caller's transaction then rolls back, where it would
	/// leave nobody able to edit principals and roles, or would take from the
	/// caller a permission it has not confirmed losing.
	pub async fn finish(self, conn: &mut AsyncPgConnection, confirmed: bool) -> Result<Comparison> {
		let after = snapshot(conn, self.directory.as_ref()).await?;
		let comparison = Comparison::of(&self.before, &after, self.caller);

		if comparison.lockout {
			return Err(AppError::ConflictStated(
				"this change would leave nobody able to edit principals and roles".into(),
			));
		}
		if !comparison.caller.is_empty() && !confirmed {
			return Err(AppError::problem(
				StatusCode::CONFLICT,
				UNCONFIRMED,
				"this change would take permissions from you",
				serde_json::to_string(&comparison)
					.map_err(|err| AppError::custom(err.to_string()))?,
			));
		}
		Ok(comparison)
	}
}
