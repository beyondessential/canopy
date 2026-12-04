//! Grants: roles given to every principal that meets a condition.
//!
//! Spec: `ACCGRT`.
//!
//! Tailnet grants and machine grants share one table, told apart by origin.
//! The condition is one nullable column set per origin, held to its origin by a
//! `CHECK`; in Rust it is the one [`GrantCondition`] enum, mapped to and from
//! the columns by [`GrantCondition::to_columns`] and
//! [`GrantCondition::from_columns`], never matched over the columns by hand.

use commons_errors::{AppError, Result};
use commons_types::server::rank::ServerRank;
use diesel::prelude::*;
use diesel_async::{AsyncPgConnection, RunQueryDsl};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use uuid::Uuid;

use super::text_enum;

text_enum! {
	/// Whom a grant gives roles to.
	pub enum GrantOrigin {
		/// Person principals, by what the tailnet policy carries for them.
		Tailnet = "tailnet",
		/// Machine principals, by their machine's fields.
		Machine = "machine",
	}
}

text_enum! {
	/// How a tailnet condition compares a key of the Canopy capability value.
	pub enum CapabilityOperator {
		/// The key's value equals the condition's value.
		Equals = "equals",
		/// The key holds a list that contains the condition's value.
		Contains = "contains",
	}
}

/// What a machine condition tests.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(tag = "field", content = "value", rename_all = "snake_case")]
pub enum MachineCondition {
	/// The machine is in this group.
	Group(Uuid),
	/// The machine carries this rank.
	Rank(ServerRank),
	/// The machine is, or is not, cloud-hosted.
	Cloud(bool),
	/// The machine is, or is not, managed by Ansible.
	ManagedByAnsible(bool),
}

/// The condition of a grant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GrantCondition {
	/// None: covers every principal of the grant's origin. The default case.
	Default,
	/// A key of the Canopy capability value that equals, or contains, a value.
	Tailnet {
		key: String,
		operator: CapabilityOperator,
		value: Value,
	},
	/// A field of a machine that equals a value.
	Machine(MachineCondition),
}

/// The condition columns of a grant, one set per origin.
#[derive(Clone, Debug, Default, Insertable, AsChangeset)]
#[diesel(table_name = crate::schema::grants)]
#[diesel(treat_none_as_null = true)]
pub struct GrantColumns {
	pub capability_key: Option<String>,
	pub capability_operator: Option<String>,
	pub capability_value: Option<Value>,
	pub machine_field: Option<String>,
	pub group_id: Option<Uuid>,
	pub rank: Option<String>,
	pub flag: Option<bool>,
}

impl GrantCondition {
	pub fn origin(&self) -> Option<GrantOrigin> {
		match self {
			Self::Default => None,
			Self::Tailnet { .. } => Some(GrantOrigin::Tailnet),
			Self::Machine(_) => Some(GrantOrigin::Machine),
		}
	}

	/// The columns that hold this condition, and only them.
	pub fn to_columns(&self) -> GrantColumns {
		let mut columns = GrantColumns::default();
		match self {
			Self::Default => {}
			Self::Tailnet {
				key,
				operator,
				value,
			} => {
				columns.capability_key = Some(key.clone());
				columns.capability_operator = Some(operator.as_str().to_string());
				columns.capability_value = Some(value.clone());
			}
			Self::Machine(MachineCondition::Group(group)) => {
				columns.machine_field = Some("group".into());
				columns.group_id = Some(*group);
			}
			Self::Machine(MachineCondition::Rank(rank)) => {
				columns.machine_field = Some("rank".into());
				columns.rank = Some(rank.to_string());
			}
			Self::Machine(MachineCondition::Cloud(flag)) => {
				columns.machine_field = Some("cloud".into());
				columns.flag = Some(*flag);
			}
			Self::Machine(MachineCondition::ManagedByAnsible(flag)) => {
				columns.machine_field = Some("managed_by_ansible".into());
				columns.flag = Some(*flag);
			}
		}
		columns
	}

