//! Roles: named sets of permissions, held by principals.
//!
//! Spec: `ACCROL#roles`.

use std::collections::{BTreeSet, HashMap};

use commons_errors::{AppError, Result};
use diesel::prelude::*;
use diesel_async::{AsyncPgConnection, RunQueryDsl};
use jiff::Timestamp;
use serde::Serialize;
use uuid::Uuid;

use super::catalogue::{Noun, Permission, Verb};

#[derive(Clone, Debug, Serialize, Queryable, Selectable, utoipa::ToSchema)]
#[diesel(table_name = crate::schema::roles)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct Role {
	pub id: Uuid,
	/// Unique among roles, ignoring case.
	pub name: String,
	#[diesel(deserialize_as = jiff_diesel::Timestamp)]
	#[schema(value_type = String)]
	pub created_at: Timestamp,
	#[diesel(deserialize_as = jiff_diesel::Timestamp)]
	#[schema(value_type = String)]
	pub updated_at: Timestamp,
	#[diesel(deserialize_as = jiff_diesel::NullableTimestamp)]
	#[schema(value_type = Option<String>)]
	pub suspended_at: Option<Timestamp>,
	pub suspended_by: Option<String>,
	pub suspended_reason: Option<String>,
}

impl Role {
	/// Whether the role's permissions are held: it is not suspended.
	pub fn is_live(&self) -> bool {
		self.suspended_at.is_none()
	}

	pub async fn get(conn: &mut AsyncPgConnection, id: Uuid) -> Result<Self> {
		use crate::schema::roles;

		roles::table
			.find(id)
			.select(Self::as_select())
			.first(conn)
			.await
			.map_err(AppError::from)
	}

	/// The role named `name`, compared ignoring case.
	pub async fn find_by_name(conn: &mut AsyncPgConnection, name: &str) -> Result<Option<Self>> {
		use crate::schema::roles;

		roles::table
			.filter(super::lower(roles::name).eq(name.to_lowercase()))
			.select(Self::as_select())
			.first(conn)
			.await
			.optional()
			.map_err(AppError::from)
	}

	/// The permissions each of `role_ids` holds as stored, which is to say
	/// without the Read that a Write implies.
	pub async fn permissions_of(
		conn: &mut AsyncPgConnection,
		role_ids: &[Uuid],
	) -> Result<HashMap<Uuid, BTreeSet<Permission>>> {
		use crate::schema::role_permissions;

		let rows: Vec<(Uuid, String, String)> = role_permissions::table
			.filter(role_permissions::role_id.eq_any(role_ids))
			.select((
				role_permissions::role_id,
				role_permissions::noun,
				role_permissions::verb,
			))
			.load(conn)
			.await
			.map_err(AppError::from)?;

		let mut by_role: HashMap<Uuid, BTreeSet<Permission>> = HashMap::new();
		for (role_id, noun, verb) in rows {
			let permission = Noun::from_name(&noun)
				.zip(Verb::from_name(&verb))
				.and_then(|(noun, verb)| Permission::new(noun, verb))
				.ok_or_else(|| {
					AppError::custom(format!("role holds the unknown permission {verb} {noun}"))
				})?;
			by_role.entry(role_id).or_default().insert(permission);
		}
		Ok(by_role)
	}
}
