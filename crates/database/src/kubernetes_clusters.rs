//! Kubernetes clusters canopy monitors, each a host of applications and a
//! target of checks (spec `K8S`).

use commons_errors::{AppError, Result};
use diesel::prelude::*;
use diesel_async::{AsyncPgConnection, RunQueryDsl};
use jiff::Timestamp;
use uuid::Uuid;

use crate::pg_duration::PgDuration;

/// A Kubernetes cluster as a host and a check target (spec `K8S`).
// spec: K8S
#[derive(Debug, Clone, Queryable, Selectable, Insertable)]
#[diesel(table_name = crate::schema::kubernetes_clusters)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct KubernetesCluster {
	/// Unique identifier for this cluster.
	pub id: Uuid,
	/// What an operator sees where the cluster is named.
	pub name: String,
	/// How long this cluster may go unheard before it reads as unreachable
	/// (spec `K8S`, "Reachability").
	pub alert_when_down_for: PgDuration,
	#[diesel(deserialize_as = jiff_diesel::Timestamp, serialize_as = jiff_diesel::Timestamp)]
	pub created_at: Timestamp,
	#[diesel(deserialize_as = jiff_diesel::Timestamp, serialize_as = jiff_diesel::Timestamp)]
	pub updated_at: Timestamp,
}

impl KubernetesCluster {
	/// Create a cluster by name, with the default down threshold.
	pub async fn create(db: &mut AsyncPgConnection, name: &str) -> Result<Self> {
		use crate::schema::kubernetes_clusters::dsl;
		diesel::insert_into(dsl::kubernetes_clusters)
			.values(dsl::name.eq(name))
			.returning(Self::as_select())
			.get_result(db)
			.await
			.map_err(AppError::from)
	}

	pub async fn get_by_id(db: &mut AsyncPgConnection, id: Uuid) -> Result<Self> {
		use crate::schema::kubernetes_clusters::dsl;
		dsl::kubernetes_clusters
			.select(Self::as_select())
			.filter(dsl::id.eq(id))
			.first(db)
			.await
			.map_err(AppError::from)
	}

	/// Every cluster, by name.
	pub async fn list(db: &mut AsyncPgConnection) -> Result<Vec<Self>> {
		use crate::schema::kubernetes_clusters::dsl;
		dsl::kubernetes_clusters
			.select(Self::as_select())
			.order(dsl::name.asc())
			.load(db)
			.await
			.map_err(AppError::from)
	}

	/// Set how long this cluster may go unheard before it reads as
	/// unreachable. The storage CHECK holds it positive.
	pub async fn set_alert_when_down_for(
		db: &mut AsyncPgConnection,
		id: Uuid,
		threshold: jiff::SignedDuration,
	) -> Result<Self> {
		use crate::schema::kubernetes_clusters::dsl;
		if !threshold.is_positive() {
			return Err(AppError::BadRequest(
				"a cluster's unreachable threshold must be positive".into(),
			));
		}
		diesel::update(dsl::kubernetes_clusters.filter(dsl::id.eq(id)))
			.set(dsl::alert_when_down_for.eq(PgDuration(threshold)))
			.returning(Self::as_select())
			.get_result(db)
			.await
			.map_err(AppError::from)
	}

	/// Bulk-fetch names for a set of cluster ids, for surfaces embedding a
	/// cluster's display name beside its id.
	pub async fn names_by_ids(
		db: &mut AsyncPgConnection,
		ids: &[Uuid],
	) -> Result<std::collections::HashMap<Uuid, String>> {
		use crate::schema::kubernetes_clusters::dsl;
		if ids.is_empty() {
			return Ok(std::collections::HashMap::new());
		}
		let rows: Vec<(Uuid, String)> = dsl::kubernetes_clusters
			.select((dsl::id, dsl::name))
			.filter(dsl::id.eq_any(ids))
			.load(db)
			.await
			.map_err(AppError::from)?;
		Ok(rows.into_iter().collect())
	}
}