	/// The condition `columns` hold, for a grant that is, or is not, the default
	/// case of `origin`.
	pub fn from_columns(
		origin: GrantOrigin,
		is_default: bool,
		columns: GrantColumns,
	) -> Result<Self> {
		let corrupt = |what: &str| AppError::custom(format!("{origin} grant {what}"));
		if is_default {
			return Ok(Self::Default);
		}
		match origin {
			GrantOrigin::Tailnet => Ok(Self::Tailnet {
				key: columns
					.capability_key
					.ok_or_else(|| corrupt("without a key"))?,
				operator: columns
					.capability_operator
					.as_deref()
					.and_then(CapabilityOperator::from_name)
					.ok_or_else(|| corrupt("without an operator"))?,
				value: columns
					.capability_value
					.ok_or_else(|| corrupt("without a value"))?,
			}),
			GrantOrigin::Machine => {
				let flag = || columns.flag.ok_or_else(|| corrupt("without a flag"));
				Ok(Self::Machine(match columns.machine_field.as_deref() {
					Some("group") => MachineCondition::Group(
						columns.group_id.ok_or_else(|| corrupt("without a group"))?,
					),
					Some("rank") => MachineCondition::Rank(
						columns
							.rank
							.as_deref()
							.and_then(|rank| rank.parse().ok())
							.ok_or_else(|| corrupt("without a rank"))?,
					),
					Some("cloud") => MachineCondition::Cloud(flag()?),
					Some("managed_by_ansible") => MachineCondition::ManagedByAnsible(flag()?),
					_ => return Err(corrupt("without a field")),
				}))
			}
		}
	}
}

/// The Canopy capability value of one caller: what each tailnet policy grant
/// covering it gives it under the Canopy capability, one object per policy
/// grant.
// spec: ACCGRT#canopy-capability-value
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CapabilityValues(pub Vec<Map<String, Value>>);

impl CapabilityValues {
	/// Whether the caller meets a tailnet condition: any of its values has the
	/// key, and equals or contains the value.
	// spec: ACCGRT#tailnet-conditions
	pub fn meet(&self, key: &str, operator: CapabilityOperator, value: &Value) -> bool {
		self.0
			.iter()
			.any(|object| match (object.get(key), operator) {
				(Some(found), CapabilityOperator::Equals) => found == value,
				(Some(Value::Array(items)), CapabilityOperator::Contains) => items.contains(value),
				_ => false,
			})
	}
}

/// What a machine grant tests a machine by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MachineFacts {
	pub group_id: Option<Uuid>,
	pub rank: Option<ServerRank>,
	pub cloud: Option<bool>,
	pub managed_by_ansible: bool,
}

impl GrantCondition {
	/// Whether a caller with these capability values meets the condition. The
	/// default case covers every caller; a machine condition covers none.
	pub fn met_by_capabilities(&self, values: &CapabilityValues) -> bool {
		match self {
			Self::Default => true,
			Self::Tailnet {
				key,
				operator,
				value,
			} => values.meet(key, *operator, value),
			Self::Machine(_) => false,
		}
	}

	/// Whether a machine with these facts meets the condition. The default case
	/// covers every machine; a tailnet condition covers none.
	// spec: ACCGRT#machine-conditions
	pub fn met_by_machine(&self, machine: &MachineFacts) -> bool {
		match self {
			Self::Default => true,
			Self::Tailnet { .. } => false,
			Self::Machine(MachineCondition::Group(group)) => machine.group_id == Some(*group),
			Self::Machine(MachineCondition::Rank(rank)) => machine.rank == Some(*rank),
			Self::Machine(MachineCondition::Cloud(flag)) => machine.cloud == Some(*flag),
			Self::Machine(MachineCondition::ManagedByAnsible(flag)) => {
				machine.managed_by_ansible == *flag
			}
		}
	}
}

#[derive(Clone, Debug, Queryable, Selectable)]
#[diesel(table_name = crate::schema::grants)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct GrantRow {
	id: Uuid,
	origin: GrantOrigin,
	name: Option<String>,
	is_default: bool,
	#[diesel(deserialize_as = jiff_diesel::Timestamp)]
	created_at: Timestamp,
	#[diesel(deserialize_as = jiff_diesel::Timestamp)]
	updated_at: Timestamp,
	#[diesel(deserialize_as = jiff_diesel::NullableTimestamp)]
	suspended_at: Option<Timestamp>,
	suspended_by: Option<String>,
	suspended_reason: Option<String>,
	#[diesel(deserialize_as = jiff_diesel::NullableTimestamp)]
	last_used_at: Option<Timestamp>,
	capability_key: Option<String>,
	capability_operator: Option<String>,
	capability_value: Option<Value>,
	machine_field: Option<String>,
	group_id: Option<Uuid>,
	rank: Option<String>,
	flag: Option<bool>,
}

