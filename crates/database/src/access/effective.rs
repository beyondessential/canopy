//! Effective permissions: what a principal may do now, and the role each
//! permission comes through.
//!
//! Spec: `ACC#effective-permissions`, `ACCROL#holdings`.

use std::collections::{BTreeMap, BTreeSet};

use commons_errors::{AppError, Result};
use diesel::prelude::*;
use diesel_async::{AsyncPgConnection, RunQueryDsl};
use jiff::Timestamp;
use serde::Serialize;
use uuid::Uuid;

use super::{
	catalogue::{Noun, Permission, Verb},
	grants::{CapabilityValues, Grant, GrantOrigin, MachineFacts},
	principals::{Principal, PrincipalKind},
	roles::Role,
};

/// How a principal holds a role.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, utoipa::ToSchema)]
#[serde(tag = "how", rename_all = "snake_case")]
pub enum HeldHow {
	/// Given to the principal by name.
	Direct {
		holding_id: Uuid,
		#[schema(value_type = Option<String>)]
		ends_at: Option<Timestamp>,
		reason: Option<String>,
	},
	/// Given by a grant the principal meets.
	Grant {
		grant_id: Uuid,
		/// `None` for a default case.
		name: Option<String>,
		origin: GrantOrigin,
	},
}

/// One live role a principal holds, and how.
#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct HeldRole {
	/// The role.
	pub role_id: Uuid,
	/// The role's name.
	pub role_name: String,
	#[serde(flatten)]
	pub how: HeldHow,
	/// The permissions the role holds, with the Read a Write implies.
	pub permissions: BTreeSet<Permission>,
}

/// The union of the permissions of every live role a principal holds through a
/// live holding.
#[derive(Clone, Debug, Default, Serialize, utoipa::ToSchema)]
pub struct EffectivePermissions {
	/// The live roles held, and how each is held.
	pub roles: Vec<HeldRole>,
}

impl EffectivePermissions {
	/// Whether the principal holds a permission.
	pub fn holds(&self, noun: Noun, verb: Verb) -> bool {
		self.roles
			.iter()
			.any(|held| held.permissions.contains(&Permission { noun, verb }))
	}

	/// Every permission held, each with the roles it comes through.
	pub fn permissions(&self) -> BTreeMap<Permission, Vec<&HeldRole>> {
		let mut all: BTreeMap<Permission, Vec<&HeldRole>> = BTreeMap::new();
		for held in &self.roles {
			for permission in &held.permissions {
				all.entry(*permission).or_default().push(held);
			}
		}
		all
	}

	/// The permissions held, without the roles.
	pub fn set(&self) -> BTreeSet<Permission> {
		self.roles
			.iter()
			.flat_map(|held| held.permissions.iter().copied())
			.collect()
	}
}

/// A role's permissions as a principal holds them: as stored, with the Read a
/// Write implies.
fn implied(stored: &BTreeSet<Permission>) -> BTreeSet<Permission> {
	stored.iter().flat_map(|p| p.implied()).collect()
}

impl MachineFacts {
	/// The facts of the machine bound to each of `principal_ids`, for the live
	/// ones: an archived machine serves no environment and is covered by no
	/// grant.
	pub async fn of_principals(
		conn: &mut AsyncPgConnection,
		principal_ids: &[Uuid],
	) -> Result<BTreeMap<Uuid, MachineFacts>> {
		use crate::schema::{ansible_variables, machines};

		let rows: Vec<(
			Uuid,
			Uuid,
			Option<Uuid>,
			Option<commons_types::server::rank::ServerRank>,
			Option<bool>,
		)> = machines::table
			.filter(machines::device_id.eq_any(principal_ids.iter().map(|id| Some(*id))))
			.filter(machines::deleted_at.is_null())
			.select((
				machines::id,
				machines::device_id.assume_not_null(),
				machines::group_id,
				machines::rank,
				machines::cloud,
			))
			.load(conn)
			.await
			.map_err(AppError::from)?;

		let machine_ids: Vec<Uuid> = rows.iter().map(|row| row.0).collect();
		let managed: BTreeSet<Uuid> = ansible_variables::table
			.filter(ansible_variables::machine_id.eq_any(machine_ids.iter().map(|id| Some(*id))))
			.filter(ansible_variables::name.eq(crate::ansible_variables::MANAGED_BY_ANSIBLE))
			.filter(ansible_variables::is_secret.eq(false))
			.select((
				ansible_variables::machine_id.assume_not_null(),
				ansible_variables::value,
			))
			.load::<(Uuid, Option<serde_json::Value>)>(conn)
			.await
			.map_err(AppError::from)?
			.into_iter()
			.filter(|(_, value)| {
				value
					.as_ref()
					.is_some_and(crate::ansible_variables::is_truthy)
			})
			.map(|(machine_id, _)| machine_id)
			.collect();

		Ok(rows
			.into_iter()
			.map(|(machine_id, principal_id, group_id, rank, cloud)| {
				(
					principal_id,
					MachineFacts {
						group_id,
						rank,
						cloud,
						managed_by_ansible: managed.contains(&machine_id),
					},
				)
			})
			.collect())
	}
}

