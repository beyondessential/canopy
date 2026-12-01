//! WAL archive inspection and retention, read from the group's bucket rather
//! than from what devices report.
//!
//! An archive lives at `barman/<machine id>/<system identifier>/wals/` in the
//! group's bucket. Inspection lists it whole and records it as contiguous runs
//! of segments per timeline, from which the gaps, base backups and recoverable
//! ranges follow (see [`database::backup::wal::analyse`]). Maintenance deletes
//! what the archive's oldest retained base backup does not need.

use std::time::Duration;

use anyhow::{Context, Result};
use commons_types::backup::{
	ArchiveState,
	wal::{Segment, WalObject, segments_per_log},
};
use database::{
	BackupRepoSnapshot, ServerGroupBackupConfig,
	backup::wal::{
		ArchiveView, Inventory, WalArchive, WalArchiveSpan, analyse, base_backup_moments,
	},
	diesel_async::AsyncPgConnection,
};
use jiff::Timestamp;
use tracing::{info, warn};
use uuid::Uuid;

use super::worker::Worker;

/// How often each current archive is inspected at least, so the gap and
/// reconcile detections are never far behind the storage.
// spec: BKJ#inspection
pub const INSPECT_EVERY: Duration = Duration::from_secs(24 * 3600);

/// One object listed under an archive's `wals/` directory.
#[derive(Debug, Clone)]
pub struct Listed {
	pub key: String,
	pub landed: Timestamp,
	pub size: i64,
}

impl Listed {
	fn file_name(&self) -> &str {
		self.key.rsplit('/').next().unwrap_or(&self.key)
	}
}

/// Where an archive's WAL lives in the bucket.
pub fn wals_prefix(archive: &WalArchive) -> String {
	format!(
		"barman/{}/{}/wals/",
		archive.machine_id, archive.system_identifier
	)
}

/// Fold a listing into an inventory: segments into contiguous runs per
/// timeline, the history files' timelines, the total size, and the newest
/// segment.
// spec: BKJ#inspection
pub fn fold_listing(archive_id: Uuid, objects: &[Listed], per_log: u64) -> Inventory {
	let mut segments: Vec<(Segment, Timestamp)> = Vec::new();
	let mut history_timelines = Vec::new();
	let mut size_bytes = 0;
	for object in objects {
		size_bytes += object.size;
		match WalObject::classify(object.file_name()) {
			WalObject::Segment(segment) => segments.push((segment, object.landed)),
			WalObject::History(tli) => history_timelines.push(i64::from(tli)),
			WalObject::Other => {}
		}
	}
	segments.sort_by_key(|(s, _)| (s.timeline, s.position(per_log)));
	segments.dedup_by_key(|(s, _)| *s);
	history_timelines.sort();
	history_timelines.dedup();

	let mut spans: Vec<(Segment, Segment, Timestamp, Timestamp)> = Vec::new();
	for (segment, landed) in &segments {
		match spans.last_mut() {
			Some((_, last, first_landed, last_landed)) if last.is_followed_by(segment, per_log) => {
				*last = *segment;
				*first_landed = (*first_landed).min(*landed);
				*last_landed = (*last_landed).max(*landed);
			}
			_ => spans.push((*segment, *segment, *landed, *landed)),
		}
	}

	let newest = segments.iter().max_by_key(|(_, landed)| *landed);
	Inventory {
		spans: spans
			.into_iter()
			.map(
				|(first, last, first_landed_at, last_landed_at)| WalArchiveSpan {
					archive_id,
					timeline: i64::from(first.timeline),
					first_segment: first.to_string(),
					last_segment: last.to_string(),
					first_landed_at,
					last_landed_at,
				},
			)
			.collect(),
		history_timelines,
		size_bytes,
		newest_segment: newest.map(|(s, _)| s.to_string()),
		newest_landed_at: newest.map(|(_, landed)| *landed),
	}
}

/// What retention deletes from an archive whose oldest retained base backup
/// was taken at `keep_from`: every segment that landed before then, and the
/// history files of timelines older than any segment kept, since a kept
/// timeline's own history file names its ancestry.
// spec: BKJ#maintenance
pub fn expired(objects: &[Listed], keep_from: Timestamp) -> Vec<String> {
	let kept_timelines = objects
		.iter()
		.filter_map(|o| match WalObject::classify(o.file_name()) {
			WalObject::Segment(s) if o.landed >= keep_from => Some(s.timeline),
			_ => None,
		});
	let oldest_kept = kept_timelines.min();
	objects
		.iter()
		.filter(|o| match WalObject::classify(o.file_name()) {
			WalObject::Segment(_) => o.landed < keep_from,
			WalObject::History(tli) => oldest_kept.is_some_and(|kept| tli < kept),
			WalObject::Other => false,
		})
		.map(|o| o.key.clone())
		.collect()
}

