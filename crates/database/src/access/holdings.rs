//! Direct holdings: a principal's holding of a role, given to it by name.
//!
//! Spec: `ACCROL#holdings`.

use jiff::Timestamp;
use serde::Serialize;
use uuid::Uuid;

/// One principal's direct holding of one role.
#[derive(Clone, Debug, Serialize, diesel::Queryable, diesel::Selectable, utoipa::ToSchema)]
#[diesel(table_name = crate::schema::holdings)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct Holding {
	/// The holding's identifier.
	pub id: Uuid,
	/// The principal that holds the role.
	pub principal_id: Uuid,
	/// The role held.
	pub role_id: Uuid,
	/// When the holding ends, if it does.
	#[diesel(deserialize_as = jiff_diesel::NullableTimestamp)]
	#[schema(value_type = Option<String>)]
	pub ends_at: Option<Timestamp>,
	/// Why the role was given.
	pub reason: Option<String>,
	/// Who gave it.
	pub given_by: Option<String>,
	/// When the role was given.
	#[diesel(deserialize_as = jiff_diesel::Timestamp)]
	#[schema(value_type = String)]
	pub created_at: Timestamp,
	/// When a request last used it.
	#[diesel(deserialize_as = jiff_diesel::NullableTimestamp)]
	#[schema(value_type = Option<String>)]
	pub last_used_at: Option<Timestamp>,
}

impl Holding {
	/// Whether the holding is live at `now`: it has no end, or its end has not
	/// passed. The date is read when the holding is, so no sweep ends one.
	// spec: ACCROL#holdings
	pub fn is_live_at(&self, now: Timestamp) -> bool {
		self.ends_at.is_none_or(|ends_at| ends_at > now)
	}
}

impl Holding {
	/// Give a principal a role directly, with an optional end date and reason. A
	/// principal holds a role directly once: giving it again replaces the end
	/// date and reason.
	// spec: ACCROL#holdings
	/// Note that these holdings gave the caller a role on a request, unless each
	/// was noted within `every`, so the request path does not write every time.
	// spec: ACCROL#holdings
	pub async fn stamp_used(
		conn: &mut diesel_async::AsyncPgConnection,
		ids: &[Uuid],
		now: Timestamp,
		every: std::time::Duration,
	) -> commons_errors::Result<()> {
		use crate::schema::holdings as h;
		use diesel::prelude::*;
		use diesel_async::RunQueryDsl;

		if ids.is_empty() {
			return Ok(());
		}
		let stale = now - jiff::SignedDuration::try_from(every).unwrap_or_default();
		diesel::update(h::table.filter(h::id.eq_any(ids)))
			.filter(
				h::last_used_at
					.is_null()
					.or(h::last_used_at.lt(Some(jiff_diesel::Timestamp::from(stale)))),
			)
			.set(h::last_used_at.eq(Some(jiff_diesel::Timestamp::from(now))))
			.execute(conn)
			.await
			.map_err(commons_errors::AppError::from)?;
		Ok(())
	}

	pub async fn give(
		conn: &mut diesel_async::AsyncPgConnection,
		principal_id: Uuid,
		role_id: Uuid,
		ends_at: Option<Timestamp>,
		reason: Option<&str>,
		by: &str,
	) -> commons_errors::Result<Self> {
		use crate::schema::holdings;
		use diesel::prelude::*;
		use diesel_async::RunQueryDsl;

		let ends = ends_at.map(jiff_diesel::Timestamp::from);
		diesel::insert_into(holdings::table)
			.values((
				holdings::principal_id.eq(principal_id),
				holdings::role_id.eq(role_id),
				holdings::ends_at.eq(ends),
				holdings::reason.eq(reason),
				holdings::given_by.eq(by),
			))
			.on_conflict((holdings::principal_id, holdings::role_id))
			.do_update()
			.set((
				holdings::ends_at.eq(ends),
				holdings::reason.eq(reason),
				holdings::given_by.eq(by),
			))
			.returning(Self::as_select())
			.get_result(conn)
			.await
			.map_err(commons_errors::AppError::from)
	}

	/// End a direct holding, returning it.
	// spec: ACCROL#holdings
	pub async fn end(
		conn: &mut diesel_async::AsyncPgConnection,
		id: Uuid,
	) -> commons_errors::Result<Self> {
		use crate::schema::holdings;
		use diesel::prelude::*;
		use diesel_async::RunQueryDsl;

		diesel::delete(holdings::table.find(id))
			.returning(Self::as_select())
			.get_result(conn)
			.await
			.map_err(commons_errors::AppError::from)
	}

	/// Every direct holding of a principal, by when it was given.
	pub async fn list_for(
		conn: &mut diesel_async::AsyncPgConnection,
		principal_id: Uuid,
	) -> commons_errors::Result<Vec<Self>> {
		use crate::schema::holdings;
		use diesel::prelude::*;
		use diesel_async::RunQueryDsl;

		holdings::table
			.filter(holdings::principal_id.eq(principal_id))
			.order(holdings::created_at.asc())
			.select(Self::as_select())
			.load(conn)
			.await
			.map_err(commons_errors::AppError::from)
	}
}
