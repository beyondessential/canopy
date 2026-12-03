//! Base keys: the age recipient minted for each base backup run, which every
//! object archived in the run's base archive is encrypted to.
//!
//! A recipient is public and is held here. The identity it answers to is held
//! in the secret store, in the Secret named by [`BaseKey::secret_name`] for the
//! archive, under the run's identifier. See
//! [BAK](../../../../.workhorse/specs/public-server/backup.md#base-keys).

use commons_errors::{AppError, Result};
use diesel::prelude::*;
use diesel_async::{AsyncPgConnection, RunQueryDsl};
use jiff::Timestamp;
use uuid::Uuid;

/// The base key of one base backup run.
// spec: BAK#base-keys
#[derive(Debug, Clone, Queryable, Selectable, Insertable)]
#[diesel(table_name = crate::schema::wal_base_keys)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct BaseKey {
	/// The run the key was minted for, which is also where the identity sits
	/// in its Secret.
	pub run_id: Uuid,
	pub group_id: Uuid,
	pub archive_id: Uuid,
	/// The age recipient, as its `age1…` string.
	pub recipient: String,
	/// The Secret holding the identity.
	pub secret_ref: String,
	#[diesel(deserialize_as = jiff_diesel::Timestamp, serialize_as = jiff_diesel::Timestamp)]
	pub minted_at: Timestamp,
}

impl BaseKey {
	/// The Secret that holds the identities of an archive's base keys, one
	/// entry per run.
	pub fn secret_name(archive_id: Uuid) -> String {
		format!("wal-keys-{archive_id}")
	}

	/// A key not yet stored, for the run and archive it is minted for.
	pub fn new(run_id: Uuid, group_id: Uuid, archive_id: Uuid, recipient: String) -> Self {
		Self {
			run_id,
			group_id,
			archive_id,
			recipient,
			secret_ref: Self::secret_name(archive_id),
			minted_at: Timestamp::now(),
		}
	}

	/// Hold off any other transaction minting for the same run until this one
	/// ends, so two requests for one run do not each write an identity of their
	/// own to the secret store.
	pub async fn lock_run(db: &mut AsyncPgConnection, run_id: Uuid) -> Result<()> {
		diesel::sql_query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
			.bind::<diesel::sql_types::Text, _>(format!("wal-base-key:{run_id}"))
			.execute(db)
			.await
			.map_err(AppError::from)?;
		Ok(())
	}

	/// The key minted for a run, if one was.
	pub async fn for_run(db: &mut AsyncPgConnection, run_id: Uuid) -> Result<Option<Self>> {
		use crate::schema::wal_base_keys::dsl;
		dsl::wal_base_keys
			.find(run_id)
			.select(Self::as_select())
			.first(db)
			.await
			.optional()
			.map_err(AppError::from)
	}

	/// Store the key, unless one is already stored for the run. Either way the
	/// key held for the run is returned, so two requests racing to mint for
	/// one run both read the winner's.
	pub async fn store(&self, db: &mut AsyncPgConnection) -> Result<Self> {
		use crate::schema::wal_base_keys::dsl;
		diesel::insert_into(dsl::wal_base_keys)
			.values(self.clone())
			.on_conflict(dsl::run_id)
			.do_nothing()
			.execute(db)
			.await
			.map_err(AppError::from)?;
		Self::for_run(db, self.run_id)
			.await?
			.ok_or_else(|| AppError::custom("a base key just stored is not there"))
	}

	/// Every key of an archive, oldest first.
	pub async fn for_archive(db: &mut AsyncPgConnection, archive_id: Uuid) -> Result<Vec<Self>> {
		use crate::schema::wal_base_keys::dsl;
		dsl::wal_base_keys
			.filter(dsl::archive_id.eq(archive_id))
			.order((dsl::minted_at, dsl::run_id))
			.select(Self::as_select())
			.load(db)
			.await
			.map_err(AppError::from)
	}

	/// Every key of a group's archives, oldest first.
	pub async fn for_group(db: &mut AsyncPgConnection, group_id: Uuid) -> Result<Vec<Self>> {
		use crate::schema::wal_base_keys::dsl;
		dsl::wal_base_keys
			.filter(dsl::group_id.eq(group_id))
			.order((dsl::minted_at, dsl::run_id))
			.select(Self::as_select())
			.load(db)
			.await
			.map_err(AppError::from)
	}

	/// What a snapshot names, as a restore's `snapshot_id` asks for it.
	pub async fn for_snapshot(
		db: &mut AsyncPgConnection,
		group_id: Uuid,
		archive_id: Uuid,
		snapshot_id: &str,
	) -> Result<SnapshotKey> {
		use crate::schema::{backup_runs::dsl as r, wal_base_keys::dsl as k};
		let runs: Vec<Uuid> = r::backup_runs
			.filter(r::group_id.eq(group_id))
			.filter(r::snapshot_id.eq(snapshot_id))
			.filter(r::purpose.eq("backup"))
			.filter(r::outcome.eq("success"))
			.select(r::id)
			.load(db)
			.await
			.map_err(AppError::from)?;
		if runs.is_empty() {
			return Ok(SnapshotKey::NoRun);
		}
		let key = k::wal_base_keys
			.filter(k::run_id.eq_any(&runs))
			.filter(k::archive_id.eq(archive_id))
			.select(Self::as_select())
			.first(db)
			.await
			.optional()
			.map_err(AppError::from)?;
		Ok(match key {
			Some(key) => SnapshotKey::Key(key),
			None => SnapshotKey::NotOfArchive,
		})
	}

	/// Remove every key row of a group.
	pub async fn delete_for_group(db: &mut AsyncPgConnection, group_id: Uuid) -> Result<()> {
		use crate::schema::wal_base_keys::dsl;
		diesel::delete(dsl::wal_base_keys.filter(dsl::group_id.eq(group_id)))
			.execute(db)
			.await
			.map_err(AppError::from)?;
		Ok(())
	}

	/// Remove the key's row. Its identity is the caller's to remove from the
	/// secret store, before this.
	pub async fn delete(db: &mut AsyncPgConnection, run_id: Uuid) -> Result<()> {
		use crate::schema::wal_base_keys::dsl;
		diesel::delete(dsl::wal_base_keys.find(run_id))
			.execute(db)
			.await
			.map_err(AppError::from)?;
		Ok(())
	}
}

/// The key a restore's `snapshot_id` names.
#[derive(Debug)]
pub enum SnapshotKey {
	/// The key of the run that produced the snapshot, for this archive.
	Key(BaseKey),
	/// No run of the group reported that snapshot.
	NoRun,
	/// A run reported the snapshot, but not as a base backup of this archive.
	NotOfArchive,
}
