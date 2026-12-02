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
}