async fn list(s3: &aws_sdk_s3::Client, bucket: &str, prefix: &str) -> Result<Vec<Listed>> {
	let mut out = Vec::new();
	let mut pages = s3
		.list_objects_v2()
		.bucket(bucket)
		.prefix(prefix)
		.into_paginator()
		.send();
	while let Some(page) = pages.next().await {
		let page = page.with_context(|| format!("list {prefix}"))?;
		for object in page.contents() {
			let (Some(key), Some(modified)) = (object.key(), object.last_modified()) else {
				continue;
			};
			let landed = Timestamp::from_second(modified.secs())
				.context("an object's modification time is out of range")?;
			out.push(Listed {
				key: key.to_string(),
				landed,
				size: object.size().unwrap_or_default(),
			});
		}
	}
	Ok(out)
}

async fn delete(s3: &aws_sdk_s3::Client, bucket: &str, keys: &[String]) -> Result<()> {
	use aws_sdk_s3::types::{Delete, ObjectIdentifier};
	for chunk in keys.chunks(1000) {
		let objects = chunk
			.iter()
			.map(|k| ObjectIdentifier::builder().key(k).build())
			.collect::<Result<Vec<_>, _>>()?;
		let out = s3
			.delete_objects()
			.bucket(bucket)
			.delete(
				Delete::builder()
					.set_objects(Some(objects))
					.quiet(true)
					.build()?,
			)
			.send()
			.await
			.context("delete expired WAL")?;
		if let Some(err) = out.errors().first() {
			anyhow::bail!(
				"deleting {} failed: {}",
				err.key().unwrap_or_default(),
				err.message().unwrap_or_default()
			);
		}
	}
	Ok(())
}

async fn db(worker: &Worker) -> Result<database::PooledConnection> {
	worker
		.pool
		.get()
		.await
		.map_err(|e| anyhow::anyhow!("db connection: {e}"))
}

/// Whether any of a group's current archives has gone a day without
/// inspection.
pub async fn inspection_due(
	conn: &mut AsyncPgConnection,
	group_id: Uuid,
	now: Timestamp,
) -> Result<bool> {
	let every = jiff::SignedDuration::try_from(INSPECT_EVERY)?;
	Ok(WalArchive::list_for_group(conn, group_id)
		.await
		.map_err(|e| anyhow::anyhow!(e))?
		.iter()
		.any(|a| {
			a.current
				&& a.inspected_at
					.is_none_or(|at| now.duration_since(at) >= every)
		}))
}

/// Inspect every archive in a group's storage, and make a base backup due for
/// each archiving cluster whose newest gap no base backup follows.
// spec: BKJ#inspection
// spec: BKO#when-a-backup-is-due
pub async fn inspect_group(worker: &Worker, config: &ServerGroupBackupConfig) -> Result<()> {
	let archives = WalArchive::list_for_group(&mut *db(worker).await?, config.group_id)
		.await
		.map_err(|e| anyhow::anyhow!(e))?;
	if archives.is_empty() {
		return Ok(());
	}
	let s3 = worker
		.creds
		.s3_client(&config.maintenance_role_arn, config.region.as_deref())
		.await;
	for archive in archives {
		let objects = list(&s3, &config.bucket, &wals_prefix(&archive)).await?;
		let per_log = segments_per_log(archive.segment_size.max(0) as u64);
		let inventory = fold_listing(archive.id, &objects, per_log);
		let mut conn = db(worker).await?;
		WalArchiveSpan::record(&mut conn, archive.id, &inventory, Timestamp::now())
			.await
			.map_err(|e| anyhow::anyhow!(e))?;
		if archive.current && archive.state() == ArchiveState::Archiving {
			let view = ArchiveView::of(&mut conn, vec![archive])
				.await
				.map_err(|e| anyhow::anyhow!(e))?;
			if let Some(view) = view.first()
				&& let Some(gap) = &view.analysis.uncovered_gap
			{
				WalArchive::mark_base_due(&mut conn, view.archive.id, gap.to)
					.await
					.map_err(|e| anyhow::anyhow!(e))?;
			}
		}
	}
	info!(group = %config.group_id, "WAL archive inspection complete");
	Ok(())
}

