//! WAL archive inspection and retention, read from the group's bucket rather
//! than from what devices report.
//!
//! An archive lives at `barman/<machine id>/<system identifier>/wals/` in the
//! group's bucket. Inspection lists it whole, classifies each key by the
//! shared barman library's layout, and records the runs of full segments it
//! holds and the analysis that follows by replay from its oldest segment and
//! from each base backup (see [`database::backup::wal::analyse`]). Maintenance
//! deletes what replay from the archive's oldest retained base backup does not
//! need.

use std::{collections::HashSet, path::Path, time::Duration};

use anyhow::{Context, Result};
use commons_servers::backup_secrets::{BackupSecrets, ExposeSecret as _};
use commons_types::backup::ArchiveState;
use database::{
	BackupRepoSnapshot, BackupRun, ServerGroupBackupConfig,
	backup::wal::{
		BaseBackup, Inventory, WalArchive, WalArchiveSpan, analyse,
		barman::{
			ArchivedObject, Classified, Client, FetchOutcome, Identities, Identity, SegmentName,
			SegmentSize, ServerName, ServerRoot, Timeline, TimelineHistory, WalFile, classify,
			fetch, latest_timeline,
		},
		base_backups,
	},
	backup::wal_keys::BaseKey,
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

/// Fold a classified listing into the runs of full segments held on each
/// timeline, the history files' timelines, the total size, and the newest
/// segment. Only a full segment in the archive's object format counts as
/// held.
// spec: BKJ#inspection
pub fn fold_listing(archive_id: Uuid, objects: &[ArchivedObject], size: SegmentSize) -> Inventory {
	let mut segments: Vec<(u64, SegmentName, Timestamp)> = Vec::new();
	let mut history_timelines = Vec::new();
	let mut size_bytes = 0;
	for object in objects {
		size_bytes += i64::try_from(object.size).unwrap_or(i64::MAX);
		match object.classified {
			Classified::Wal {
				file: WalFile::Segment(segment),
			} => {
				if let Some(n) = size.segment_number(segment) {
					segments.push((n, segment, object.uploaded));
				}
			}
			Classified::Wal {
				file: WalFile::TimelineHistory(timeline),
			} => history_timelines.push(i64::from(timeline.get())),
			_ => {}
		}
	}
	segments.sort_by_key(|(n, s, landed)| (s.timeline, *n, *landed));
	segments.dedup_by_key(|(_, s, _)| *s);
	history_timelines.sort();
	history_timelines.dedup();

	// (first, last, first number, last number, first landed, last landed)
	let mut spans: Vec<(SegmentName, SegmentName, u64, Timestamp, Timestamp)> = Vec::new();
	for (n, segment, landed) in &segments {
		match spans.last_mut() {
			Some((first, last, last_n, first_landed, last_landed))
				if first.timeline == segment.timeline && *last_n + 1 == *n =>
			{
				*last = *segment;
				*last_n = *n;
				*first_landed = (*first_landed).min(*landed);
				*last_landed = (*last_landed).max(*landed);
			}
			_ => spans.push((*segment, *segment, *n, *landed, *landed)),
		}
	}

	let newest = segments.iter().max_by_key(|(_, _, landed)| *landed);
	Inventory {
		spans: spans
			.into_iter()
			.map(
				|(first, last, _, first_landed_at, last_landed_at)| WalArchiveSpan {
					archive_id,
					timeline: i64::from(first.timeline.get()),
					first_segment: first.to_string(),
					last_segment: last.to_string(),
					first_landed_at,
					last_landed_at,
				},
			)
			.collect(),
		history_timelines,
		size_bytes,
		newest_segment: newest.map(|(_, s, _)| s.to_string()),
		newest_landed_at: newest.map(|(_, _, landed)| *landed),
		analysis: Default::default(),
	}
}

/// What retention deletes from an archive given the base backups retention
/// keeps: every segment, partial segment and backup history file before the
/// segment holding where replay from the oldest of them starts, and every
/// timeline history file before that base backup's timeline. Nothing is
/// deleted without a base backup to measure from, and a foreign object is
/// never deleted.
// spec: BKJ#maintenance
pub fn expired(objects: &[ArchivedObject], bases: &[BaseBackup]) -> Vec<String> {
	let Some(oldest) = bases
		.iter()
		.min_by_key(|b| b.size.segment_number_at(b.start.position))
	else {
		return Vec::new();
	};
	let size = oldest.size;
	let cut = size.segment_number_at(oldest.start.position);
	let from_timeline = oldest.start.timeline;
	objects
		.iter()
		.filter(|o| match o.classified {
			Classified::Wal {
				file: WalFile::TimelineHistory(timeline),
				..
			} => timeline < from_timeline,
			Classified::Wal { file, .. } => file
				.segment()
				.and_then(|s| size.segment_number(s))
				.is_some_and(|n| n < cut),
			Classified::Foreign => false,
		})
		.map(|o| o.key.clone())
		.collect()
}

/// The base keys of an archive that retention no longer needs, by run: those
/// minted before the key of the oldest retained base backup's run. A base
/// archive is read under its own key, and retention keeps every object a
/// retained base backup replays through, so a key goes only once every base
/// backup that needed it has. Nothing is deleted without a retained base
/// backup to measure from, nor where that base backup has no key, which is a
/// base backup nothing was minted for.
// spec: BKJ#wal-archive-maintenance
pub fn expired_keys(keys: &[BaseKey], bases: &[BaseBackup]) -> Vec<Uuid> {
	let Some(oldest) = bases
		.iter()
		.min_by_key(|b| b.size.segment_number_at(b.start.position))
	else {
		return Vec::new();
	};
	let Some(floor) = oldest
		.run_id
		.and_then(|run| keys.iter().find(|k| k.run_id == run))
	else {
		return Vec::new();
	};
	keys.iter()
		.filter(|k| k.minted_at < floor.minted_at)
		.map(|k| k.run_id)
		.collect()
}

/// The keys of an archive's objects Canopy recognises as its own: segments,
/// partial segments, backup history files and timeline history files. An
/// archive deleted whole leaves anything else where it is, as retention does.
// spec: BKJ#wal-archive-maintenance
pub fn recognised(objects: &[ArchivedObject]) -> Vec<String> {
	objects
		.iter()
		.filter(|o| matches!(o.classified, Classified::Wal { .. }))
		.map(|o| o.key.clone())
		.collect()
}

/// List an archive's `wals/` whole, classifying each key by the layout.
async fn list(
	s3: &aws_sdk_s3::Client,
	bucket: &str,
	root: &ServerRoot,
) -> Result<Vec<ArchivedObject>> {
	let prefix = format!("{root}wals/");
	let mut out = Vec::new();
	let mut pages = s3
		.list_objects_v2()
		.bucket(bucket)
		.prefix(&prefix)
		.into_paginator()
		.send();
	while let Some(page) = pages.next().await {
		let page = page.with_context(|| format!("list {prefix}"))?;
		for object in page.contents() {
			let (Some(key), Some(modified)) = (object.key(), object.last_modified()) else {
				continue;
			};
			let uploaded = Timestamp::from_second(modified.secs())
				.context("an object's modification time is out of range")?;
			out.push(ArchivedObject {
				key: key.to_string(),
				classified: classify(root, key),
				size: u64::try_from(object.size().unwrap_or_default()).unwrap_or_default(),
				uploaded,
			});
		}
	}
	Ok(out)
}

/// Fetch and parse the history file of the listing's latest timeline, where
/// that timeline is past the first. `None` when the archive holds no readable
/// copy of it, which leaves replay to the timelines it can follow without it.
///
/// The file is read with the archive's identities: one no identity opens, or
/// whose checksum does not verify, is unreadable, as one that does not parse
/// is.
// spec: BKJ#inspection
async fn latest_history(
	client: &Client,
	server: &ServerName,
	identities: Option<&Identities>,
	objects: &[ArchivedObject],
) -> Result<Option<TimelineHistory>> {
	let Some(target) = latest_timeline(objects.iter().map(|o| &o.classified)) else {
		return Ok(None);
	};
	if target == Timeline::FIRST {
		return Ok(None);
	}
	let file = WalFile::TimelineHistory(target);
	let Some(object) = objects
		.iter()
		.find(|o| o.classified == Classified::Wal { file })
	else {
		warn!(%target, "WAL archive holds no readable history file for its latest timeline");
		return Ok(None);
	};
	if object.size > HISTORY_LIMIT {
		warn!(key = %object.key, size = object.size, "timeline history file is too large to read");
		return Ok(None);
	}
	let Some(identities) = identities else {
		warn!(key = %object.key, "WAL archive holds no base key to read its history file with");
		return Ok(None);
	};
	let dir = tempfile::tempdir().context("a place to read the history file to")?;
	let dest = dir.path().join("history");
	let outcome = fetch(
		client,
		server,
		&file,
		identities,
		&dest,
		Some(HISTORY_LIMIT),
	)
	.await
	.with_context(|| format!("get {}", object.key))?;
	match outcome {
		FetchOutcome::Fetched { key } => Ok(read_history(target, &dest)
			.inspect_err(|e| warn!(%key, "unreadable timeline history file: {e:#}"))
			.ok()),
		FetchOutcome::NotFound => Ok(None),
		FetchOutcome::Unopenable { key } => {
			warn!(%key, "no base key of the archive opens its timeline history file");
			Ok(None)
		}
		FetchOutcome::OverLimit { key, limit } => {
			warn!(%key, limit, "timeline history file is too large to read");
			Ok(None)
		}
		FetchOutcome::Corrupt { key, cause } => {
			warn!(%key, ?cause, "timeline history file is corrupt");
			Ok(None)
		}
	}
}

/// The identities Canopy holds for an archive's base keys, or `None` where it
/// holds none. A key whose identity cannot be read is left out, with a
/// warning, and does not stop the others being used.
// spec: BKJ#inspection
async fn archive_identities(
	conn: &mut AsyncPgConnection,
	secrets: &BackupSecrets,
	archive_id: Uuid,
) -> Result<Option<Identities>> {
	let keys = BaseKey::for_archive(conn, archive_id)
		.await
		.map_err(|e| anyhow::anyhow!(e))?;
	let mut held: Vec<Identity> = Vec::new();
	for key in &keys {
		let read = secrets
			.read_base_key(key)
			.await
			.map_err(|e| anyhow::anyhow!("{e}"))
			.and_then(|secret| {
				secret
					.expose_secret()
					.parse::<Identity>()
					.map_err(|e| anyhow::anyhow!("{e}"))
			});
		match read {
			Ok(identity) => held.push(identity),
			Err(e) => warn!(%archive_id, run = %key.run_id, "base key unreadable: {e:#}"),
		}
	}
	Ok(Identities::new(held).ok())
}

/// Most bytes a timeline history file may hold, compressed or decompressed.
///
/// The archive is written by the machine agent, under credentials Canopy
/// issued it, so what it holds is the agent's to choose: a history file of a
/// few lines per branch point is what postgres writes, and one far larger is
/// not read. The library stops writing past it, so a file that decompresses
/// without bound fills nothing.
const HISTORY_LIMIT: u64 = 1024 * 1024;

/// Parse a fetched history file.
fn read_history(target: Timeline, path: &Path) -> Result<TimelineHistory> {
	let content = std::fs::read_to_string(path)?;
	Ok(TimelineHistory::parse(target, &content)?)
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

/// The groups holding a current archive that has gone a day without
/// inspection, asked for once a tick rather than once per group.
pub async fn groups_due_for_inspection(
	conn: &mut AsyncPgConnection,
	now: Timestamp,
) -> Result<HashSet<Uuid>> {
	let cutoff = now
		.checked_sub(jiff::SignedDuration::try_from(INSPECT_EVERY)?)
		.context("the inspection cutoff is out of range")?;
	WalArchive::groups_with_inspection_due(conn, cutoff)
		.await
		.map_err(|e| anyhow::anyhow!(e))
}

/// Inspect every archive in a group's storage, and make a base backup due for
/// each archiving cluster whose newest gap no base backup follows.
// spec: BKJ#inspection
// spec: BKO#due-backups
pub async fn inspect_group(worker: &Worker, config: &ServerGroupBackupConfig) -> Result<()> {
	let mut conn = db(worker).await?;
	let now = Timestamp::now();
	let archives: Vec<WalArchive> = WalArchive::list_for_group(&mut conn, config.group_id)
		.await
		.map_err(|e| anyhow::anyhow!(e))?
		.into_iter()
		.filter(|a| needs_inspection(a.current, a.inspected_at, now))
		.collect();
	if archives.is_empty() {
		return Ok(());
	}
	let mut bases = base_backups(&mut conn, config.group_id)
		.await
		.map_err(|e| anyhow::anyhow!(e))?;
	// Each archive's listing waits on the bucket, and other groups' passes run
	// alongside this one, so the pass holds no connection while it lists.
	drop(conn);
	let s3 = worker
		.creds
		.s3_client(&config.maintenance_role_arn, config.region.as_deref())
		.await;
	let credentials = worker
		.creds
		.wal_credentials(&config.maintenance_role_arn, config.region.as_deref())
		.await;
	let mut outcomes = Outcomes::default();
	for archive in archives {
		let client = worker.creds.wal_client(
			credentials.clone(),
			&config.bucket,
			&archive.prefix(),
			config.region.as_deref(),
		);
		outcomes.record(
			archive.id,
			"inspect",
			match client {
				Ok(client) => {
					inspect_archive(
						worker,
						config,
						&s3,
						&client,
						&archive,
						&bases.remove(&archive.id).unwrap_or_default(),
					)
					.await
				}
				Err(e) => Err(e),
			},
		);
	}
	info!(
		group = %config.group_id,
		failed = outcomes.failed.len(),
		"WAL archive inspection complete",
	);
	outcomes.into_result()
}

/// Whether a pass over the group inspects this archive.
///
/// A current archive is, every pass, since its cluster is writing to it. One
/// no longer current receives no WAL, so its listing changes only as retention
/// prunes it and its recoverable ranges only as its base backups expire: a
/// day between its inspections loses nothing, where listing it after every
/// repository inspection would re-read a year of WAL each time.
// spec: BKJ#wal-archive-inspection
fn needs_inspection(current: bool, inspected_at: Option<Timestamp>, now: Timestamp) -> bool {
	current
		|| inspected_at.is_none_or(|at| {
			jiff::SignedDuration::try_from(INSPECT_EVERY)
				.is_ok_and(|every| now.duration_since(at) >= every)
		})
}

/// Inspect one archive: record what its storage holds, and make a base backup
/// due where its newest gap no base backup follows.
// spec: BKJ#inspection
// spec: BKO#due-backups
async fn inspect_archive(
	worker: &Worker,
	config: &ServerGroupBackupConfig,
	s3: &aws_sdk_s3::Client,
	client: &Client,
	archive: &WalArchive,
	bases: &[BaseBackup],
) -> Result<()> {
	let (Some(root), Some(server)) = (archive.root(), archive.server()) else {
		warn!(archive = %archive.id, "WAL archive has no readable key root");
		return Ok(());
	};
	let objects = list(s3, &config.bucket, &root).await?;
	let mut conn = db(worker).await?;
	let identities = archive_identities(&mut conn, &worker.secrets, archive.id).await?;
	drop(conn);
	let history = latest_history(client, &server, identities.as_ref(), &objects).await?;
	let mut conn = db(worker).await?;
	let size = archive.size();
	let mut inventory = fold_listing(archive.id, &objects, size);
	inventory.analysis = analyse(&objects, history.as_ref(), bases, size);
	WalArchiveSpan::record(&mut conn, archive.id, &inventory, Timestamp::now())
		.await
		.map_err(|e| anyhow::anyhow!(e))?;
	if archive.current
		&& archive.state() == ArchiveState::Archiving
		&& let Some(gap) = &inventory.analysis.uncovered_gap
	{
		WalArchive::mark_base_due(&mut conn, archive.id, gap.to)
			.await
			.map_err(|e| anyhow::anyhow!(e))?;
	}
	Ok(())
}

/// How a pass over a group's archives went, one archive at a time.
///
/// An archive is its own machine's, and its storage its own prefix, so one
/// that cannot be read leaves the group's others to be read: a transient
/// failure on one machine would otherwise stall every other archive's
/// detections behind it. The pass still fails where every archive did, so a
/// group whose storage or role is broken backs off rather than reporting a
/// clean run.
#[derive(Default)]
struct Outcomes {
	attempted: usize,
	failed: Vec<anyhow::Error>,
}

impl Outcomes {
	fn record(&mut self, archive: Uuid, op: &str, result: Result<()>) {
		self.attempted += 1;
		if let Err(e) = result {
			warn!(%archive, op, "WAL archive pass failed: {e:#}");
			self.failed.push(e);
		}
	}

	/// The pass fails where any archive did, so its backoff throttles the
	/// retries. An archive that fails records no inspection, so its group
	/// stays due and would otherwise be swept again every tick, re-listing
	/// every healthy archive in it along the way.
	fn into_result(self) -> Result<()> {
		let failed = self.failed.len();
		let Some(first) = self.failed.into_iter().next() else {
			return Ok(());
		};
		Err(first).context(format!(
			"{failed} of {attempted} WAL archives failed",
			attempted = self.attempted
		))
	}
}

/// What retention does with one archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Disposal {
	/// Keep what replay from the oldest base backup needs, and delete the rest.
	Prune,
	/// Delete the archive whole, and its record with it.
	DeleteWhole,
	/// Leave it alone.
	Keep,
}

/// What to do with one archive, from what is known of it before its storage
/// is listed.
struct Standing<'a> {
	/// The archive's base backups in the group's inventory.
	bases: &'a [BaseBackup],
	/// Whether its cluster is archiving to it.
	archiving: bool,
	/// Whether the inventory holds every base backup retention keeps (see
	/// [`inventory_is_current`]).
	inventory_is_current: bool,
	/// Whether an inspection has ever found a base backup for it.
	had_base_backup: bool,
}

