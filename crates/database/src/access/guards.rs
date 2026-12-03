//! Comparing what everyone may do before and after a change to access, for the
//! lockout guard and the self-reduction confirmation.
//!
//! Spec: `ACC#guards`.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use commons_errors::Result;
use diesel_async::AsyncPgConnection;
use jiff::Timestamp;
use serde::Serialize;
use uuid::Uuid;

use super::{
	catalogue::{Noun, Permission, Verb},
	effective::EffectivePermissions,
	grants::CapabilityValues,
	principals::{Principal, PrincipalKind, normalise_login},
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
}

/// Every principal and the permissions it holds at one moment.
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
	held: BTreeMap<Uuid, (Principal, BTreeSet<Permission>)>,
}

impl Snapshot {
	/// Take the effective permissions of every principal.
	pub async fn take(
		conn: &mut AsyncPgConnection,
		now: Timestamp,
		capabilities: &CapabilitiesByLogin,
	) -> Result<Self> {
		use crate::schema::principals;
		use diesel::prelude::*;
		use diesel_async::RunQueryDsl;

		let all: Vec<Principal> = principals::table
			.select(Principal::as_select())
			.load(conn)
			.await
			.map_err(commons_errors::AppError::from)?;
		let mut held = BTreeMap::new();
		for principal in all {
			let effective =
				EffectivePermissions::of(conn, &principal, now, &capabilities.of(&principal))
					.await?;
			held.insert(principal.id, (principal, effective.set()));
		}
		Ok(Self { held })
	}

	/// The live principals holding a permission.
	pub fn holders(&self, noun: Noun, verb: Verb) -> impl Iterator<Item = &Principal> {
		let permission = Permission { noun, verb };
		self.held
			.values()
			.filter(move |(principal, held)| principal.is_live() && held.contains(&permission))
			.map(|(principal, _)| principal)
	}

	/// Whether a live principal can edit principals and roles.
	fn can_administer(&self) -> bool {
		let both = |held: &BTreeSet<Permission>| {
			held.contains(&Permission {
				noun: Noun::Principals,
				verb: Verb::Write,
			}) && held.contains(&Permission {
				noun: Noun::Roles,
				verb: Verb::Write,
			})
		};
		self.held
			.values()
			.any(|(principal, held)| principal.is_live() && both(held))
	}
}

/// What a principal would lose.
#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct Loss {
	/// The principal.
	pub principal_id: Uuid,
	pub principal_name: String,
	/// The permissions it would lose, by section of the catalogue.
	pub lost: Vec<Permission>,
}

/// What a change does to who may do what.
#[derive(Clone, Debug, Default, Serialize, utoipa::ToSchema)]
pub struct Comparison {
	/// The permissions the principal making the change would lose.
	pub caller: Vec<Permission>,
	/// The other principals that would lose a permission.
	pub others: Vec<Loss>,
	/// Whether the change would leave no live principal able to edit principals
	/// and roles, where one could before.
	pub lockout: bool,
}

impl Comparison {
	/// Compare `before` with `after`, for the principal `caller` where it is a
	/// principal of the database (not the debug administrator).
	// spec: ACC#guards
	pub fn of(before: &Snapshot, after: &Snapshot, caller: Option<Uuid>) -> Self {
		let mut comparison = Self {
			lockout: before.can_administer() && !after.can_administer(),
			..Default::default()
		};
		for (id, (principal, held)) in &before.held {
			let now = after
				.held
				.get(id)
				.map(|(_, held)| held.clone())
				.unwrap_or_default();
			let lost: Vec<Permission> = held.difference(&now).copied().collect();
			if lost.is_empty() {
				continue;
			}
			if Some(*id) == caller {
				comparison.caller = lost;
			} else {
				comparison.others.push(Loss {
					principal_id: *id,
					principal_name: principal.name.clone(),
					lost,
				});
			}
		}
		comparison
			.others
			.sort_by(|a, b| a.principal_name.cmp(&b.principal_name));
		comparison
	}
}
