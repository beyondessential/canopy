//! Principals: the identities Canopy knows, which hold credentials and roles
//! and are the actors the audit log names.
//!
//! Spec: `ACC#principals`.

use commons_errors::{AppError, Result};
use diesel::prelude::*;
use diesel_async::{AsyncPgConnection, RunQueryDsl};
use jiff::Timestamp;
use serde::Serialize;
use uuid::Uuid;

use super::text_enum;

/// A login as Canopy compares it: without surrounding space, lowercased.
// spec: ACCGRT#resolving-policy-sources
pub fn normalise_login(login: &str) -> String {
	login.trim().to_lowercase()
}

/// Whether `login` is shaped as a tailnet login or an email address: one `@`
/// with text either side, and nothing a login never carries (whitespace, angle
/// brackets). Anything else could never match a caller's identity.
// spec: GRP#project-details
pub fn is_login_shaped(login: &str) -> bool {
	match login.split_once('@') {
		Some((local, domain)) => {
			!local.is_empty()
				&& !domain.is_empty()
				&& !domain.contains('@')
				&& !login.contains(|c: char| c.is_whitespace() || c == '<' || c == '>')
		}
		None => false,
	}
}

text_enum! {
	/// What a principal is, which decides the credentials it may hold.
	pub enum PrincipalKind {
		/// A person, made by Canopy from a tailnet login.
		Person = "person",
		/// A machine, bound to one machine.
		Machine = "machine",
		/// A service that is not a machine.
		Service = "service",
		/// A CI workflow.
		CiWorkflow = "ci_workflow",
		/// A client of the fleet query interface.
		FleetQueryAgent = "fleet_query_agent",
	}
}

/// One identity known to Canopy: the actor the audit log names.
#[derive(Clone, Debug, Serialize, Queryable, Selectable, utoipa::ToSchema)]
#[diesel(table_name = crate::schema::principals)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct Principal {
	/// The principal's identifier.
	pub id: Uuid,
	/// When the principal was made.
	#[diesel(deserialize_as = jiff_diesel::Timestamp)]
	#[schema(value_type = String)]
	pub created_at: Timestamp,
	/// When it last changed.
	#[diesel(deserialize_as = jiff_diesel::Timestamp)]
	#[schema(value_type = String)]
	pub updated_at: Timestamp,
	/// What the principal is.
	pub kind: PrincipalKind,
	/// Unique among principals, ignoring case.
	pub name: String,
	/// When it was suspended, if it is.
	#[diesel(deserialize_as = jiff_diesel::NullableTimestamp)]
	#[schema(value_type = Option<String>)]
	pub suspended_at: Option<Timestamp>,
	/// Who suspended it.
	pub suspended_by: Option<String>,
	/// Why it was suspended.
	pub suspended_reason: Option<String>,
	/// When a request last matched the principal.
	#[diesel(deserialize_as = jiff_diesel::NullableTimestamp)]
	#[schema(value_type = Option<String>)]
	pub last_matched_at: Option<Timestamp>,
}

impl Principal {
	/// Whether the principal is live: not suspended.
	// spec: ACC#live-principal
	pub fn is_live(&self) -> bool {
		self.suspended_at.is_none()
	}

	pub async fn get(conn: &mut AsyncPgConnection, id: Uuid) -> Result<Self> {
		use crate::schema::principals;

		principals::table
			.find(id)
			.select(Self::as_select())
			.first(conn)
			.await
			.map_err(AppError::from)
	}

	/// The principal named `name`, compared ignoring case.
	pub async fn find_by_name(conn: &mut AsyncPgConnection, name: &str) -> Result<Option<Self>> {
		use crate::schema::principals;

		principals::table
			.filter(super::lower(principals::name).eq(name.to_lowercase()))
			.select(Self::as_select())
			.first(conn)
			.await
			.optional()
			.map_err(AppError::from)
	}

	/// Whether a person principal holds a live tailnet login credential for
	/// `login`, ignoring case.
	pub async fn has_person(conn: &mut AsyncPgConnection, login: &str) -> Result<bool> {
		use super::credentials::{Credential, Presented};

		Ok(Credential::matching(conn, Presented::Login(login))
			.await?
			.iter()
			.any(Credential::is_live))
	}

	/// Every principal of `kind`, by name.
	pub async fn list_by_kind(
		conn: &mut AsyncPgConnection,
		kind: PrincipalKind,
	) -> Result<Vec<Self>> {
		use crate::schema::principals;

		principals::table
			.filter(principals::kind.eq(kind))
			.order(principals::name.asc())
			.select(Self::as_select())
			.load(conn)
			.await
			.map_err(AppError::from)
	}

	/// The principals of `ids`.
	pub async fn get_many(conn: &mut AsyncPgConnection, ids: &[Uuid]) -> Result<Vec<Self>> {
		use crate::schema::principals;

		principals::table
			.filter(principals::id.eq_any(ids))
			.select(Self::as_select())
			.load(conn)
			.await
			.map_err(AppError::from)
	}