/// Keep each of a group's archives to what its base backups need: delete what
/// landed before the oldest of them, or the whole archive and its record when
/// none is left and the cluster is not archiving to it.
///
/// Nothing is pruned before the group's repository has been inspected, since
/// until then Canopy cannot tell which base backups are retained.
// spec: BKJ#maintenance
pub async fn prune_group(worker: &Worker, config: &ServerGroupBackupConfig) -> Result<()> {
	let mut conn = db(worker).await?;
	if BackupRepoSnapshot::last_inspected_at_for_group(&mut conn, config.group_id)
		.await
		.map_err(|e| anyhow::anyhow!(e))?
		.is_none()
	{
		return Ok(());
	}
	let archives = WalArchive::list_for_group(&mut conn, config.group_id)
		.await
		.map_err(|e| anyhow::anyhow!(e))?;
	drop(conn);
	if archives.is_empty() {
		return Ok(());
	}
	let s3 = worker
		.creds
		.s3_client(&config.maintenance_role_arn, config.region.as_deref())
		.await;
	for archive in archives {
		let objects = list(&s3, &config.bucket, &wals_prefix(&archive)).await?;
		let per_log = segments_per_log(archive.segment_size.max(0) as u64);
		let inventory = fold_listing(archive.id, &objects, per_log);
		let mut conn = db(worker).await?;
		let moments = base_backup_moments(
			&mut conn,
			archive.group_id,
			archive.machine_id,
			&archive.base_type,
		)
		.await
		.map_err(|e| anyhow::anyhow!(e))?;
		let analysis = analyse(&inventory.spans, &moments);
		match analysis.base_backups.first() {
			Some(&oldest) => {
				let expired = expired(&objects, oldest);
				if !expired.is_empty() {
					delete(&s3, &config.bucket, &expired).await?;
					info!(
						group = %config.group_id,
						archive = %archive.id,
						deleted = expired.len(),
						"WAL archive retention applied",
					);
				}
			}
			None if !(archive.current && archive.state() == ArchiveState::Archiving) => {
				let keys: Vec<String> = objects.iter().map(|o| o.key.clone()).collect();
				delete(&s3, &config.bucket, &keys).await?;
				WalArchive::delete(&mut conn, archive.id)
					.await
					.map_err(|e| anyhow::anyhow!(e))?;
				info!(
					group = %config.group_id,
					archive = %archive.id,
					"WAL archive with no base backups left deleted",
				);
			}
			// Archiving, and its first base backup not yet retained: keep it all.
			None => warn!(
				group = %config.group_id,
				archive = %archive.id,
				"WAL archive has no base backup yet; keeping everything",
			),
		}
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use commons_types::backup::wal::DEFAULT_SEGMENTS_PER_LOG;

	use super::*;

	fn ts(s: &str) -> Timestamp {
		s.parse().unwrap()
	}

	fn obj(name: &str, landed: &str) -> Listed {
		Listed {
			key: format!("barman/m/7001/wals/0000000100000000/{name}"),
			landed: ts(landed),
			size: 10,
		}
	}

	#[test]
	fn a_listing_folds_into_runs_and_gaps() {
		let objects = [
			obj("000000010000000000000001", "2026-12-01T01:00:00Z"),
			obj("000000010000000000000002.gz", "2026-12-01T02:00:00Z"),
			obj("000000010000000000000003", "2026-12-01T03:00:00Z"),
			obj("000000010000000000000006", "2026-12-01T06:00:00Z"),
			obj("00000002.history", "2026-12-01T06:30:00Z"),
			obj(
				"000000010000000000000003.00000028.backup",
				"2026-12-01T03:00:00Z",
			),
		];
		let inv = fold_listing(Uuid::nil(), &objects, DEFAULT_SEGMENTS_PER_LOG);
		assert_eq!(inv.spans.len(), 2);
		assert_eq!(inv.spans[0].first_segment, "000000010000000000000001");
		assert_eq!(inv.spans[0].last_segment, "000000010000000000000003");
		assert_eq!(inv.spans[1].first_segment, "000000010000000000000006");
		assert_eq!(inv.history_timelines, vec![2]);
		assert_eq!(inv.size_bytes, 60);
		assert_eq!(
			inv.newest_segment.as_deref(),
			Some("000000010000000000000006")
		);
	}

	#[test]
	fn retention_keeps_what_the_oldest_base_backup_needs() {
		let objects = [
			obj("00000001.history", "2026-11-01T00:00:00Z"),
			obj("000000010000000000000001", "2026-11-01T01:00:00Z"),
			obj("00000002.history", "2026-11-02T00:00:00Z"),
			obj("000000020000000000000002", "2026-11-02T01:00:00Z"),
			obj("000000020000000000000003", "2026-12-01T01:00:00Z"),
		];
		let expired = expired(&objects, ts("2026-11-15T00:00:00Z"));
		let names: Vec<&str> = expired
			.iter()
			.map(|k| k.rsplit('/').next().unwrap())
			.collect();
		assert_eq!(
			names,
			vec![
				"00000001.history",
				"000000010000000000000001",
				"000000020000000000000002"
			]
		);
	}
}
