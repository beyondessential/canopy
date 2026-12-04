//! Effective permissions: what a principal may do now, and the role each
//! permission comes through.
//!
//! Spec: `ACC#effective-permissions`, `ACCROL#holdings`.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use commons_errors::{AppError, Result};
use diesel::prelude::*;
use diesel_async::{AsyncPgConnection, RunQueryDsl};
use jiff::Timestamp;
use serde::Serialize;
use uuid::Uuid;

use super::{
	catalogue::{Noun, Permission, Verb},
	grants::{CapabilityValues, Grant, GrantOrigin, MachineFacts},
	principals::{Principal, PrincipalKind, normalise_login},
	roles::Role,
};

/// What each person's tailnet policy values are, by lowercased login.
#[derive(Clone, Debug, Default)]
pub struct CapabilitiesByLogin(pub HashMap<String, CapabilityValues>);

impl CapabilitiesByLogin {
	/// The values of a principal: its login's where it is a person, none else.
	pub fn of(&self, principal: &Principal) -> CapabilityValues {
		if principal.kind == PrincipalKind::Person {
			self.0
				.get(&normalise_login(&principal.name))
				.cloned()
				.unwrap_or_default()
		} else {
			CapabilityValues::default()
		}
	}

	/// The values of one principal alone, for resolving it on its own.
	fn for_one(principal: &Principal, values: &CapabilityValues) -> Self {
		Self(HashMap::from([(
			normalise_login(&principal.name),
			values.clone(),
		)]))
	}
}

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
		Ok(Self::of_many(
			conn,
			std::slice::from_ref(principal),
			now,
			&CapabilitiesByLogin::for_one(principal, capabilities),
		)
		.await?
		.remove(&principal.id)
		.unwrap_or_default())
	}

	/// The effective permissions of each of `principals` at `now`, by principal,
	/// resolved by the rules [`Self::of`] describes.
	///
	/// Every principal named gets an entry, empty where it holds nothing. The
	/// reads are set-based, so a sweep of the whole fleet costs the same handful
	/// of queries as one principal does.
	// spec: ACC#effective-permissions, ACCGRT#grants-in-common
	pub async fn of_many(
		conn: &mut AsyncPgConnection,
		principals: &[Principal],
		now: Timestamp,
		capabilities: &CapabilitiesByLogin,
	) -> Result<BTreeMap<Uuid, Self>> {
		use crate::schema::{holdings, roles};
		use jiff_diesel::Timestamp as Ts;

		let mut held: BTreeMap<Uuid, Vec<(Role, HeldHow)>> = principals
			.iter()
			.map(|principal| (principal.id, Vec::new()))
			.collect();
		if held.is_empty() {
			return Ok(BTreeMap::new());
		}
		let ids: Vec<Uuid> = held.keys().copied().collect();

		let direct: Vec<(Uuid, Role, Uuid, Option<Ts>, Option<String>)> = holdings::table
			.inner_join(roles::table)
			.filter(holdings::principal_id.eq_any(&ids))
			.filter(roles::suspended_at.is_null())
			.filter(
				holdings::ends_at
					.is_null()
					.or(holdings::ends_at.gt(Some(Ts::from(now)))),
			)
			.select((
				holdings::principal_id,
				Role::as_select(),
				holdings::id,
				holdings::ends_at,
				holdings::reason,
			))
			.load(conn)
			.await
			.map_err(AppError::from)?;
		for (principal_id, role, holding_id, ends_at, reason) in direct {
			if let Some(entry) = held.get_mut(&principal_id) {
				entry.push((
					role,
					HeldHow::Direct {
						holding_id,
						ends_at: ends_at.map(Into::into),
						reason,
					},
				));
			}
		}

		let covering = Self::covering_grants(conn, principals, capabilities).await?;
		if !covering.is_empty() {
			let grant_ids: Vec<Uuid> = covering
				.values()
				.flatten()
				.map(|grant| grant.id)
				.collect::<BTreeSet<Uuid>>()
				.into_iter()
				.collect();
			let mut given: BTreeMap<Uuid, Vec<Uuid>> = BTreeMap::new();
			for (grant_id, role_id) in Grant::roles_of(conn, &grant_ids).await? {
				given.entry(grant_id).or_default().push(role_id);
			}
			let role_ids: Vec<Uuid> = given.values().flatten().copied().collect();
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
			for (principal_id, grants) in covering {
				let Some(entry) = held.get_mut(&principal_id) else {
					continue;
				};
				for grant in grants {
					for role_id in given.get(&grant.id).into_iter().flatten() {
						if let Some(role) = live_roles.get(role_id) {
							entry.push((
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
		}

		let role_ids: Vec<Uuid> = held
			.values()
			.flatten()
			.map(|(role, _)| role.id)
			.collect::<BTreeSet<Uuid>>()
			.into_iter()
			.collect();
		let stored = Role::permissions_of(conn, &role_ids).await?;
		Ok(held
			.into_iter()
			.map(|(principal_id, roles)| {
				(
					principal_id,
					Self {
						roles: roles
							.into_iter()
							.map(|(role, how)| HeldRole {
								permissions: stored.get(&role.id).map(implied).unwrap_or_default(),
								role_id: role.id,
								role_name: role.name,
								how,
							})
							.collect(),
					},
				)
			})
			.collect())
	}

	/// The live grants covering each of `principals`, for those any covers: a
	/// tailnet grant the person's policy values meet, or a machine grant the
	/// live machine behind the principal meets.
	async fn covering_grants(
		conn: &mut AsyncPgConnection,
		principals: &[Principal],
		capabilities: &CapabilitiesByLogin,
	) -> Result<BTreeMap<Uuid, Vec<Grant>>> {
		let by_kind = |wanted: PrincipalKind| {
			principals
				.iter()
				.filter(move |principal| principal.kind == wanted)
		};
		let mut covering: BTreeMap<Uuid, Vec<Grant>> = BTreeMap::new();

		if by_kind(PrincipalKind::Person).next().is_some() {
			let grants = Grant::list(conn, GrantOrigin::Tailnet).await?;
			for principal in by_kind(PrincipalKind::Person) {
				let values = capabilities.of(principal);
				let met: Vec<Grant> = grants
					.iter()
					.filter(|grant| grant.is_live() && grant.condition.met_by_capabilities(&values))
					.cloned()
					.collect();
				if !met.is_empty() {
					covering.insert(principal.id, met);
				}
			}
		}

		let machine_ids: Vec<Uuid> = by_kind(PrincipalKind::Machine)
			.map(|principal| principal.id)
			.collect();
		if !machine_ids.is_empty() {
			let facts = MachineFacts::of_principals(conn, &machine_ids).await?;
			let grants = Grant::list(conn, GrantOrigin::Machine).await?;
			for (principal_id, facts) in facts {
				let met: Vec<Grant> = grants
					.iter()
					.filter(|grant| grant.is_live() && grant.condition.met_by_machine(&facts))
					.cloned()
					.collect();
				if !met.is_empty() {
					covering.insert(principal_id, met);
				}
			}
		}

		Ok(covering)
	}
}