/// What retention does with an archive.
///
/// An archive is deleted whole only when its base backups are known to have
/// all gone. Reading none is not enough: a base backup taken since the last
/// inspection is in no inventory, and a snapshot whose replay-start tags do
/// not read is in no archive at all, so a fault in tagging would otherwise
/// read as every archive having none and delete its WAL for good. Only an
/// archive that has had a base backup, read from a current inventory, can be
/// known to have lost them all.
// spec: BKJ#wal-archive-maintenance
fn disposal(standing: &Standing) -> Disposal {
	if !standing.bases.is_empty() {
		Disposal::Prune
	} else if standing.archiving || !standing.inventory_is_current || !standing.had_base_backup {
		Disposal::Keep
	} else {
		Disposal::DeleteWhole
	}
}

/// Whether the group's inventory holds every base backup retention keeps: it
/// does once the repository has been inspected since the group's newest
/// successful backup.
// spec: BKJ#maintenance
async fn inventory_is_current(conn: &mut AsyncPgConnection, group_id: Uuid) -> Result<bool> {
	let Some(inspected) = BackupRepoSnapshot::last_inspected_at_for_group(conn, group_id)
		.await
		.map_err(|e| anyhow::anyhow!(e))?
	else {
		return Ok(false);
	};
	Ok(BackupRun::latest_backup_at_for_group(conn, group_id)
		.await
		.map_err(|e| anyhow::anyhow!(e))?
		.is_none_or(|backed_up| backed_up <= inspected))
}

