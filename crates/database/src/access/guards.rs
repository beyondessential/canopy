//! Comparing what everyone may do before and after a change to access, for the
//! lockout guard and the self-reduction confirmation.
//!
//! Spec: `ACC#guards`.

use std::collections::{BTreeMap, BTreeSet};

use commons_errors::Result;
use diesel_async::AsyncPgConnection;
use jiff::Timestamp;
use serde::Serialize;
use uuid::Uuid;

use super::{
	catalogue::{Noun, Permission, Verb},
	effective::{CapabilitiesByLogin, EffectivePermissions},
	principals::Principal,
};

/// The key the access changes serialise on. Arbitrary, and shared by every
/// caller of [`lock_access`]; nothing else takes it.
const ACCESS_LOCK: i64 = 0x0acce55_0_9_0a_11;

/// Hold the access lock until the caller's transaction ends.
///
/// The guard compares what everyone may do before a change with what they may
/// after, and two changes at once each read the other's administrator as still
/// there: each passes, and together they leave nobody. Taking this first makes
/// the second wait for the first to commit, so its "before" is the other's
/// "after".
// spec: ACC#guards
pub async fn lock_access(conn: &mut AsyncPgConnection) -> Result<()> {
	use diesel::sql_types::BigInt;
	use diesel_async::RunQueryDsl;

	diesel::sql_query("SELECT pg_advisory_xact_lock($1)")
		.bind::<BigInt, _>(ACCESS_LOCK)
		.execute(conn)
		.await
		.map_err(commons_errors::AppError::from)?;
	Ok(())
}

/// Every principal and the permissions it holds at one moment.
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
	held: BTreeMap<Uuid, (Principal, BTreeSet<Permission>)>,
}

impl Snapshot {
	/// Take the effective permissions of every principal.
	/// Take the effective permissions of every principal, with `capabilities`
	/// built from the principals this read, so the caller does not list them
	/// again to work out what the tailnet policy gives each person.
	pub async fn take_with<F, Fut>(
		conn: &mut AsyncPgConnection,
		now: Timestamp,
		capabilities: F,
	) -> Result<Self>
	where
		F: FnOnce(Vec<Principal>) -> Fut,
		Fut: Future<Output = (Vec<Principal>, CapabilitiesByLogin)>,
	{
		use crate::schema::principals;
		use diesel::prelude::*;
		use diesel_async::RunQueryDsl;

		let all: Vec<Principal> = principals::table
			.select(Principal::as_select())
			.load(conn)
			.await
			.map_err(commons_errors::AppError::from)?;
		let (all, capabilities) = capabilities(all).await;
		Self::of(conn, now, all, &capabilities).await
	}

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
		Self::of(conn, now, all, capabilities).await
	}

	/// The snapshot of the principals already read.
	async fn of(
		conn: &mut AsyncPgConnection,
		now: Timestamp,
		all: Vec<Principal>,
		capabilities: &CapabilitiesByLogin,
	) -> Result<Self> {
		use crate::schema::credentials;
		use diesel::prelude::*;
		use diesel_async::RunQueryDsl;

		let mut effective = EffectivePermissions::of_many(conn, &all, now, capabilities).await?;

		// Effective permissions leave out what refuses a request before they
		// are asked: the principal's own suspension, and holding no credential
		// to make one with. The comparison is over what a principal can use, so
		// a change that suspends the caller, or revokes the credential it has
		// left, takes everything it held, which is what the self-reduction
		// confirmation exists to ask about.
		let with_credential: BTreeSet<Uuid> = credentials::table
			.filter(credentials::revoked_at.is_null())
			.select(credentials::principal_id)
			.distinct()
			.load(conn)
			.await
			.map_err(commons_errors::AppError::from)?
			.into_iter()
			.collect();
		let held = all
			.into_iter()
			.map(|principal| {
				let set = effective.remove(&principal.id).unwrap_or_default().set();
				let set = if principal.is_live() && with_credential.contains(&principal.id) {
					set
				} else {
					BTreeSet::new()
				};
				(principal.id, (principal, set))
			})
			.collect();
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