#[derive(Clone, Debug)]
pub struct Grant {
	pub id: Uuid,
	pub origin: GrantOrigin,
	/// `None` for the default case, which has no name.
	pub name: Option<String>,
	pub condition: GrantCondition,
	pub created_at: Timestamp,
	pub updated_at: Timestamp,
	pub suspended_at: Option<Timestamp>,
	pub suspended_by: Option<String>,
	pub suspended_reason: Option<String>,
	pub last_used_at: Option<Timestamp>,
}

/// The capability value keys that set a default homepage rather than conferring
/// anything, so a grant neither matches on them nor counts them uncovered.
// spec: ACCGRT#the-tailnet-grants
pub const HOMEPAGE_KEYS: [&str; 2] = ["home", "priority"];

impl Grant {
	/// Whether the grant gives its roles: it is not suspended.
	pub fn is_live(&self) -> bool {
		self.suspended_at.is_none()
	}

	pub fn is_default(&self) -> bool {
		matches!(self.condition, GrantCondition::Default)
	}

	fn from_row(row: GrantRow) -> Result<Self> {
		let condition = GrantCondition::from_columns(
			row.origin,
			row.is_default,
			GrantColumns {
				capability_key: row.capability_key,
				capability_operator: row.capability_operator,
				capability_value: row.capability_value,
				machine_field: row.machine_field,
				group_id: row.group_id,
				rank: row.rank,
				flag: row.flag,
			},
		)?;
		Ok(Self {
			id: row.id,
			origin: row.origin,
			name: row.name,
			condition,
			created_at: row.created_at,
			updated_at: row.updated_at,
			suspended_at: row.suspended_at,
			suspended_by: row.suspended_by,
			suspended_reason: row.suspended_reason,
			last_used_at: row.last_used_at,
		})
	}

	/// Every grant of `origin`, the default case last.
	/// Every grant of `origins` with the live roles it gives, in one read.
	///
	/// What resolving a caller's permissions needs of the grants: the grant, to
	/// match its condition, and the roles it would give. A grant giving no live
	/// role is left out, which gives nothing either way.
	pub async fn live_with_roles(
		conn: &mut AsyncPgConnection,
		origins: &[GrantOrigin],
	) -> Result<Vec<(Self, super::roles::Role)>> {
		use super::roles::Role;
		use crate::schema::{grant_roles, grants, roles};

		grants::table
			.inner_join(grant_roles::table.on(grant_roles::grant_id.eq(grants::id)))
			.inner_join(roles::table.on(roles::id.eq(grant_roles::role_id)))
			.filter(grants::origin.eq_any(origins))
			.filter(roles::suspended_at.is_null())
			.order((grants::is_default, grants::created_at))
			.select((GrantRow::as_select(), Role::as_select()))
			.load::<(GrantRow, Role)>(conn)
			.await
			.map_err(AppError::from)?
			.into_iter()
			.map(|(row, role)| Ok((Self::from_row(row)?, role)))
			.collect()
	}

	pub async fn list(conn: &mut AsyncPgConnection, origin: GrantOrigin) -> Result<Vec<Self>> {
		use crate::schema::grants;

		grants::table
			.filter(grants::origin.eq(origin))
			.order((grants::is_default, grants::created_at))
			.select(GrantRow::as_select())
			.load(conn)
			.await
			.map_err(AppError::from)?
			.into_iter()
			.map(Self::from_row)
			.collect()
	}

	/// The roles each of `grant_ids` gives.
	pub async fn roles_of(
		conn: &mut AsyncPgConnection,
		grant_ids: &[Uuid],
	) -> Result<Vec<(Uuid, Uuid)>> {
		use crate::schema::grant_roles;

		grant_roles::table
			.filter(grant_roles::grant_id.eq_any(grant_ids))
			.select((grant_roles::grant_id, grant_roles::role_id))
			.load(conn)
			.await
			.map_err(AppError::from)
	}

	pub async fn get(conn: &mut AsyncPgConnection, id: Uuid) -> Result<Self> {
		use crate::schema::grants;

		Self::from_row(
			grants::table
				.find(id)
				.select(GrantRow::as_select())
				.first(conn)
				.await
				.map_err(AppError::from)?,
		)
	}

