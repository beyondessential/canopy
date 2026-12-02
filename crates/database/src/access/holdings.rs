//! Direct holdings: a principal's holding of a role, given to it by name.
//!
//! Spec: `ACCROL#holdings`.

use jiff::Timestamp;
use serde::Serialize;
use uuid::Uuid;

#[derive(Clone, Debug, Serialize, diesel::Queryable, diesel::Selectable, utoipa::ToSchema)]
#[diesel(table_name = crate::schema::holdings)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct Holding {
	pub id: Uuid,
	pub principal_id: Uuid,
	pub role_id: Uuid,
	/// When the holding ends, if it does.
	#[diesel(deserialize_as = jiff_diesel::NullableTimestamp)]
	#[schema(value_type = Option<String>)]
	pub ends_at: Option<Timestamp>,
	pub reason: Option<String>,
	pub given_by: Option<String>,
	#[diesel(deserialize_as = jiff_diesel::Timestamp)]
	#[schema(value_type = String)]
	pub created_at: Timestamp,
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