impl EffectivePermissions {
	/// The effective permissions of `principal` at `now`.
	///
	/// A direct holding is live until its end date passes, which is read here,
	/// so no sweep ends one. A holding through a grant is live while the grant
	/// is: a tailnet grant covers a person whose `capabilities` meet its
	/// condition, and a machine grant a machine principal whose live machine
	/// meets its condition as it stands. A suspended role gives nothing. The
	/// principal's own suspension is not read here: it refuses a request before
	/// permissions are asked.
	// spec: ACC#effective-permissions, ACCGRT#grants-in-common
	pub async fn of(
		conn: &mut AsyncPgConnection,
		principal: &Principal,
		now: Timestamp,
		capabilities: &CapabilityValues,
	) -> Result<Self> {
		use crate::schema::{holdings, roles};
		use jiff_diesel::Timestamp as Ts;

		let mut held: Vec<(Role, HeldHow)> = Vec::new();

		let direct: Vec<(Role, Uuid, Option<Timestamp>, Option<String>)> = holdings::table
			.inner_join(roles::table)
			.filter(holdings::principal_id.eq(principal.id))
			.filter(roles::suspended_at.is_null())
			.filter(
				holdings::ends_at
					.is_null()
					.or(holdings::ends_at.gt(Some(Ts::from(now)))),
			)
			.select((
				Role::as_select(),
				holdings::id,
				holdings::ends_at,
				holdings::reason,
			))
			.load::<(Role, Uuid, Option<Ts>, Option<String>)>(conn)
			.await
			.map_err(AppError::from)?
			.into_iter()
			.map(|(role, id, ends_at, reason)| (role, id, ends_at.map(Into::into), reason))
			.collect();
		for (role, holding_id, ends_at, reason) in direct {
			held.push((
				role,
				HeldHow::Direct {
					holding_id,
					ends_at,
					reason,
				},
			));
		}

		let covering: Vec<Grant> = match principal.kind {
			PrincipalKind::Person => Grant::list(conn, GrantOrigin::Tailnet)
				.await?
				.into_iter()
				.filter(|grant| {
					grant.is_live() && grant.condition.met_by_capabilities(capabilities)
				})
				.collect(),
			PrincipalKind::Machine => {
				match MachineFacts::of_principals(conn, &[principal.id])
					.await?
					.remove(&principal.id)
				{
					Some(facts) => Grant::list(conn, GrantOrigin::Machine)
						.await?
						.into_iter()
						.filter(|grant| grant.is_live() && grant.condition.met_by_machine(&facts))
						.collect(),
					None => Vec::new(),
				}
			}
			_ => Vec::new(),
		};
		if !covering.is_empty() {
			let grant_ids: Vec<Uuid> = covering.iter().map(|grant| grant.id).collect();
			let given = Grant::roles_of(conn, &grant_ids).await?;
			let role_ids: Vec<Uuid> = given.iter().map(|(_, role_id)| *role_id).collect();
			let live_roles: BTreeMap<Uuid, Role> = roles::table
				.filter(roles::id.eq_any(&role_ids))
				.filter(roles::suspended_at.is_null())
				.select(Role::as_select())
				.load(conn)
				.await
				.map_err(AppError::from)?
				.into_iter()
				.map(|role| (role.id, role))
				.collect();
			for grant in &covering {
				for (_, role_id) in given.iter().filter(|(grant_id, _)| *grant_id == grant.id) {
					if let Some(role) = live_roles.get(role_id) {
						held.push((
							role.clone(),
							HeldHow::Grant {
								grant_id: grant.id,
								name: grant.name.clone(),
								origin: grant.origin,
							},
						));
					}
				}
			}
		}

		let role_ids: Vec<Uuid> = held.iter().map(|(role, _)| role.id).collect();
		let stored = Role::permissions_of(conn, &role_ids).await?;
		Ok(Self {
			roles: held
				.into_iter()
				.map(|(role, how)| HeldRole {
					permissions: stored.get(&role.id).map(implied).unwrap_or_default(),
					role_id: role.id,
					role_name: role.name,
					how,
				})
				.collect(),
		})
	}
}