/// Keep each of a group's archives to what its base backups need: delete what
/// replay from the oldest of them does not reach, or the whole archive and its
/// record when none is left and the cluster is not archiving to it.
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
	let inventory_current = inventory_is_current(&mut conn, config.group_id).await?;
	let archives = WalArchive::list_for_group(&mut conn, config.group_id)
		.await
		.map_err(|e| anyhow::anyhow!(e))?;
	if archives.is_empty() {
		return Ok(());
	}
	let mut bases = base_backups(&mut conn, config.group_id)
		.await
		.map_err(|e| anyhow::anyhow!(e))?;
	drop(conn);
	let s3 = worker
		.creds
		.s3_client(&config.maintenance_role_arn, config.region.as_deref())
		.await;
	let mut outcomes = Outcomes::default();
	for archive in archives {
		outcomes.record(
			archive.id,
			"prune",
			prune_archive(
				worker,
				config,
				&s3,
				&archive,
				&bases.remove(&archive.id).unwrap_or_default(),
				inventory_current,
			)
			.await,
		);
	}
	outcomes.into_result()
}

/// Delete the base keys of an archive that retention no longer needs: each
/// identity from the secret store, then its record. Run only after the
/// archive's expired objects are deleted. A key whose identity is already gone
/// is not an error, so a pass that stopped between the two is finished by the
/// next.
// spec: BKJ#wal-archive-maintenance
async fn delete_keys(
	conn: &mut AsyncPgConnection,
	secrets: &BackupSecrets,
	archive_id: Uuid,
	bases: &[BaseBackup],
) -> Result<()> {
	let keys = BaseKey::for_archive(conn, archive_id)
		.await
		.map_err(|e| anyhow::anyhow!(e))?;
	let expired = expired_keys(&keys, bases);
	for key in keys.iter().filter(|k| expired.contains(&k.run_id)) {
		secrets
			.forget_base_key(key)
			.await
			.map_err(|e| anyhow::anyhow!(e.error))?;
		BaseKey::delete(conn, key.run_id)
			.await
			.map_err(|e| anyhow::anyhow!(e))?;
	}
	if !expired.is_empty() {
		info!(
			archive = %archive_id,
			deleted = expired.len(),
			"WAL archive base keys no retained base backup needs deleted",
		);
	}
	Ok(())
}