	/// The roles a grant gives.
	pub async fn role_ids(conn: &mut AsyncPgConnection, id: Uuid) -> Result<Vec<Uuid>> {
		Ok(Self::roles_of(conn, &[id])
			.await?
			.into_iter()
			.map(|(_, role)| role)
			.collect())
	}

	fn check_condition(origin: GrantOrigin, condition: &GrantCondition) -> Result<()> {
		let refuse = |why: &str| Err(AppError::BadRequest(why.to_owned()));
		match (origin, condition) {
			(_, GrantCondition::Default) => refuse("only the default case has no condition"),
			(
				GrantOrigin::Tailnet,
				GrantCondition::Tailnet {
					key,
					operator,
					value,
				},
			) => {
				if key.trim().is_empty() {
					return refuse(
						"a tailnet condition names a key of the Canopy capability value",
					);
				}
				if HOMEPAGE_KEYS.contains(&key.trim()) {
					return refuse(
						"`home` and `priority` set a default homepage and are not conditions of a grant",
					);
				}
				match value {
					Value::String(_) | Value::Number(_) | Value::Bool(_) => {}
					_ => {
						return refuse(
							"a tailnet condition's value is a string, a number or a boolean",
						);
					}
				}
				let _ = operator;
				Ok(())
			}
			(GrantOrigin::Machine, GrantCondition::Machine(_)) => Ok(()),
			_ => refuse("the condition does not belong to this kind of grant"),
		}
	}

	async fn check_name_free(
		conn: &mut AsyncPgConnection,
		origin: GrantOrigin,
		name: &str,
		except: Option<Uuid>,
	) -> Result<()> {
		let name = name.trim();
		if name.is_empty() {
			return Err(AppError::BadRequest("a grant's name is not blank".into()));
		}
		let held = Self::list(conn, origin).await?;
		if held.iter().any(|grant| {
			Some(grant.id) != except
				&& grant
					.name
					.as_deref()
					.is_some_and(|held| held.to_lowercase() == name.to_lowercase())
		}) {
			return Err(AppError::ConflictStated(format!(
				"a {origin} grant is already named {name}"
			)));
		}
		Ok(())
	}

	async fn set_roles(conn: &mut AsyncPgConnection, id: Uuid, roles: &[Uuid]) -> Result<()> {
		use crate::schema::grant_roles;

		diesel::delete(grant_roles::table.filter(grant_roles::grant_id.eq(id)))
			.execute(conn)
			.await
			.map_err(AppError::from)?;
		let rows: Vec<_> = roles
			.iter()
			.map(|role| (grant_roles::grant_id.eq(id), grant_roles::role_id.eq(*role)))
			.collect();
		diesel::insert_into(grant_roles::table)
			.values(&rows)
			.on_conflict_do_nothing()
			.execute(conn)
			.await
			.map_err(AppError::from)?;
		Ok(())
	}

	/// Make a grant of `origin` giving `roles` to whoever meets `condition`.
	// spec: ACCGRT#grants-in-common
	/// What a name race reads as: the check above passed for two creates at
	/// once and the index refused the loser, which is a conflict, not a fault.
	const NAME_TAKEN: &str = "a grant of this kind already has this name";

	pub async fn create(
		conn: &mut AsyncPgConnection,
		origin: GrantOrigin,
		name: &str,
		condition: &GrantCondition,
		roles: &[Uuid],
	) -> Result<Self> {
		use crate::schema::grants;

		Self::check_condition(origin, condition)?;
		Self::check_name_free(conn, origin, name, None).await?;
		let id: Uuid = diesel::insert_into(grants::table)
			.values((
				grants::origin.eq(origin),
				grants::name.eq(name.trim()),
				condition.to_columns(),
			))
			.returning(grants::id)
			.get_result(conn)
			.await
			.map_err(|err| match err {
				diesel::result::Error::DatabaseError(
					diesel::result::DatabaseErrorKind::UniqueViolation,
					_,
				) => AppError::ConflictStated(Self::NAME_TAKEN.into()),
				other => AppError::from(other),
			})?;
		Self::set_roles(conn, id, roles).await?;
		Self::get(conn, id).await
	}

