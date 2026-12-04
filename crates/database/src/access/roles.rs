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

/// A named set of permissions, held by principals.
#[derive(Clone, Debug, Serialize, Queryable, Selectable, utoipa::ToSchema)]
#[diesel(table_name = crate::schema::roles)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct Role {
	/// The role's identifier.
	pub id: Uuid,
	/// Unique among roles, ignoring case.
	pub name: String,
	/// When the role was made.
	#[diesel(deserialize_as = jiff_diesel::Timestamp)]
	#[schema(value_type = String)]
	pub created_at: Timestamp,
	/// When the role last changed.
	#[diesel(deserialize_as = jiff_diesel::Timestamp)]
	#[schema(value_type = String)]
	pub updated_at: Timestamp,
	/// When it was suspended, if it is.
	#[diesel(deserialize_as = jiff_diesel::NullableTimestamp)]
	#[schema(value_type = Option<String>)]
	pub suspended_at: Option<Timestamp>,
	/// Who suspended it.
	pub suspended_by: Option<String>,
	/// Why it was suspended.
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

	/// Every role, by name.
	pub async fn list(conn: &mut AsyncPgConnection) -> Result<Vec<Self>> {
		use crate::schema::roles;

		roles::table
			.order(super::lower(roles::name).asc())
			.select(Self::as_select())
			.load(conn)
			.await
			.map_err(AppError::from)
	}

	fn named(name: &str) -> Result<&str> {
		let name = name.trim();
		if name.is_empty() {
			return Err(AppError::BadRequest("a role's name is not blank".into()));
		}
		Ok(name)
	}

	async fn check_name_free(
		conn: &mut AsyncPgConnection,
		name: &str,
		except: Option<Uuid>,
	) -> Result<()> {
		if let Some(held) = Self::find_by_name(conn, name).await?
			&& Some(held.id) != except
		{
			return Err(AppError::ConflictStated(format!(
				"a role is already named {name}"
			)));
		}
		Ok(())
	}

	async fn set_permissions(
		conn: &mut AsyncPgConnection,
		id: Uuid,
		permissions: &BTreeSet<Permission>,
	) -> Result<()> {
		use crate::schema::role_permissions;

		diesel::delete(role_permissions::table.filter(role_permissions::role_id.eq(id)))
			.execute(conn)
			.await
			.map_err(AppError::from)?;
		let rows: Vec<_> = permissions
			.iter()
			.map(|permission| {
				(
					role_permissions::role_id.eq(id),
					role_permissions::noun.eq(permission.noun.as_str()),
					role_permissions::verb.eq(permission.verb.as_str()),
				)
			})
			.collect();
		diesel::insert_into(role_permissions::table)
			.values(&rows)
			.execute(conn)
			.await
			.map_err(AppError::from)?;
		Ok(())
	}

	/// Make a role holding `permissions`.
	// spec: ACCROL#roles
	/// What a name race reads as: the check above passed for two creates at
	/// once and the index refused the loser, which is a conflict, not a fault.
	const NAME_TAKEN: &str = "a role already has this name";

	/// The names of `ids`, by id, in one read.
	pub async fn named_by_id(
		conn: &mut AsyncPgConnection,
		ids: &[Uuid],
	) -> Result<std::collections::HashMap<Uuid, String>> {
		use crate::schema::roles;

		Ok(roles::table
			.filter(roles::id.eq_any(ids))
			.select((roles::id, roles::name))
			.load::<(Uuid, String)>(conn)
			.await
			.map_err(AppError::from)?
			.into_iter()
			.collect())
	}

	pub async fn create(
		conn: &mut AsyncPgConnection,
		name: &str,
		permissions: &BTreeSet<Permission>,
	) -> Result<Self> {
		use crate::schema::roles;

		let name = Self::named(name)?;
		Self::check_name_free(conn, name, None).await?;
		let role: Self = diesel::insert_into(roles::table)
			.values(roles::name.eq(name))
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
		Self::set_permissions(conn, role.id, permissions).await?;
		Ok(role)
	}

	/// Edit a role's name and permissions, returning the permissions it held.
	// spec: ACCROL#roles
	pub async fn edit(
		conn: &mut AsyncPgConnection,
		id: Uuid,
		name: &str,
		permissions: &BTreeSet<Permission>,
	) -> Result<(Self, BTreeSet<Permission>)> {
		use crate::schema::roles;

		let name = Self::named(name)?;
		Self::check_name_free(conn, name, Some(id)).await?;
		let before = Self::permissions_of(conn, &[id])
			.await?
			.remove(&id)
			.unwrap_or_default();
		let role: Self = diesel::update(roles::table.find(id))
			.set(roles::name.eq(name))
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
		Self::set_permissions(conn, id, permissions).await?;
		Ok((role, before))
	}

	/// Suspend a role, withholding its permissions from every member.
	// spec: ACCROL#roles
	pub async fn suspend(
		conn: &mut AsyncPgConnection,
		id: Uuid,
		by: &str,
		reason: &str,
	) -> Result<Self> {
		use crate::schema::roles;

		let reason = reason.trim();
		if reason.is_empty() {
			return Err(AppError::BadRequest("a suspension gives its reason".into()));
		}
		diesel::update(roles::table.find(id))
			.set((
				roles::suspended_at.eq(Some(jiff_diesel::Timestamp::from(Timestamp::now()))),
				roles::suspended_by.eq(by),
				roles::suspended_reason.eq(reason),
			))
			.returning(Self::as_select())
			.get_result(conn)
			.await
			.map_err(AppError::from)
	}

	pub async fn resume(conn: &mut AsyncPgConnection, id: Uuid) -> Result<Self> {
		use crate::schema::roles;

		diesel::update(roles::table.find(id))
			.set((
				roles::suspended_at.eq(None::<jiff_diesel::Timestamp>),
				roles::suspended_by.eq(None::<String>),
				roles::suspended_reason.eq(None::<String>),
			))
			.returning(Self::as_select())
			.get_result(conn)
			.await
			.map_err(AppError::from)
	}

	/// Delete a role, ending every holding of it and removing it from every
	/// grant that gives it. Returns how many of each.
	// spec: ACCROL#roles
	pub async fn delete(conn: &mut AsyncPgConnection, id: Uuid) -> Result<(Self, usize, usize)> {
		use crate::schema::{grant_roles, holdings, roles};

		let role = Self::get(conn, id).await?;
		let held: i64 = holdings::table
			.filter(holdings::role_id.eq(id))
			.count()
			.get_result(conn)
			.await
			.map_err(AppError::from)?;
		let given: i64 = grant_roles::table
			.filter(grant_roles::role_id.eq(id))
			.count()
			.get_result(conn)
			.await
			.map_err(AppError::from)?;
		diesel::delete(roles::table.find(id))
			.execute(conn)
			.await
			.map_err(AppError::from)?;
		Ok((role, held as usize, given as usize))
	}
}