	/// The person principal for `login`, made, with its tailnet login
	/// credential, if this is the first the login is seen.
	///
	/// A login is compared ignoring case, and a person is named by it as it
	/// first arrived. Where the login's credential has been revoked and no live
	/// one holds it, the revoked credential's principal is returned, for the
	/// caller to refuse.
	// spec: ACC#principals
	pub async fn person_for_login(conn: &mut AsyncPgConnection, login: &str) -> Result<Self> {
		use super::credentials::{Credential, Presented};
		use crate::schema::{credentials, principals};
		use diesel_async::AsyncConnection as _;

		let login = login.trim();
		for attempt in 0..2 {
			let held = Credential::matching(conn, Presented::Login(login)).await?;
			let live = held.iter().find(|credential| credential.is_live());
			if let Some(credential) = live.or_else(|| held.iter().next()) {
				return Self::get(conn, credential.principal_id).await;
			}

			// The name is the login, and the unique index holds it: a principal
			// of another kind already carrying it would fail the insert on both
			// attempts, 500ing every request this person makes. Say what is in
			// the way instead.
			if let Some(held) = Self::find_by_name(conn, login).await?
				&& held.kind != PrincipalKind::Person
			{
				return Err(AppError::ConflictStated(format!(
					"the {} principal named {login} holds the name of this login",
					held.kind
				)));
			}

			let made = conn
				.transaction::<Self, AppError, _>(async |conn| {
					let principal: Self = diesel::insert_into(principals::table)
						.values((
							principals::kind.eq(PrincipalKind::Person),
							principals::name.eq(login),
						))
						.returning(Self::as_select())
						.get_result(conn)
						.await
						.map_err(AppError::from)?;
					diesel::insert_into(credentials::table)
						.values((
							credentials::principal_id.eq(principal.id),
							credentials::kind.eq("tailnet_login"),
							credentials::login.eq(login),
						))
						.execute(conn)
						.await
						.map_err(AppError::from)?;
					Ok(principal)
				})
				.await;
			match made {
				Ok(principal) => return Ok(principal),
				// A concurrent first request made the person first.
				Err(_) if attempt == 0 => continue,
				Err(err) => return Err(err),
			}
		}
		unreachable!("the second attempt returns")
	}

	/// Note that the principal made a request, unless it was noted within
	/// `every`, so the request path does not write on every request.
	pub async fn stamp_matched(
		conn: &mut AsyncPgConnection,
		id: Uuid,
		now: Timestamp,
		every: std::time::Duration,
	) -> Result<()> {
		use crate::schema::principals as p;

		let stale = now - jiff::SignedDuration::try_from(every).unwrap_or_default();
		diesel::update(p::table.find(id))
			.filter(
				p::last_matched_at
					.is_null()
					.or(p::last_matched_at.lt(Some(jiff_diesel::Timestamp::from(stale)))),
			)
			.set(p::last_matched_at.eq(Some(jiff_diesel::Timestamp::from(now))))
			.execute(conn)
			.await
			.map_err(AppError::from)?;
		Ok(())
	}

	/// Whether a machine is bound to the principal, live or archived.
	// spec: ACC#bound-principal
	pub async fn is_bound(conn: &mut AsyncPgConnection, id: Uuid) -> Result<bool> {
		use crate::schema::machines;

		diesel::select(diesel::dsl::exists(
			machines::table.filter(machines::device_id.eq(Some(id))),
		))
		.get_result(conn)
		.await
		.map_err(AppError::from)
	}

	/// Make a principal of a kind an administrator creates: a service, a CI
	/// workflow or a fleet query agent.
	// spec: ACC#principals
	/// What a name race reads as: the check above passed for two creates at
	/// once and the index refused the loser, which is a conflict, not a fault.
	const NAME_TAKEN: &str = "a principal already has this name";

	pub async fn create(
		conn: &mut AsyncPgConnection,
		kind: PrincipalKind,
		name: &str,
	) -> Result<Self> {
		use crate::schema::principals;

		if !matches!(
			kind,
			PrincipalKind::Service | PrincipalKind::CiWorkflow | PrincipalKind::FleetQueryAgent
		) {
			return Err(AppError::BadRequest(format!(
				"an administrator does not create a principal of the {kind} kind"
			)));
		}
		let name = name.trim();
		if name.is_empty() {
			return Err(AppError::BadRequest(
				"a principal's name is not blank".into(),
			));
		}
		if is_login_shaped(name) {
			return Err(AppError::BadRequest(format!(
				"{name} reads as a login, which names the person Canopy makes for it"
			)));
		}
		if Self::find_by_name(conn, name).await?.is_some() {
			return Err(AppError::ConflictStated(format!(
				"a principal is already named {name}"
			)));
		}
		let made = diesel::insert_into(principals::table)
			.values((principals::kind.eq(kind), principals::name.eq(name)))
			.returning(Self::as_select())
			.get_result(conn)
			.await
			.map_err(|err| match err {
				diesel::result::Error::DatabaseError(
					diesel::result::DatabaseErrorKind::UniqueViolation,
					_,
				) => AppError::ConflictStated(Self::NAME_TAKEN.into()),
				other => AppError::from(other),
			})?;
		Ok(made)
	}