	/// Note that these grants gave the caller a role on a request, unless each
	/// was noted within `every`, so the request path does not write every time.
	// spec: ACCGRT#the-tailnet-grants-page
	pub async fn stamp_used(
		conn: &mut AsyncPgConnection,
		ids: &[Uuid],
		now: Timestamp,
		every: std::time::Duration,
	) -> Result<()> {
		use crate::schema::grants as g;

		if ids.is_empty() {
			return Ok(());
		}
		let stale = now - jiff::SignedDuration::try_from(every).unwrap_or_default();
		diesel::update(g::table.filter(g::id.eq_any(ids)))
			.filter(
				g::last_used_at
					.is_null()
					.or(g::last_used_at.lt(Some(jiff_diesel::Timestamp::from(stale)))),
			)
			.set(g::last_used_at.eq(Some(jiff_diesel::Timestamp::from(now))))
			.execute(conn)
			.await
			.map_err(AppError::from)?;
		Ok(())
	}

	/// Edit a grant. A default case takes only its roles: it has no name or
	/// condition to change.
	// spec: ACCGRT#grants-in-common
	pub async fn edit(
		conn: &mut AsyncPgConnection,
		id: Uuid,
		name: Option<&str>,
		condition: Option<&GrantCondition>,
		roles: &[Uuid],
	) -> Result<Self> {
		use crate::schema::grants;

		let grant = Self::get(conn, id).await?;
		if grant.is_default() {
			if name.is_some() || condition.is_some() {
				return Err(AppError::BadRequest(
					"a default case has no name or condition to change".into(),
				));
			}
		} else {
			if let Some(condition) = condition {
				Self::check_condition(grant.origin, condition)?;
				diesel::update(grants::table.find(id))
					.set(condition.to_columns())
					.execute(conn)
					.await
					.map_err(AppError::from)?;
			}
			if let Some(name) = name {
				Self::check_name_free(conn, grant.origin, name, Some(id)).await?;
				diesel::update(grants::table.find(id))
					.set(grants::name.eq(name.trim()))
					.execute(conn)
					.await
					.map_err(|err| match err {
						diesel::result::Error::DatabaseError(
							diesel::result::DatabaseErrorKind::UniqueViolation,
							_,
						) => AppError::ConflictStated(Self::NAME_TAKEN.into()),
						other => AppError::from(other),
					})?;
			}
		}
		Self::set_roles(conn, id, roles).await?;
		Self::get(conn, id).await
	}

	/// Suspend a grant, ending every holding through it.
	// spec: ACCGRT#grants-in-common
	pub async fn suspend(
		conn: &mut AsyncPgConnection,
		id: Uuid,
		by: &str,
		reason: &str,
	) -> Result<Self> {
		use crate::schema::grants;

		let reason = reason.trim();
		if reason.is_empty() {
			return Err(AppError::BadRequest("a suspension gives its reason".into()));
		}
		diesel::update(grants::table.find(id))
			.set((
				grants::suspended_at.eq(Some(jiff_diesel::Timestamp::from(Timestamp::now()))),
				grants::suspended_by.eq(by),
				grants::suspended_reason.eq(reason),
			))
			.execute(conn)
			.await
			.map_err(AppError::from)?;
		Self::get(conn, id).await
	}

	pub async fn resume(conn: &mut AsyncPgConnection, id: Uuid) -> Result<Self> {
		use crate::schema::grants;

		diesel::update(grants::table.find(id))
			.set((
				grants::suspended_at.eq(None::<jiff_diesel::Timestamp>),
				grants::suspended_by.eq(None::<String>),
				grants::suspended_reason.eq(None::<String>),
			))
			.execute(conn)
			.await
			.map_err(AppError::from)?;
		Self::get(conn, id).await
	}

	/// Delete a grant, which a default case cannot be.
	// spec: ACCGRT#grants-in-common
	pub async fn delete(conn: &mut AsyncPgConnection, id: Uuid) -> Result<(Self, Vec<Uuid>)> {
		use crate::schema::grants;

		let grant = Self::get(conn, id).await?;
		if grant.is_default() {
			return Err(AppError::BadRequest("a default case is not deleted".into()));
		}
		let roles = Self::role_ids(conn, id).await?;
		diesel::delete(grants::table.find(id))
			.execute(conn)
			.await
			.map_err(AppError::from)?;
		Ok((grant, roles))
	}
}
