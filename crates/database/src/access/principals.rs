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

#[derive(Clone, Debug, Serialize, Queryable, Selectable, utoipa::ToSchema)]
#[diesel(table_name = crate::schema::principals)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct Principal {
	pub id: Uuid,
	#[diesel(deserialize_as = jiff_diesel::Timestamp)]
	#[schema(value_type = String)]
	pub created_at: Timestamp,
	#[diesel(deserialize_as = jiff_diesel::Timestamp)]
	#[schema(value_type = String)]
	pub updated_at: Timestamp,
	pub kind: PrincipalKind,
	/// Unique among principals, ignoring case.
	pub name: String,
	#[diesel(deserialize_as = jiff_diesel::NullableTimestamp)]
	#[schema(value_type = Option<String>)]
	pub suspended_at: Option<Timestamp>,
	pub suspended_by: Option<String>,
	pub suspended_reason: Option<String>,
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
}