/// Keep one archive to what its base backups need.
// spec: BKJ#maintenance
async fn prune_archive(
	worker: &Worker,
	config: &ServerGroupBackupConfig,
	s3: &aws_sdk_s3::Client,
	archive: &WalArchive,
	bases: &[BaseBackup],
	inventory_current: bool,
) -> Result<()> {
	let Some(root) = archive.root() else {
		return Ok(());
	};
	let archiving = archive.current && archive.state() == ArchiveState::Archiving;
	// The disposal is known before the archive is listed, and an archive
	// waiting on its first base backup is kept on every pass: listing it, a
	// year of WAL at a few hundred pages, would be for nothing.
	match disposal(&Standing {
		bases,
		archiving,
		inventory_is_current: inventory_current,
		had_base_backup: archive.base_backup_seen_at.is_some(),
	}) {
		Disposal::Prune => {
			let objects = list(s3, &config.bucket, &root).await?;
			let expired = expired(&objects, bases);
			if !expired.is_empty() {
				delete(s3, &config.bucket, &expired).await?;
				info!(
					group = %config.group_id,
					archive = %archive.id,
					deleted = expired.len(),
					"WAL archive retention applied",
				);
			}
			delete_keys(&mut *db(worker).await?, &worker.secrets, archive.id, bases).await?;
		}
		Disposal::DeleteWhole => {
			let objects = list(s3, &config.bucket, &root).await?;
			let keys = recognised(&objects);
			delete(s3, &config.bucket, &keys).await?;
			worker
				.secrets
				.delete_base_keys(archive.id)
				.await
				.map_err(|e| anyhow::anyhow!(e))?;
			WalArchive::delete(&mut *db(worker).await?, archive.id)
				.await
				.map_err(|e| anyhow::anyhow!(e))?;
			info!(
				group = %config.group_id,
				archive = %archive.id,
				"WAL archive with no base backups left deleted",
			);
		}
		Disposal::Keep => {
			warn!(
				group = %config.group_id,
				archive = %archive.id,
				archiving,
				inventory_current,
				had_base_backup = archive.base_backup_seen_at.is_some(),
				"WAL archive has no base backup to keep it to; keeping everything",
			);
		}
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use commons_servers::{backup_secrets::SecretString, wal_keys};
	use database::backup::wal::barman::{Start, WalPosition};

	use super::{
		super::stand_in_store::{self, StandInStore},
		*,
	};

	fn ts(s: &str) -> Timestamp {
		s.parse().unwrap()
	}

	fn root() -> ServerRoot {
		ServerRoot::new("barman/m", &ServerName::new("7001").unwrap())
	}

	fn obj(file: &str, landed: &str) -> ArchivedObject {
		raw(
			&format!("{file}{}", database::backup::wal::barman::SUFFIX),
			landed,
		)
	}

	/// An object under `wals/` that is not in the archive's object format.
	fn foreign(file: &str, landed: &str) -> ArchivedObject {
		raw(file, landed)
	}

	fn raw(file: &str, landed: &str) -> ArchivedObject {
		let key = if file.len() > 16 && !file.contains(".history") && !file.starts_with('x') {
			format!("{}wals/{}/{file}", root(), &file[..16])
		} else {
			format!("{}wals/{file}", root())
		};
		ArchivedObject {
			classified: classify(&root(), &key),
			key,
			size: 10,
			uploaded: ts(landed),
		}
	}

	fn file_names(keys: &[String]) -> Vec<&str> {
		keys.iter().map(|k| k.rsplit('/').next().unwrap()).collect()
	}

	// spec: BKJ#inspection
	#[test]
	fn a_listing_folds_into_runs_of_full_readable_segments() {
		let objects = [
			obj("000000010000000000000001", "2026-12-01T01:00:00Z"),
			foreign("000000010000000000000002.gz", "2026-12-01T02:00:00Z"),
			obj("000000010000000000000003", "2026-12-01T03:00:00Z"),
			foreign("000000010000000000000004.bz2", "2026-12-01T04:00:00Z"),
			foreign("000000010000000000000007.zst", "2026-12-01T04:30:00Z"),
			obj("000000010000000000000005.partial", "2026-12-01T05:00:00Z"),
			obj("000000010000000000000006", "2026-12-01T06:00:00Z"),
			obj("00000002.history", "2026-12-01T06:30:00Z"),
			obj(
				"000000010000000000000003.00000028.backup",
				"2026-12-01T03:00:00Z",
			),
			foreign("xnotes.txt", "2026-12-01T07:00:00Z"),
		];
		let inv = fold_listing(Uuid::nil(), &objects, SegmentSize::DEFAULT);
		let runs: Vec<(&str, &str)> = inv
			.spans
			.iter()
			.map(|s| (s.first_segment.as_str(), s.last_segment.as_str()))
			.collect();
		assert_eq!(
			runs,
			vec![
				("000000010000000000000001", "000000010000000000000001"),
				("000000010000000000000003", "000000010000000000000003"),
				("000000010000000000000006", "000000010000000000000006"),
			]
		);
		assert_eq!(inv.history_timelines, vec![2]);
		assert_eq!(inv.size_bytes, 100);
		assert_eq!(
			inv.newest_segment.as_deref(),
			Some("000000010000000000000006")
		);
	}

	/// Retention cuts at the segment holding where the oldest base backup's
	/// replay starts, whatever the timeline and whenever a segment landed.
	// spec: BKJ#maintenance
	#[test]
	fn retention_keeps_what_replay_from_the_oldest_base_backup_needs() {
		let objects = [
			obj("00000001.history", "2026-11-01T00:00:00Z"),
			obj("000000010000000000000001", "2026-11-01T01:00:00Z"),
			obj("000000010000000000000002.partial", "2026-11-02T00:00:00Z"),
			obj("00000002.history", "2026-11-02T00:00:00Z"),
			obj("000000020000000000000002", "2026-11-02T01:00:00Z"),
			obj(
				"000000020000000000000002.00000028.backup",
				"2026-11-02T01:00:00Z",
			),
			// Uploaded late, after an outage, but older WAL than the cut.
			obj("000000020000000000000003", "2026-12-01T01:00:00Z"),
			obj("000000020000000000000004", "2026-11-20T01:00:00Z"),
			obj("00000003.history", "2026-11-25T00:00:00Z"),
			foreign("xnotes.txt", "2026-11-01T00:00:00Z"),
		];
		let base = |tl: u32, n: u64| BaseBackup {
			moment: ts("2026-11-20T00:00:00Z"),
			start: Start {
				timeline: Timeline::new(tl).unwrap(),
				position: WalPosition(n * SegmentSize::DEFAULT.bytes() + 40),
			},
			size: SegmentSize::DEFAULT,
			run_id: None,
		};
		let expired = expired(&objects, &[base(2, 6), base(2, 4)]);
		assert_eq!(
			file_names(&expired),
			vec![
				"00000001.history.zst.age",
				"000000010000000000000001.zst.age",
				"000000010000000000000002.partial.zst.age",
				"000000020000000000000002.zst.age",
				"000000020000000000000002.00000028.backup.zst.age",
				"000000020000000000000003.zst.age",
			]
		);
		assert!(
			super::expired(&objects, &[]).is_empty(),
			"nothing without a base backup"
		);
		assert!(
			!file_names(&recognised(&objects)).contains(&"xnotes.txt"),
			"an archive deleted whole leaves an object it does not recognise"
		);
		assert_eq!(recognised(&objects).len(), objects.len() - 1);
	}

	/// An archive is deleted whole only once its base backups are known to
	/// have all gone: read from a current inventory, after an inspection has
	/// found one for it. Reading none is otherwise a tagging fault or an
	/// inventory that predates the backup, and its WAL is kept.
	fn key(run: Uuid, minted: &str) -> BaseKey {
		let mut key = BaseKey::new(run, Uuid::nil(), Uuid::nil(), "age1".into());
		key.minted_at = ts(minted);
		key
	}

	/// A key goes only once the oldest retained base backup's own key is later
	/// than it, which keeps that base backup's key, and every later one,
	/// including a run's that produced no base backup.
	// spec: BKJ#wal-archive-maintenance
	#[test]
	fn a_base_key_is_kept_while_a_retained_base_backup_needs_it() {
		let (a, b, failed, c) = (
			Uuid::from_u128(1),
			Uuid::from_u128(2),
			Uuid::from_u128(3),
			Uuid::from_u128(4),
		);
		let keys = [
			key(a, "2026-11-01T00:00:00Z"),
			key(b, "2026-11-08T00:00:00Z"),
			key(failed, "2026-11-15T00:00:00Z"),
			key(c, "2026-11-22T00:00:00Z"),
		];
		let base = |n: u64, run: Option<Uuid>| BaseBackup {
			moment: ts("2026-11-20T00:00:00Z"),
			start: Start {
				timeline: Timeline::new(1).unwrap(),
				position: WalPosition(n * SegmentSize::DEFAULT.bytes() + 40),
			},
			size: SegmentSize::DEFAULT,
			run_id: run,
		};

		assert!(
			expired_keys(&keys, &[]).is_empty(),
			"no base backup retained"
		);
		assert!(
			expired_keys(&keys, &[base(2, Some(a))]).is_empty(),
			"the oldest retained base backup's own key stays"
		);
		assert_eq!(
			expired_keys(&keys, &[base(9, Some(c)), base(4, Some(b))]),
			vec![a],
			"measured from the oldest base backup, not the newest"
		);
		assert_eq!(
			expired_keys(&keys, &[base(9, Some(c))]),
			vec![a, b, failed],
			"a run that produced no base backup goes on the same condition"
		);
		assert!(
			expired_keys(&keys, &[base(2, None)]).is_empty(),
			"a base backup nothing was minted for measures nothing"
		);
		assert!(
			expired_keys(&keys, &[base(2, Some(Uuid::from_u128(9)))]).is_empty(),
			"nor does one whose key is not held"
		);
	}

	/// Deleting the keys retention no longer needs removes each from the
	/// secret store and the database, and leaves the rest, and a pass run
	/// again after one stopped between the two finishes it.
	// spec: BKJ#wal-archive-maintenance
	#[tokio::test(flavor = "multi_thread")]
	async fn expired_base_keys_go_from_the_store_and_the_database() {
		use diesel_async::SimpleAsyncConnection;
		commons_tests::db::TestDb::run(async |mut conn, _url| {
			let (group, machine, archive) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
			conn.batch_execute(&format!(
				"INSERT INTO server_groups (id, name) VALUES ('{group}', 'g');
				 INSERT INTO machines (id, name, group_id) VALUES ('{machine}', 'box', '{group}');
				 INSERT INTO wal_archives (id, group_id, machine_id, system_identifier, base_type, major_version, state)
				 VALUES ('{archive}', '{group}', '{machine}', '7001', 'tamanu-postgres', 17, 'archiving');"
			))
			.await
			.unwrap();

			let secrets = BackupSecrets::memory();
			let (old, new) = (Uuid::from_u128(1), Uuid::from_u128(2));
			for (run, minted) in [(old, "2026-11-01T00:00:00Z"), (new, "2026-11-08T00:00:00Z")] {
				let mut key = BaseKey::new(run, group, archive, wal_keys::generate().recipient);
				key.minted_at = ts(minted);
				key.store(&mut conn).await.unwrap();
				secrets
					.put_base_key(&key, &wal_keys::generate().identity)
					.await
					.unwrap();
			}
			let base = BaseBackup {
				moment: ts("2026-11-09T00:00:00Z"),
				start: Start {
					timeline: Timeline::new(1).unwrap(),
					position: WalPosition(SegmentSize::DEFAULT.bytes() + 40),
				},
				size: SegmentSize::DEFAULT,
				run_id: Some(new),
			};

			delete_keys(&mut conn, &secrets, archive, &[base]).await.unwrap();
			let kept = BaseKey::for_archive(&mut conn, archive).await.unwrap();
			assert_eq!(kept.iter().map(|k| k.run_id).collect::<Vec<_>>(), [new]);
			let held = secrets
				.try_read_secret_keys(&BaseKey::secret_name(archive))
				.await
				.unwrap()
				.unwrap();
			assert_eq!(
				held.keys().collect::<Vec<_>>(),
				[&new.to_string()],
				"the identity goes with the record"
			);

			// Nothing retained to measure from: nothing goes.
			delete_keys(&mut conn, &secrets, archive, &[]).await.unwrap();
			assert_eq!(BaseKey::for_archive(&mut conn, archive).await.unwrap().len(), 1);
		})
		.await;
	}

	// spec: BKJ#wal-archive-maintenance
	#[test]
	fn an_archive_is_deleted_whole_only_once_its_base_backups_are_known_gone() {
		let base = BaseBackup {
			moment: ts("2026-11-20T00:00:00Z"),
			start: Start {
				timeline: Timeline::new(1).unwrap(),
				position: WalPosition(SegmentSize::DEFAULT.bytes() + 40),
			},
			size: SegmentSize::DEFAULT,
			run_id: None,
		};
		let bases = [base];
		let standing = |bases, archiving, inventory_is_current, had_base_backup| Standing {
			bases,
			archiving,
			inventory_is_current,
			had_base_backup,
		};
		for (current, had) in [(true, true), (true, false), (false, true), (false, false)] {
			assert_eq!(
				disposal(&standing(&bases, false, current, had)),
				Disposal::Prune,
				"a base backup is pruned to whatever else is known"
			);
			assert_eq!(
				disposal(&standing(&[], true, current, had)),
				Disposal::Keep,
				"an archiving cluster's archive is never deleted"
			);
		}
		assert_eq!(
			disposal(&standing(&[], false, true, true)),
			Disposal::DeleteWhole
		);
		assert_eq!(
			disposal(&standing(&[], false, false, true)),
			Disposal::Keep,
			"an inventory older than the group's newest backup shows no base backup it does not hold"
		);
		assert_eq!(
			disposal(&standing(&[], false, true, false)),
			Disposal::Keep,
			"an archive no inspection ever found a base backup for may have tags that never read"
		);
	}

	/// A current archive is inspected every pass; one no longer current, at
	/// most daily.
	// spec: BKJ#wal-archive-inspection
	#[test]
	fn an_archive_no_longer_current_is_inspected_at_most_daily() {
		let now = ts("2026-12-02T12:00:00Z");
		let recently = Some(ts("2026-12-02T06:00:00Z"));
		let yesterday = Some(ts("2026-12-01T11:00:00Z"));
		assert!(needs_inspection(true, recently, now));
		assert!(needs_inspection(false, None, now));
		assert!(!needs_inspection(false, recently, now));
		assert!(needs_inspection(false, yesterday, now));
	}

	/// A store holding timeline 2's history file, written to the contract for
	/// `recipients`, and what inspection lists for it.
	struct HistoryFixture {
		store: StandInStore,
		listing: Vec<ArchivedObject>,
	}

	const HISTORY: &str = "1\t0/B000000\tno recovery target specified\n";

	impl HistoryFixture {
		async fn new(object: stand_in_store::Written) -> Self {
			let store = StandInStore::start().await;
			let listing = vec![obj("00000002.history", "2026-12-01T06:30:00Z")];
			store.put(&listing[0].key, object);
			Self { store, listing }
		}

		async fn read(&self, identities: &[&SecretString]) -> Option<TimelineHistory> {
			let identities = Identities::new(
				identities
					.iter()
					.map(|i| i.expose_secret().parse::<Identity>().unwrap()),
			)
			.ok();
			latest_history(
				&self.store.client("barman/m"),
				&ServerName::new("7001").unwrap(),
				identities.as_ref(),
				&self.listing,
			)
			.await
			.unwrap()
		}
	}

	/// A history file written to the contract is read with the identity of
	/// the recipient it was written to, whichever of its recipients that is.
	// spec: BKJ#inspection
	#[tokio::test(flavor = "multi_thread")]
	async fn a_history_file_written_to_the_contract_is_read() {
		let (previous, next) = (wal_keys::generate(), wal_keys::generate());
		let object =
			stand_in_store::write(HISTORY.as_bytes(), &[&previous.recipient, &next.recipient]);
		let fixture = HistoryFixture::new(object).await;
		for identity in [&previous.identity, &next.identity] {
			let history = fixture.read(&[identity]).await.expect("read");
			assert_eq!(history.switch_points().len(), 1);
		}
	}

	/// An object no held identity opens is unreadable, and so is one that
	/// opens but whose checksum is missing, differs, or whose content is not
	/// what its checksum was made of.
	// spec: BKJ#inspection
	#[tokio::test(flavor = "multi_thread")]
	async fn a_history_file_that_does_not_open_or_verify_is_unreadable() {
		let (held, other) = (wal_keys::generate(), wal_keys::generate());

		let fixture = HistoryFixture::new(stand_in_store::write(
			HISTORY.as_bytes(),
			&[&other.recipient],
		))
		.await;
		assert!(
			fixture.read(&[&held.identity]).await.is_none(),
			"encrypted to a key Canopy does not hold"
		);
		assert!(
			fixture
				.read(&[&held.identity, &other.identity])
				.await
				.is_some(),
			"the same object reads once Canopy holds that key"
		);

		let mut object = stand_in_store::write(HISTORY.as_bytes(), &[&held.recipient]);
		object.checksums.clear();
		assert!(
			HistoryFixture::new(object)
				.await
				.read(&[&held.identity])
				.await
				.is_none(),
			"no checksum under the key"
		);

		let mut object = stand_in_store::write(HISTORY.as_bytes(), &[&held.recipient]);
		object.checksums[0].1 = stand_in_store::checksum(&held.recipient, b"another content");
		assert!(
			HistoryFixture::new(object)
				.await
				.read(&[&held.identity])
				.await
				.is_none(),
			"a checksum of other content"
		);

		let mut object = stand_in_store::write(HISTORY.as_bytes(), &[&held.recipient]);
		object.checksums = vec![(
			stand_in_store::key_id(&other.recipient),
			stand_in_store::checksum(&other.recipient, HISTORY.as_bytes()),
		)];
		assert!(
			HistoryFixture::new(object)
				.await
				.read(&[&held.identity])
				.await
				.is_none(),
			"a checksum under another recipient's key id does not stand in for the opener's"
		);

		let mut object = stand_in_store::write(HISTORY.as_bytes(), &[&held.recipient]);
		object.body = HISTORY.as_bytes().to_vec();
		assert!(
			HistoryFixture::new(object)
				.await
				.read(&[&held.identity])
				.await
				.is_none(),
			"an object that is not an age file"
		);
	}

	/// With no identity held there is nothing to read the file with, and no
	/// request is made for it.
	// spec: BKJ#inspection
	#[tokio::test(flavor = "multi_thread")]
	async fn a_history_file_is_unreadable_where_no_base_key_is_held() {
		let held = wal_keys::generate();
		let fixture = HistoryFixture::new(stand_in_store::write(
			HISTORY.as_bytes(),
			&[&held.recipient],
		))
		.await;
		assert!(fixture.read(&[]).await.is_none());
	}

	/// A key whose identity the store cannot give up is left out, and the
	/// archive's other keys are still used.
	// spec: BKJ#inspection
	#[tokio::test(flavor = "multi_thread")]
	async fn an_unreadable_base_key_does_not_stop_the_others_being_used() {
		use diesel_async::SimpleAsyncConnection;
		commons_tests::db::TestDb::run(async |mut conn, _url| {
			let (group, machine, archive) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
			conn.batch_execute(&format!(
				"INSERT INTO server_groups (id, name) VALUES ('{group}', 'g');
				 INSERT INTO machines (id, name, group_id) VALUES ('{machine}', 'box', '{group}');
				 INSERT INTO wal_archives (id, group_id, machine_id, system_identifier, base_type, major_version, state)
				 VALUES ('{archive}', '{group}', '{machine}', '7001', 'tamanu-postgres', 17, 'archiving');"
			))
			.await
			.unwrap();

			let secrets = BackupSecrets::memory();
			assert!(
				archive_identities(&mut conn, &secrets, archive).await.unwrap().is_none(),
				"no base key"
			);

			let (held, lost) = (Uuid::from_u128(1), Uuid::from_u128(2));
			let minted = wal_keys::generate();
			for (run, put) in [(held, true), (lost, false)] {
				let generated = if put { &minted } else { &wal_keys::generate() };
				let key = BaseKey::new(run, group, archive, generated.recipient.clone());
				key.store(&mut conn).await.unwrap();
				if put {
					secrets.put_base_key(&key, &generated.identity).await.unwrap();
				}
			}
			let identities = archive_identities(&mut conn, &secrets, archive)
				.await
				.unwrap()
				.expect("one identity is held");
			let recipients: Vec<String> = identities
				.iter()
				.map(|i| i.recipient().to_string())
				.collect();
			assert_eq!(recipients, [minted.recipient]);
		})
		.await;
	}

	/// The agent writes what the archive holds, so a history file that
	/// decompresses past the cap from a small object is refused, with nothing
	/// written past the cap.
	// spec: BKJ#inspection
	#[tokio::test(flavor = "multi_thread")]
	async fn a_history_file_past_the_cap_is_unreadable() {
		let held = wal_keys::generate();
		let bomb = vec![b'\n'; (HISTORY_LIMIT + 1) as usize];
		let fixture = HistoryFixture::new(stand_in_store::write(&bomb, &[&held.recipient])).await;
		assert!(fixture.read(&[&held.identity]).await.is_none());

		let at_cap = format!(
			"{HISTORY}{}",
			"\n".repeat(HISTORY_LIMIT as usize - HISTORY.len())
		);
		let fixture =
			HistoryFixture::new(stand_in_store::write(at_cap.as_bytes(), &[&held.recipient])).await;
		assert!(
			fixture.read(&[&held.identity]).await.is_some(),
			"a file exactly at the cap is read"
		);
	}
}