	/// Delete a principal an administrator created, revoking every credential it
	/// holds and ending every holding it has. Returns how many of each.
	// spec: ACC#principals
	/// What still names the principal as the device it was, in the words an
	/// operator reads, or `None` where nothing does.
	async fn device_records(conn: &mut AsyncPgConnection, id: Uuid) -> Result<Option<String>> {
		use crate::schema::{
			artifacts, backup_credential_issuances, backup_restore_checks, backup_run_progress,
			backup_runs, kubernetes_clusters, machines, restore_replicas, versions,
		};

		macro_rules! count {
			($table:ident, $column:ident, $what:literal) => {
				let n: i64 = $table::table
					.filter($table::$column.eq(id))
					.count()
					.get_result(conn)
					.await
					.map_err(AppError::from)?;
				if n > 0 {
					return Ok(Some(format!("{n} {}", $what)));
				}
			};
		}

		count!(
			kubernetes_clusters,
			relay_identity_id,
			"Kubernetes clusters it relays for"
		);
		count!(machines, device_id, "machines bound to it");
		count!(backup_runs, device_id, "backup runs it reported");
		count!(
			backup_run_progress,
			device_id,
			"backup run progress reports"
		);
		count!(
			backup_credential_issuances,
			device_id,
			"backup credential issuances"
		);
		count!(
			backup_restore_checks,
			consumer_device_id,
			"restore checks it reported"
		);
		count!(
			restore_replicas,
			consumer_device_id,
			"restore replicas it consumes"
		);
		count!(versions, device_id, "versions it published");
		count!(artifacts, device_id, "artifacts it registered");
		Ok(None)
	}

	pub async fn delete(conn: &mut AsyncPgConnection, id: Uuid) -> Result<(Self, usize, usize)> {
		use crate::schema::{credentials, holdings, principals};

		let principal = Self::get(conn, id).await?;
		if matches!(
			principal.kind,
			PrincipalKind::Person | PrincipalKind::Machine
		) {
			return Err(AppError::BadRequest(format!(
				"a {} principal is not deleted: it is suspended instead",
				principal.kind
			)));
		}
		// What still points at the principal as a device decides whether it can
		// go: the cluster that names it as its relay would be deleted with it,
		// and a backup run or an artifact that names it refuses outright. An
		// administrator moves these with a merge, which is what that is for.
		// spec: ACC#principals
		if let Some(what) = Self::device_records(conn, id).await? {
			return Err(AppError::ConflictStated(format!(
				"{} still has {what}; merge it into another principal first",
				principal.name
			)));
		}
		let revoked: i64 = credentials::table
			.filter(credentials::principal_id.eq(id))
			.filter(credentials::revoked_at.is_null())
			.count()
			.get_result(conn)
			.await
			.map_err(AppError::from)?;
		let ended: i64 = holdings::table
			.filter(holdings::principal_id.eq(id))
			.count()
			.get_result(conn)
			.await
			.map_err(AppError::from)?;
		diesel::delete(principals::table.find(id))
			.execute(conn)
			.await
			.map_err(AppError::from)?;
		Ok((principal, revoked as usize, ended as usize))
	}

	/// Suspend a principal, recording who did it and why.
	// spec: ACC#suspension
	pub async fn suspend(
		conn: &mut AsyncPgConnection,
		id: Uuid,
		by: &str,
		reason: &str,
	) -> Result<Self> {
		use crate::schema::principals;

		let reason = reason.trim();
		if reason.is_empty() {
			return Err(AppError::BadRequest("a suspension gives its reason".into()));
		}
		diesel::update(principals::table.find(id))
			.set((
				principals::suspended_at.eq(Some(jiff_diesel::Timestamp::from(Timestamp::now()))),
				principals::suspended_by.eq(by),
				principals::suspended_reason.eq(reason),
			))
			.returning(Self::as_select())
			.get_result(conn)
			.await
			.map_err(AppError::from)
	}

	/// Resume a suspended principal.
	// spec: ACC#suspension
	pub async fn resume(conn: &mut AsyncPgConnection, id: Uuid) -> Result<Self> {
		use crate::schema::principals;

		diesel::update(principals::table.find(id))
			.set((
				principals::suspended_at.eq(None::<jiff_diesel::Timestamp>),
				principals::suspended_by.eq(None::<String>),
				principals::suspended_reason.eq(None::<String>),
			))
			.returning(Self::as_select())
			.get_result(conn)
			.await
			.map_err(AppError::from)
	}
}

#[cfg(test)]
mod tests {
	use super::is_login_shaped;

	#[test]
	fn a_login_has_one_at_with_text_either_side() {
		assert!(is_login_shaped("pat@example.com"));
		for bad in [
			"pat",
			"@example.com",
			"pat@",
			"a@b@c",
			"pat @example.com",
			"<pat@example.com>",
		] {
			assert!(!is_login_shaped(bad), "{bad}");
		}
	}
}
