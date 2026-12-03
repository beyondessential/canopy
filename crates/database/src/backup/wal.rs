//! WAL archiving: the switch an operator sets, the archives machines report,
//! and the schedule chain a machine's base backup type follows because of
//! them.
//!
//! A cluster's archive is recorded by group, machine and system identifier,
//! from what the agent that runs backups reports on each status push (see
//! [BAK](../../../../.workhorse/specs/public-server/backup.md)). Canopy acts on
//! the state a cluster reports rather than on what it asked for, so the
//! schedule chain, the stall tracking and the due triggers all follow from the
//! reports recorded here.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use barman::{
	ArchivedObject, Classified, Reachability, SegmentName, SegmentSize, Start, Timeline,
	TimelineHistory, WalFile, WalPosition, latest_timeline, reachability,
};
/// The barman-layout WAL archive library Canopy reads archives with, shared
/// with bestool and pgro (bestool's WAL spec).
pub use bestool_kopia::barman;
use commons_errors::{AppError, Result};
use commons_types::backup::{ArchiveState, BackupType, ScheduleChain};
use diesel::prelude::*;
use diesel_async::{AsyncConnection, AsyncPgConnection, RunQueryDsl};
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// How long a completed segment may wait unarchived before its archive counts
/// as stalled.
// spec: BKJ#detection
pub const STALL_AFTER: SignedDuration = SignedDuration::from_hours(12);

// ---------------------------------------------------------------------------
// The switch
// ---------------------------------------------------------------------------

/// Which layer of the WAL archiving switch a setting is at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(tag = "layer", content = "id", rename_all = "snake_case")]
pub enum SwitchLayer {
	Fleet,
	Group(Uuid),
	Machine(Uuid),
}

impl SwitchLayer {
	fn columns(self) -> (Option<Uuid>, Option<Uuid>) {
		match self {
			Self::Fleet => (None, None),
			Self::Group(g) => (Some(g), None),
			Self::Machine(m) => (None, Some(m)),
		}
	}

	pub fn kind(self) -> &'static str {
		match self {
			Self::Fleet => "fleet",
			Self::Group(_) => "group",
			Self::Machine(_) => "machine",
		}
	}
}

/// One layer's setting of the switch.
// spec: BKO#wal-archiving
#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Selectable, utoipa::ToSchema)]
#[diesel(table_name = crate::schema::wal_archiving_switch)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct WalArchivingSwitch {
	pub id: i64,
	pub server_group_id: Option<Uuid>,
	pub machine_id: Option<Uuid>,
	pub enabled: bool,
	pub set_by: Option<String>,
	#[diesel(deserialize_as = jiff_diesel::Timestamp)]
	#[schema(value_type = String, format = DateTime)]
	pub set_at: Timestamp,
}

/// What the switch resolves to for a machine, and the layer that decided it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct EffectiveSwitch {
	/// Whether archiving is on for the machine, from the nearest layer set;
	/// off when no layer is.
	pub enabled: bool,
	/// The layer the value comes from; none when no layer is set, which is off.
	#[schema(value_type = Option<String>)]
	pub layer: Option<&'static str>,
}

impl WalArchivingSwitch {
	pub fn layer(&self) -> SwitchLayer {
		match (self.server_group_id, self.machine_id) {
			(Some(g), _) => SwitchLayer::Group(g),
			(_, Some(m)) => SwitchLayer::Machine(m),
			_ => SwitchLayer::Fleet,
		}
	}

	pub async fn get(db: &mut AsyncPgConnection, layer: SwitchLayer) -> Result<Option<Self>> {
		use crate::schema::wal_archiving_switch::dsl;
		let (group, machine) = layer.columns();
		let mut q = dsl::wal_archiving_switch
			.select(Self::as_select())
			.into_boxed();
		q = match group {
			Some(g) => q.filter(dsl::server_group_id.eq(g)),
			None => q.filter(dsl::server_group_id.is_null()),
		};
		q = match machine {
			Some(m) => q.filter(dsl::machine_id.eq(m)),
			None => q.filter(dsl::machine_id.is_null()),
		};
		q.first(db).await.optional().map_err(AppError::from)
	}

	pub async fn list_all(db: &mut AsyncPgConnection) -> Result<Vec<Self>> {
		use crate::schema::wal_archiving_switch::dsl;
		dsl::wal_archiving_switch
			.order(dsl::id)
			.select(Self::as_select())
			.load(db)
			.await
			.map_err(AppError::from)
	}

	/// Set a layer. Refused for a machine with nothing able to archive (see
	/// [`machine_can_archive`]).
	// spec: BKO#wal-archiving
	pub async fn set(
		db: &mut AsyncPgConnection,
		layer: SwitchLayer,
		enabled: bool,
		by: Option<&str>,
	) -> Result<Self> {
		if let SwitchLayer::Machine(machine) = layer
			&& enabled
			&& !machine_can_archive(db, machine).await?
		{
			return Err(AppError::Conflict(
				"this machine reports no postgres cluster able to archive WAL".into(),
			));
		}
		use crate::schema::wal_archiving_switch::dsl;
		let (group, machine) = layer.columns();
		db.transaction::<_, AppError, _>(async |conn| {
			Self::clear(conn, layer).await?;
			diesel::insert_into(dsl::wal_archiving_switch)
				.values((
					dsl::server_group_id.eq(group),
					dsl::machine_id.eq(machine),
					dsl::enabled.eq(enabled),
					dsl::set_by.eq(by),
				))
				.returning(Self::as_returning())
				.get_result(conn)
				.await
				.map_err(AppError::from)
		})
		.await
	}

	/// Clear a layer, falling back to the next. Returns whether there was one.
	pub async fn clear(db: &mut AsyncPgConnection, layer: SwitchLayer) -> Result<bool> {
		use crate::schema::wal_archiving_switch::dsl;
		let n = match layer {
			SwitchLayer::Fleet => {
				diesel::delete(
					dsl::wal_archiving_switch
						.filter(dsl::server_group_id.is_null())
						.filter(dsl::machine_id.is_null()),
				)
				.execute(db)
				.await?
			}
			SwitchLayer::Group(g) => {
				diesel::delete(dsl::wal_archiving_switch.filter(dsl::server_group_id.eq(g)))
					.execute(db)
					.await?
			}
			SwitchLayer::Machine(m) => {
				diesel::delete(dsl::wal_archiving_switch.filter(dsl::machine_id.eq(m)))
					.execute(db)
					.await?
			}
		};
		Ok(n > 0)
	}

	/// The switch as it stands for a machine: its own setting, otherwise its
	/// group's, otherwise the fleet default, otherwise off.
	// spec: BKO#wal-archiving
	pub async fn resolve(
		db: &mut AsyncPgConnection,
		machine_id: Uuid,
		group_id: Option<Uuid>,
	) -> Result<EffectiveSwitch> {
		Ok(SwitchSettings::load(db, group_id.as_slice(), &[machine_id])
			.await?
			.resolve(machine_id, group_id))
	}
}

/// The switch's settings at the fleet layer and at some groups' and
/// machines' layers, read in one query, so a caller resolving the switch for
/// several machines asks for none of it again.
pub struct SwitchSettings(Vec<WalArchivingSwitch>);

impl SwitchSettings {
	pub async fn load(
		db: &mut AsyncPgConnection,
		groups: &[Uuid],
		machines: &[Uuid],
	) -> Result<Self> {
		use crate::schema::wal_archiving_switch::dsl;
		dsl::wal_archiving_switch
			.filter(
				dsl::server_group_id
					.is_null()
					.and(dsl::machine_id.is_null())
					.or(dsl::server_group_id.eq_any(groups))
					.or(dsl::machine_id.eq_any(machines)),
			)
			.select(WalArchivingSwitch::as_select())
			.load(db)
			.await
			.map(Self)
			.map_err(AppError::from)
	}

	/// The setting at a layer, when one was loaded and it has one.
	pub fn get(&self, layer: SwitchLayer) -> Option<&WalArchivingSwitch> {
		self.0.iter().find(|row| row.layer() == layer)
	}

	/// The switch as it stands for a machine whose own and group's layers
	/// were loaded: see [`WalArchivingSwitch::resolve`].
	pub fn resolve(&self, machine_id: Uuid, group_id: Option<Uuid>) -> EffectiveSwitch {
		[
			Some(SwitchLayer::Machine(machine_id)),
			group_id.map(SwitchLayer::Group),
			Some(SwitchLayer::Fleet),
		]
		.into_iter()
		.flatten()
		.find_map(|layer| {
			self.get(layer).map(|row| EffectiveSwitch {
				enabled: row.enabled,
				layer: Some(layer.kind()),
			})
		})
		.unwrap_or(EffectiveSwitch {
			enabled: false,
			layer: None,
		})
	}
}

/// Whether a machine currently reports any cluster able to archive.
pub async fn machine_can_archive(db: &mut AsyncPgConnection, machine_id: Uuid) -> Result<bool> {
	Ok(WalArchive::current_for_machine(db, machine_id)
		.await?
		.iter()
		.any(|a| a.state() != ArchiveState::NotReady))
}

// ---------------------------------------------------------------------------
// Archives
// ---------------------------------------------------------------------------

/// What the agent reported about one archivable cluster on a push.
// spec: BAK#archivable-clusters
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportedCluster {
	pub system_identifier: String,
	pub base_type: BackupType,
	pub major_version: i32,
	pub segment_size: Option<i64>,
	pub state: ArchiveState,
	pub not_ready_reason: Option<String>,
	pub timeline: Option<i64>,
	pub written_lsn: Option<String>,
	pub writing_segment: Option<String>,
	pub last_archived_segment: Option<String>,
	pub last_archived_at: Option<Timestamp>,
}

/// An archive's record.
// spec: BAK#archivable-clusters
#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Selectable, utoipa::ToSchema)]
#[diesel(table_name = crate::schema::wal_archives)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct WalArchive {
	/// Canopy's own identifier for the archive's record. In storage the
	/// archive is named by its machine and system identifier instead.
	pub id: Uuid,
	/// The group whose bucket holds the archive. A machine that moves to
	/// another group starts a new archive in that group's storage.
	pub group_id: Uuid,
	/// The machine whose cluster writes the archive, which names the
	/// archive's place in the bucket, `barman/<machine id>/`.
	pub machine_id: Uuid,
	/// The cluster's postgres system identifier, in decimal as postgres prints
	/// it. It names the cluster and its archive under the machine's prefix.
	pub system_identifier: String,
	/// The backup type whose runs are the cluster's base backups. Recovery
	/// from the archive starts only from one of them.
	#[schema(value_type = String)]
	pub base_type: BackupType,
	/// The cluster's postgres major version. A major upgrade creates a new
	/// cluster with a new system identifier, and so a new archive.
	pub major_version: i32,
	/// The cluster's WAL segment size in bytes, postgres's default of 16MiB
	/// where it reported none.
	pub segment_size: i64,
	/// The archiving state the cluster last reported: `not-ready`, `ready`,
	/// `waiting-restart` or `archiving`.
	#[schema(value_type = String)]
	pub state: String,
	/// Why the cluster cannot archive, as it last reported while `not-ready`.
	pub not_ready_reason: Option<String>,
	/// The cluster's timeline, as it last reported while archiving or waiting
	/// on a restart.
	pub timeline: Option<i64>,
	/// How far the cluster had written WAL when it last reported, as an LSN
	/// (`0/1A2B3C4D`).
	pub written_lsn: Option<String>,
	/// The WAL segment the cluster was writing when it last reported.
	pub writing_segment: Option<String>,
	/// The last WAL segment the cluster reported archiving. Set against
	/// `writing_segment`, it shows how far archiving is behind.
	pub last_archived_segment: Option<String>,
	/// When the cluster archived `last_archived_segment`, as it reported.
	#[diesel(deserialize_as = jiff_diesel::NullableTimestamp)]
	#[schema(value_type = Option<String>, format = DateTime)]
	pub last_archived_at: Option<Timestamp>,
	/// Whether the machine still reports the cluster in this group. An archive
	/// that is no longer current is kept while anything it holds is retained.
	pub current: bool,
	/// When a status push first reported the cluster in this group.
	#[diesel(deserialize_as = jiff_diesel::Timestamp)]
	#[schema(value_type = String, format = DateTime)]
	pub first_reported_at: Timestamp,
	/// When a status push last reported the cluster.
	#[diesel(deserialize_as = jiff_diesel::Timestamp)]
	#[schema(value_type = String, format = DateTime)]
	pub last_reported_at: Timestamp,
	/// When the cluster first reported its current state. A cluster on a
	/// switched-on machine held not ready or waiting on a restart for over a
	/// day is raised as pending from this.
	#[diesel(deserialize_as = jiff_diesel::Timestamp)]
	#[schema(value_type = String, format = DateTime)]
	pub state_since: Timestamp,
	/// Every timeline the cluster has reported while archiving or waiting on a
	/// restart. Reporting a new one while archiving makes the base backup type
	/// due at once.
	#[schema(value_type = Vec<i64>)]
	pub timelines_seen: Vec<Option<i64>>,
	/// The segment the cluster had last archived when it was last seen to have
	/// caught up, which `pending_since` is counted from: a report naming
	/// another one has archived something since, so the wait starts again.
	pub pending_from_segment: Option<String>,
	/// When the cluster was first seen holding a completed segment it had not
	/// archived, timed afresh whenever archiving moves on; null while it is
	/// caught up.
	#[diesel(deserialize_as = jiff_diesel::NullableTimestamp)]
	#[schema(value_type = Option<String>, format = DateTime)]
	pub pending_since: Option<Timestamp>,
	/// When the archive stalled, a completed segment having waited unarchived
	/// for more than twelve hours; null once the cluster reports every
	/// completed segment archived. While stalled the base backup type is due
	/// daily and the ordinary schedule applies.
	#[diesel(deserialize_as = jiff_diesel::NullableTimestamp)]
	#[schema(value_type = Option<String>, format = DateTime)]
	pub stalled_since: Option<Timestamp>,
	/// The latest moment the base backup type became due at once: the cluster
	/// started archiving, stalled, or reported a new timeline, or inspection
	/// found a gap no base backup follows. A base backup taken after it
	/// answers it.
	#[diesel(deserialize_as = jiff_diesel::NullableTimestamp)]
	#[schema(value_type = Option<String>, format = DateTime)]
	pub base_due_since: Option<Timestamp>,
	/// When Canopy last inspected the archive's storage; null until it first
	/// has. The size, newest segment and history timelines are as of then.
	#[diesel(deserialize_as = jiff_diesel::NullableTimestamp)]
	#[schema(value_type = Option<String>, format = DateTime)]
	pub inspected_at: Option<Timestamp>,
	/// The archive's size in bytes in storage, every object counted, as of
	/// the latest inspection.
	pub size_bytes: Option<i64>,
	/// The segment that landed in storage most recently, as of the latest
	/// inspection.
	pub newest_segment: Option<String>,
	/// When `newest_segment` landed in storage, which the archive's age is
	/// shown from.
	#[diesel(deserialize_as = jiff_diesel::NullableTimestamp)]
	#[schema(value_type = Option<String>, format = DateTime)]
	pub newest_landed_at: Option<Timestamp>,
	/// The timelines whose history files the archive holds, as of the latest
	/// inspection. Replay follows them across a promotion.
	#[schema(value_type = Vec<i64>)]
	pub history_timelines: Vec<Option<i64>>,
	/// When an inspection last found a base backup for the archive. Never
	/// cleared, so an archive whose base backups have all expired is told
	/// from one whose base backups were never read: only the first may be
	/// deleted whole.
	#[diesel(deserialize_as = jiff_diesel::NullableTimestamp)]
	#[schema(value_type = Option<String>, format = DateTime)]
	pub base_backup_seen_at: Option<Timestamp>,
}

/// The tracking fields a push moves forward: the state's age, the timelines
/// seen, the stall, and when the base backup type last became due at once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tracking {
	pub state_since: Option<Timestamp>,
	pub timelines_seen: BTreeSet<i64>,
	pub pending_from_segment: Option<String>,
	pub pending_since: Option<Timestamp>,
	pub stalled_since: Option<Timestamp>,
	pub base_due_since: Option<Timestamp>,
}

impl Tracking {
	fn of(archive: &WalArchive) -> Self {
		Self {
			state_since: Some(archive.state_since),
			timelines_seen: archive.timelines_seen.iter().flatten().copied().collect(),
			pending_from_segment: archive.pending_from_segment.clone(),
			pending_since: archive.pending_since,
			stalled_since: archive.stalled_since,
			base_due_since: archive.base_due_since,
		}
	}
}

/// Whether a cluster holds a completed segment it has not archived, by the
/// positions it reports: one is completed once the cluster writes past it, so
/// the segment being written is never counted, and a cluster that writes
/// nothing completes nothing.
fn holds_unarchived(rep: &ReportedCluster) -> Option<bool> {
	let writing: SegmentName = rep.writing_segment.as_deref()?.parse().ok()?;
	let size = segment_size(rep.segment_size);
	// Positions carry on across a timeline switch, so they compare across one.
	let writing_at = size.segment_number(writing)?;
	match rep
		.last_archived_segment
		.as_deref()
		.and_then(|s| s.parse::<SegmentName>().ok())
	{
		Some(archived) => Some(size.segment_number(archived)? + 1 < writing_at),
		// Nothing archived yet: anything before the segment being written was
		// completed and is waiting. A fresh cluster writes its first segment.
		None => Some(writing_at > 1),
	}
}

/// A cluster's WAL segment size from what it reported, postgres's default
/// where it reported none or one that is not a segment size.
pub fn segment_size(bytes: Option<i64>) -> SegmentSize {
	bytes
		.and_then(|b| u64::try_from(b).ok())
		.and_then(|b| SegmentSize::new(b).ok())
		.unwrap_or(SegmentSize::DEFAULT)
}

/// Move an archive's tracking forward by one report.
///
/// - The state's age restarts when the state changes.
/// - A completed segment left unarchived is timed from when it was first seen
///   so, and timed afresh whenever archiving moves on, so a busy server that is
///   always a segment behind is never on the same segment for long. Once one
///   has waited longer than [`STALL_AFTER`] the archive is stalled, until the
///   cluster reports every completed segment archived.
/// - The base backup type becomes due at once when the cluster starts
///   archiving, when it stalls, and when it reports a timeline it has not
///   reported before.
// spec: BKO#due-backups
// spec: BKJ#detection
pub fn advance(
	prev: Option<(&Tracking, ArchiveState)>,
	rep: &ReportedCluster,
	now: Timestamp,
) -> Tracking {
	let mut t = prev.map(|(t, _)| t.clone()).unwrap_or_default();
	let prev_state = prev.map(|(_, s)| s);
	if prev_state != Some(rep.state) || t.state_since.is_none() {
		t.state_since = Some(now);
	}

	let due = |t: &mut Tracking| {
		t.base_due_since = Some(t.base_due_since.map_or(now, |d| d.max(now)));
	};

	let archiving = rep.state == ArchiveState::Archiving;
	if archiving && prev_state != Some(ArchiveState::Archiving) {
		due(&mut t);
	}

	if matches!(
		rep.state,
		ArchiveState::Archiving | ArchiveState::WaitingRestart
	) && let Some(timeline) = rep.timeline
		&& t.timelines_seen.insert(timeline)
		&& archiving
		&& prev_state.is_some()
	{
		due(&mut t);
	}

	if !archiving {
		t.pending_from_segment = None;
		t.pending_since = None;
		t.stalled_since = None;
		return t;
	}

	match holds_unarchived(rep) {
		Some(false) => {
			t.pending_from_segment = None;
			t.pending_since = None;
			t.stalled_since = None;
		}
		Some(true) => {
			let marker = rep.last_archived_segment.clone().unwrap_or_default();
			if t.pending_from_segment.as_deref() != Some(marker.as_str())
				|| t.pending_since.is_none()
			{
				t.pending_from_segment = Some(marker);
				t.pending_since = Some(now);
			}
			if t.stalled_since.is_none()
				&& t.pending_since
					.is_some_and(|since| now.duration_since(since) > STALL_AFTER)
			{
				t.stalled_since = Some(now);
				due(&mut t);
			}
		}
		// The report carries no positions to judge by: the tracking stands.
		None => {}
	}
	t
}

impl WalArchive {
	pub fn state(&self) -> ArchiveState {
		self.state.parse().unwrap_or_default()
	}

	pub fn segment(&self, s: &Option<String>) -> Option<SegmentName> {
		s.as_deref().and_then(|s| s.parse().ok())
	}

	/// The cluster's WAL segment size.
	pub fn size(&self) -> SegmentSize {
		segment_size(Some(self.segment_size))
	}

	/// The key prefix the archive's cluster sits beneath in its group's
	/// bucket: `barman/<machine id>`.
	pub fn prefix(&self) -> String {
		format!("barman/{}", self.machine_id)
	}

	/// The archive's cluster as the barman library names it.
	pub fn server(&self) -> Option<barman::ServerName> {
		barman::ServerName::new(self.system_identifier.clone()).ok()
	}

	/// The key root of the archive in its group's bucket:
	/// `barman/<machine id>/<system identifier>/`.
	pub fn root(&self) -> Option<barman::ServerRoot> {
		Some(barman::ServerRoot::new(&self.prefix(), &self.server()?))
	}

	pub async fn get(db: &mut AsyncPgConnection, id: Uuid) -> Result<Option<Self>> {
		use crate::schema::wal_archives::dsl;
		dsl::wal_archives
			.find(id)
			.select(Self::as_select())
			.first(db)
			.await
			.optional()
			.map_err(AppError::from)
	}

	/// The archive a restore names, by machine and system identifier, within
	/// one group.
	pub async fn find(
		db: &mut AsyncPgConnection,
		group_id: Uuid,
		machine_id: Uuid,
		system_identifier: &str,
	) -> Result<Option<Self>> {
		use crate::schema::wal_archives::dsl;
		dsl::wal_archives
			.filter(dsl::group_id.eq(group_id))
			.filter(dsl::machine_id.eq(machine_id))
			.filter(dsl::system_identifier.eq(system_identifier))
			.select(Self::as_select())
			.first(db)
			.await
			.optional()
			.map_err(AppError::from)
	}

	pub async fn current_for_machine(
		db: &mut AsyncPgConnection,
		machine_id: Uuid,
	) -> Result<Vec<Self>> {
		use crate::schema::wal_archives::dsl;
		dsl::wal_archives
			.filter(dsl::machine_id.eq(machine_id))
			.filter(dsl::current)
			.order(dsl::system_identifier)
			.select(Self::as_select())
			.load(db)
			.await
			.map_err(AppError::from)
	}

	/// Every archive in a group's storage, current or not.
	pub async fn list_for_group(db: &mut AsyncPgConnection, group_id: Uuid) -> Result<Vec<Self>> {
		use crate::schema::wal_archives::dsl;
		dsl::wal_archives
			.filter(dsl::group_id.eq(group_id))
			.order((
				dsl::machine_id,
				dsl::current.desc(),
				dsl::last_reported_at.desc(),
			))
			.select(Self::as_select())
			.load(db)
			.await
			.map_err(AppError::from)
	}

	/// The base backup type of every archive ever reported, current or not, so
	/// a type whose archives have all stopped being reported still counts.
	pub async fn base_types(db: &mut AsyncPgConnection) -> Result<Vec<BackupType>> {
		use crate::schema::wal_archives::dsl;
		dsl::wal_archives
			.select(dsl::base_type)
			.distinct()
			.load(db)
			.await
			.map_err(AppError::from)
	}

	/// The groups holding a current archive that has gone `cutoff` or longer
	/// without inspection, in one query, so the inspection tick asks once for
	/// the fleet rather than once per group.
	// spec: BKJ#inspection
	pub async fn groups_with_inspection_due(
		db: &mut AsyncPgConnection,
		cutoff: Timestamp,
	) -> Result<HashSet<Uuid>> {
		use crate::schema::wal_archives::dsl;
		let groups: Vec<Uuid> = dsl::wal_archives
			.filter(dsl::current)
			.filter(
				dsl::inspected_at
					.is_null()
					.or(dsl::inspected_at.lt(jiff_diesel::Timestamp::from(cutoff))),
			)
			.select(dsl::group_id)
			.distinct()
			.load(db)
			.await
			.map_err(AppError::from)?;
		Ok(groups.into_iter().collect())
	}

	/// Record a push's whole list of archivable clusters for a machine in its
	/// group: each listed cluster's archive is brought up to date, every other
	/// archive of the machine stops being current, and the machine's schedule
	/// chains follow.
	///
	/// Returns the machine's current archives as written, which are exactly
	/// the listed clusters', ordered by system identifier as
	/// [`Self::current_for_machine`] orders them, so the rest of the push need
	/// not read them back.
	// spec: BAK#archivable-clusters
	pub async fn observe(
		db: &mut AsyncPgConnection,
		machine_id: Uuid,
		group_id: Uuid,
		clusters: &[ReportedCluster],
		now: Timestamp,
	) -> Result<Vec<Self>> {
		use crate::schema::wal_archives::dsl;
		db.transaction::<_, AppError, _>(async |conn| {
			let held: HashMap<(Uuid, String), WalArchive> = dsl::wal_archives
				.filter(dsl::machine_id.eq(machine_id))
				.select(WalArchive::as_select())
				.for_update()
				.load(conn)
				.await?
				.into_iter()
				.map(|a| ((a.group_id, a.system_identifier.clone()), a))
				.collect();

			let listed: BTreeSet<&str> = clusters
				.iter()
				.map(|c| c.system_identifier.as_str())
				.collect();
			let stale: Vec<Uuid> = held
				.values()
				.filter(|a| {
					a.current
						&& (a.group_id != group_id
							|| !listed.contains(a.system_identifier.as_str()))
				})
				.map(|a| a.id)
				.collect();
			if !stale.is_empty() {
				diesel::update(dsl::wal_archives.filter(dsl::id.eq_any(stale)))
					.set(dsl::current.eq(false))
					.execute(conn)
					.await?;
			}

			let mut current: BTreeMap<String, WalArchive> = BTreeMap::new();
			for rep in clusters {
				let prev = held.get(&(group_id, rep.system_identifier.clone()));
				let prev_tracking = prev.map(Tracking::of);
				let t = advance(
					prev.zip(prev_tracking.as_ref())
						.map(|(a, t)| (t, a.state())),
					rep,
					now,
				);
				let seen: Vec<Option<i64>> = t.timelines_seen.iter().copied().map(Some).collect();
				let segment_size = segment_size(rep.segment_size).bytes() as i64;
				let values = (
					dsl::base_type.eq(rep.base_type.as_str()),
					dsl::major_version.eq(rep.major_version),
					dsl::segment_size.eq(segment_size),
					dsl::state.eq(rep.state.to_string()),
					dsl::not_ready_reason.eq(rep.not_ready_reason.clone()),
					dsl::timeline.eq(rep.timeline),
					dsl::written_lsn.eq(rep.written_lsn.clone()),
					dsl::writing_segment.eq(rep.writing_segment.clone()),
					dsl::last_archived_segment.eq(rep.last_archived_segment.clone()),
					dsl::last_archived_at
						.eq(rep.last_archived_at.map(jiff_diesel::Timestamp::from)),
					dsl::current.eq(true),
					dsl::last_reported_at.eq(jiff_diesel::Timestamp::from(now)),
					dsl::state_since.eq(jiff_diesel::Timestamp::from(t.state_since.unwrap_or(now))),
					dsl::timelines_seen.eq(seen),
				);
				let tracking = (
					dsl::pending_from_segment.eq(t.pending_from_segment.clone()),
					dsl::pending_since.eq(t.pending_since.map(jiff_diesel::Timestamp::from)),
					dsl::stalled_since.eq(t.stalled_since.map(jiff_diesel::Timestamp::from)),
					dsl::base_due_since.eq(t.base_due_since.map(jiff_diesel::Timestamp::from)),
				);
				let written = match prev {
					Some(prev) => {
						diesel::update(dsl::wal_archives.find(prev.id))
							.set((values, tracking))
							.returning(WalArchive::as_returning())
							.get_result(conn)
							.await?
					}
					None => {
						diesel::insert_into(dsl::wal_archives)
							.values((
								dsl::group_id.eq(group_id),
								dsl::machine_id.eq(machine_id),
								dsl::system_identifier.eq(&rep.system_identifier),
								dsl::first_reported_at.eq(jiff_diesel::Timestamp::from(now)),
								values,
								tracking,
							))
							.returning(WalArchive::as_returning())
							.get_result(conn)
							.await?
					}
				};
				current.insert(written.system_identifier.clone(), written);
			}

			let current: Vec<WalArchive> = current.into_values().collect();
			MachineScheduleChain::refresh(conn, machine_id, &current, now).await?;
			Ok(current)
		})
		.await
	}

	/// A machine left its group: its archives there stop being current, and
	/// its schedule chains fall back to ordinary until it reports archiving in
	/// the new one.
	// spec: BAK#archivable-clusters
	pub async fn machine_moved(
		db: &mut AsyncPgConnection,
		machine_id: Uuid,
		new_group: Option<Uuid>,
	) -> Result<()> {
		use crate::schema::wal_archives::dsl;
		let mut q = diesel::update(dsl::wal_archives)
			.filter(dsl::machine_id.eq(machine_id))
			.filter(dsl::current)
			.into_boxed();
		if let Some(group) = new_group {
			q = q.filter(dsl::group_id.ne(group));
		}
		q.set(dsl::current.eq(false)).execute(db).await?;
		let current = Self::current_for_machine(db, machine_id).await?;
		MachineScheduleChain::refresh(db, machine_id, &current, Timestamp::now()).await
	}

	/// Mark the base backup type due at once from `at`, as inspection does on
	/// finding a gap no base backup follows.
	pub async fn mark_base_due(db: &mut AsyncPgConnection, id: Uuid, at: Timestamp) -> Result<()> {
		use crate::schema::wal_archives::dsl;
		diesel::update(
			dsl::wal_archives.find(id).filter(
				dsl::base_due_since
					.is_null()
					.or(dsl::base_due_since.lt(jiff_diesel::Timestamp::from(at))),
			),
		)
		.set(dsl::base_due_since.eq(jiff_diesel::Timestamp::from(at)))
		.execute(db)
		.await?;
		Ok(())
	}

	/// Delete an archive's record, with its inventory.
	pub async fn delete(db: &mut AsyncPgConnection, id: Uuid) -> Result<()> {
		use crate::schema::wal_archives::dsl;
		diesel::delete(dsl::wal_archives.find(id))
			.execute(db)
			.await?;
		Ok(())
	}
}

/// What decides which of a machine's clusters Canopy names to archive, besides
/// the archives themselves: whether the switch is on for the machine, and
/// which backup types it takes part in. Read once, so a caller that weighs
/// several archives, or answers more than one question about the machine,
/// asks for none of it again.
#[derive(Debug, Clone)]
pub struct Naming {
	pub group_id: Uuid,
	pub switch_on: bool,
	pub enabled_types: HashSet<BackupType>,
}

impl Naming {
	/// The naming for a machine in its group, or none while the group's backup
	/// configuration is not ready: there is nowhere to archive to, so nothing
	/// is named, and an operator view is told the same as the device is.
	pub async fn load(
		db: &mut AsyncPgConnection,
		machine_id: Uuid,
		group_id: Uuid,
	) -> Result<Option<Self>> {
		if !storage_ready(db, group_id).await? {
			return Ok(None);
		}
		Ok(Some(Self {
			group_id,
			switch_on: WalArchivingSwitch::resolve(db, machine_id, Some(group_id))
				.await?
				.enabled,
			enabled_types: crate::backups::MachineBackupCapability::enabled_types_for_machine(
				db, machine_id,
			)
			.await?,
		}))
	}

	/// Whether Canopy names the archive's cluster: the switch is on, the
	/// archive is current in this group, its base backup type is an enabled
	/// capability of the machine, and it last reported itself ready, waiting
	/// on a restart, or archiving.
	// spec: BAK#enabling-archiving
	pub fn names(&self, archive: &WalArchive) -> bool {
		self.switch_on
			&& archive.current
			&& archive.group_id == self.group_id
			&& archive.state() != ArchiveState::NotReady
			&& self.enabled_types.contains(&archive.base_type)
	}
}

/// Whether a group's backup configuration is ready, which archiving and
/// backing up both need.
pub async fn storage_ready(db: &mut AsyncPgConnection, group_id: Uuid) -> Result<bool> {
	Ok(matches!(
		crate::backups::ServerGroupBackupConfig::get(db, group_id).await?,
		Some(cfg) if cfg.status == commons_types::backup::BackupConfigStatus::Ready
	))
}

/// The clusters Canopy names to archive on a machine (see [`Naming::names`]).
// spec: BAK#enabling-archiving
pub async fn named_clusters(
	db: &mut AsyncPgConnection,
	machine_id: Uuid,
	group_id: Uuid,
) -> Result<Vec<WalArchive>> {
	let Some(naming) = Naming::load(db, machine_id, group_id).await? else {
		return Ok(Vec::new());
	};
	if !naming.switch_on {
		return Ok(Vec::new());
	}
	Ok(WalArchive::current_for_machine(db, machine_id)
		.await?
		.into_iter()
		.filter(|a| naming.names(a))
		.collect())
}

// ---------------------------------------------------------------------------
// Inventory
// ---------------------------------------------------------------------------

/// A contiguous run of segments an archive holds on one timeline.
// spec: BKJ#inspection
#[derive(
	Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Queryable, Selectable, utoipa::ToSchema,
)]
#[diesel(table_name = crate::schema::wal_archive_spans)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct WalArchiveSpan {
	pub archive_id: Uuid,
	pub timeline: i64,
	pub first_segment: String,
	pub last_segment: String,
	#[diesel(deserialize_as = jiff_diesel::Timestamp)]
	#[schema(value_type = String, format = DateTime)]
	pub first_landed_at: Timestamp,
	#[diesel(deserialize_as = jiff_diesel::Timestamp)]
	#[schema(value_type = String, format = DateTime)]
	pub last_landed_at: Timestamp,
}

/// What an inspection of an archive's storage found.
#[derive(Debug, Clone, Default)]
pub struct Inventory {
	pub spans: Vec<WalArchiveSpan>,
	pub history_timelines: Vec<i64>,
	pub size_bytes: i64,
	pub newest_segment: Option<String>,
	pub newest_landed_at: Option<Timestamp>,
	pub analysis: Analysis,
}

impl WalArchiveSpan {
	pub async fn for_archive(db: &mut AsyncPgConnection, archive_id: Uuid) -> Result<Vec<Self>> {
		use crate::schema::wal_archive_spans::dsl;
		dsl::wal_archive_spans
			.filter(dsl::archive_id.eq(archive_id))
			.order((dsl::timeline, dsl::first_segment))
			.select(Self::as_select())
			.load(db)
			.await
			.map_err(AppError::from)
	}

	pub async fn for_archives(
		db: &mut AsyncPgConnection,
		archive_ids: &[Uuid],
	) -> Result<HashMap<Uuid, Vec<Self>>> {
		use crate::schema::wal_archive_spans::dsl;
		let rows: Vec<Self> = dsl::wal_archive_spans
			.filter(dsl::archive_id.eq_any(archive_ids))
			.order((dsl::archive_id, dsl::timeline, dsl::first_segment))
			.select(Self::as_select())
			.load(db)
			.await?;
		let mut out: HashMap<Uuid, Vec<Self>> = HashMap::new();
		for row in rows {
			out.entry(row.archive_id).or_default().push(row);
		}
		Ok(out)
	}

	/// Replace an archive's inventory with what an inspection found.
	// spec: BKJ#inspection
	pub async fn record(
		db: &mut AsyncPgConnection,
		archive_id: Uuid,
		inventory: &Inventory,
		at: Timestamp,
	) -> Result<()> {
		use crate::schema::{wal_archive_spans::dsl as sp, wal_archives::dsl as wa};
		db.transaction::<_, AppError, _>(async |conn| {
			diesel::delete(sp::wal_archive_spans.filter(sp::archive_id.eq(archive_id)))
				.execute(conn)
				.await?;
			let rows: Vec<_> = inventory
				.spans
				.iter()
				.map(|s| {
					(
						sp::archive_id.eq(archive_id),
						sp::timeline.eq(s.timeline),
						sp::first_segment.eq(&s.first_segment),
						sp::last_segment.eq(&s.last_segment),
						sp::first_landed_at.eq(jiff_diesel::Timestamp::from(s.first_landed_at)),
						sp::last_landed_at.eq(jiff_diesel::Timestamp::from(s.last_landed_at)),
					)
				})
				.collect();
			for chunk in rows.chunks(1000) {
				diesel::insert_into(sp::wal_archive_spans)
					.values(chunk)
					.execute(conn)
					.await?;
			}
			let history: Vec<Option<i64>> = inventory
				.history_timelines
				.iter()
				.copied()
				.map(Some)
				.collect();
			diesel::update(wa::wal_archives.find(archive_id))
				.set((
					wa::inspected_at.eq(jiff_diesel::Timestamp::from(at)),
					wa::size_bytes.eq(inventory.size_bytes),
					wa::newest_segment.eq(&inventory.newest_segment),
					wa::newest_landed_at
						.eq(inventory.newest_landed_at.map(jiff_diesel::Timestamp::from)),
					wa::history_timelines.eq(history),
					wa::analysis.eq(serde_json::to_value(&inventory.analysis)
						.map_err(|e| AppError::Custom(e.to_string()))?),
				))
				.execute(conn)
				.await?;
			if !inventory.analysis.base_backups.is_empty() {
				diesel::update(wa::wal_archives.find(archive_id))
					.set(wa::base_backup_seen_at.eq(jiff_diesel::Timestamp::from(at)))
					.execute(conn)
					.await?;
			}
			Ok(())
		})
		.await
	}
}

// ---------------------------------------------------------------------------
// Analysis
// ---------------------------------------------------------------------------

/// A run of segments replay needs that the archive does not hold, on the
/// timeline replay reads them from, and the stretch of time between when the
/// segments either side of it landed.
// spec: BKJ#inspection
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Gap {
	/// The timeline replay reads the missing segments from.
	pub timeline: i64,
	/// The first segment missing.
	pub first_missing: String,
	/// The last segment missing.
	pub last_missing: String,
	/// How many segments are missing.
	pub count: u64,
	/// When the segment held just before the gap landed; the same as `to`
	/// where the archive holds none before it.
	#[schema(value_type = String, format = DateTime)]
	pub from: Timestamp,
	/// When the segment held just after the gap landed; the same as `from`
	/// where the archive holds none after it.
	#[schema(value_type = String, format = DateTime)]
	pub to: Timestamp,
}

/// A stretch of time an archive can recover to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RecoverableRange {
	/// The earliest point in the range: the snapshot moment of the oldest
	/// base backup in it.
	#[schema(value_type = String, format = DateTime)]
	pub from: Timestamp,
	/// The latest point in the range: when the last segment replay reaches
	/// without a break landed.
	#[schema(value_type = String, format = DateTime)]
	pub to: Timestamp,
}

/// What an archive's listing and its base backups add up to.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Analysis {
	/// Every gap replay from the oldest segment held meets, in replay order.
	pub gaps: Vec<Gap>,
	/// The points the archive can recover to, merged, oldest first.
	pub ranges: Vec<RecoverableRange>,
	/// The snapshot moments of the archive's base backups, oldest first.
	#[schema(value_type = Vec<String>)]
	pub base_backups: Vec<Timestamp>,
	/// The newest gap, while no base backup replays past it to the archive's
	/// end.
	pub uncovered_gap: Option<Gap>,
	/// The number of the segment holding where replay from the oldest retained
	/// base backup starts, in segments of the archive's size. None where the
	/// archive has no retained base backup.
	#[serde(default)]
	pub oldest_replay_segment: Option<u64>,
}

/// One of an archive's base backups: its snapshot moment and where replay
/// from it starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BaseBackup {
	pub moment: Timestamp,
	pub start: Start,
	pub size: SegmentSize,
	/// The run that produced the snapshot, where a run of the group reported
	/// it. The run's [base key](super::wal_keys) is what its base archive is
	/// encrypted to.
	pub run_id: Option<Uuid>,
}

/// Where replay from a base backup starts, as its snapshot's tags give it.
// spec: BAK#base-backups
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayStart {
	pub system_identifier: String,
	pub timeline: u32,
	pub position: WalPosition,
	pub size: SegmentSize,
}

impl ReplayStart {
	/// Read the four tags, by name; `None` when any is missing or does not
	/// read.
	pub fn from_tags<'a>(tag: impl Fn(&str) -> Option<&'a str>) -> Option<Self> {
		let system_identifier = tag("pg-system-identifier")?;
		if system_identifier.is_empty() || !system_identifier.bytes().all(|b| b.is_ascii_digit()) {
			return None;
		}
		let timeline: u32 = tag("pg-timeline")?.parse().ok()?;
		Timeline::new(timeline)?;
		Some(Self {
			system_identifier: system_identifier.to_string(),
			timeline,
			position: tag("pg-wal-start")?.parse().ok()?,
			size: SegmentSize::new(tag("pg-wal-segment-size")?.parse().ok()?).ok()?,
		})
	}
}

/// Follow replay from `start`: to the archive's latest timeline, or, for a
/// start off the path to it, to the end of the start's own timeline.
fn follow(
	listing: &[ArchivedObject],
	start: Start,
	target: Timeline,
	history: Option<&TimelineHistory>,
	size: SegmentSize,
) -> Option<Reachability> {
	let history = history.filter(|h| h.timeline() == target);
	reachability(listing, start, target, history, size)
		.or_else(|_| reachability(listing, start, start.timeline, None, size))
		.ok()
}

/// Work out an archive's gaps, recoverable ranges and uncovered gap from its
/// listing, the latest timeline's history (where the archive is past its
/// first timeline), and its base backups.
// spec: BKJ#inspection
pub fn analyse(
	listing: &[ArchivedObject],
	history: Option<&TimelineHistory>,
	bases: &[BaseBackup],
	size: SegmentSize,
) -> Analysis {
	Analysis {
		oldest_replay_segment: bases
			.iter()
			.map(|b| b.size.segment_number_at(b.start.position))
			.min(),
		..analyse_listing(listing, history, bases, size)
	}
}

fn analyse_listing(
	listing: &[ArchivedObject],
	history: Option<&TimelineHistory>,
	bases: &[BaseBackup],
	size: SegmentSize,
) -> Analysis {
	let mut held: Vec<(u64, SegmentName, Timestamp)> = listing
		.iter()
		.filter_map(|o| match o.classified {
			Classified::Wal {
				file: WalFile::Segment(segment),
			} => Some((size.segment_number(segment)?, segment, o.uploaded)),
			_ => None,
		})
		.collect();
	held.sort_by_key(|(n, s, _)| (*n, s.timeline));
	let Some(target) = latest_timeline(listing.iter().map(|o| &o.classified)) else {
		return Analysis::default();
	};

	// The archive's own gaps, by replay from the oldest segment it holds that
	// lies on the path to the latest timeline.
	let start_of = |segment: SegmentName, n: u64| Start {
		timeline: segment.timeline,
		position: WalPosition(n * size.bytes()),
	};
	let history_for_target = history.filter(|h| h.timeline() == target);
	// One attempt per timeline, from the oldest segment held on it. A timeline
	// off the path to the latest one is off it for every segment on it, so
	// trying each segment in turn would walk the whole listing once per
	// segment for an archive whose latest timeline has no history file.
	let mut tried = HashSet::new();
	let archive = held
		.iter()
		.filter(|(_, segment, _)| tried.insert(segment.timeline))
		.find_map(|(n, segment, _)| {
			reachability(
				listing,
				start_of(*segment, *n),
				target,
				history_for_target,
				size,
			)
			.ok()
		})
		.or_else(|| {
			let (n, segment, _) = <[_]>::first(&held)?;
			follow(listing, start_of(*segment, *n), target, history, size)
		});
	let Some(archive) = archive else {
		return Analysis::default();
	};

	// `held` is sorted by segment number, so each gap's neighbours are found
	// by bisection rather than a walk of the listing per gap.
	let landed_before = |n: u64| {
		let i = held.partition_point(|(m, _, _)| *m < n);
		i.checked_sub(1).map(|i| held[i].2)
	};
	let landed_after = |n: u64| {
		let i = held.partition_point(|(m, _, _)| *m <= n);
		held.get(i).map(|(_, _, t)| *t)
	};
	let gaps: Vec<Gap> = archive
		.gaps
		.iter()
		.filter_map(|g| {
			let first = size.segment_number(g.first)?;
			let last = size.segment_number(g.last)?;
			let to = landed_after(last);
			let from = landed_before(first).or(to)?;
			Some(Gap {
				timeline: i64::from(g.timeline.get()),
				first_missing: g.first.to_string(),
				last_missing: g.last.to_string(),
				count: g.count,
				from,
				to: to.unwrap_or(from),
			})
		})
		.collect();

	// The archive's end: its newest segment on the latest timeline.
	let end = held
		.iter()
		.filter(|(_, s, _)| s.timeline == target)
		.map(|(n, _, _)| *n)
		.max();

	let mut bases: Vec<&BaseBackup> = bases.iter().collect();
	bases.sort_by_key(|b| b.moment);
	let mut ranges: Vec<RecoverableRange> = Vec::new();
	let mut covered = false;
	for base in &bases {
		let Some(reach) = follow(listing, base.start, target, history, base.size) else {
			continue;
		};
		if let Some(last) = reach.last {
			if last.uploaded >= base.moment {
				ranges.push(RecoverableRange {
					from: base.moment,
					to: last.uploaded,
				});
			}
			// Replay that stopped on another timeline covers nothing of the
			// latest one, however far its segment numbers run: a timeline an
			// orphaned restore left behind numbers past the latest timeline's
			// end without ever reaching it.
			covered |= reach.gaps.is_empty()
				&& last.segment.timeline == target
				&& end.is_some_and(|end| {
					base.size
						.segment_number(last.segment)
						.is_some_and(|n| n >= end)
				});
		}
	}
	ranges.sort_by_key(|r| r.from);
	let mut merged: Vec<RecoverableRange> = Vec::new();
	for range in ranges {
		match merged.last_mut() {
			Some(last) if range.from <= last.to => last.to = last.to.max(range.to),
			_ => merged.push(range),
		}
	}

	let uncovered_gap = if covered { None } else { gaps.last().cloned() };
	Analysis {
		gaps,
		ranges: merged,
		base_backups: bases.iter().map(|b| b.moment).collect(),
		uncovered_gap,
		oldest_replay_segment: None,
	}
}

#[derive(QueryableByName)]
struct BaseRow {
	#[diesel(sql_type = diesel::sql_types::Uuid)]
	archive_id: Uuid,
	#[diesel(sql_type = diesel::sql_types::Timestamptz)]
	#[diesel(deserialize_as = jiff_diesel::Timestamp)]
	moment: Timestamp,
	#[diesel(sql_type = diesel::sql_types::BigInt)]
	wal_timeline: i64,
	#[diesel(sql_type = diesel::sql_types::Text)]
	wal_start: String,
	#[diesel(sql_type = diesel::sql_types::BigInt)]
	wal_segment_size: i64,
	#[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
	run_id: Option<Uuid>,
}

impl BaseRow {
	fn base(&self) -> Option<BaseBackup> {
		Some(BaseBackup {
			moment: self.moment,
			start: Start {
				timeline: Timeline::new(u32::try_from(self.wal_timeline).ok()?)?,
				position: self.wal_start.parse().ok()?,
			},
			size: SegmentSize::new(u64::try_from(self.wal_segment_size).ok()?).ok()?,
			run_id: self.run_id,
		})
	}
}

/// The base backups of each of a group's archives, by archive, in one query
/// for the group: by the group's latest repository inventory, the retained
/// snapshots of the archive's base backup type from its own machine whose tags
/// name its own cluster, and where replay from them starts, oldest first. A
/// snapshot's moment is the one the run that made it reported, or the
/// snapshot's own time where none did. An archive with none is absent.
// spec: BKJ#inspection
pub async fn base_backups(
	db: &mut AsyncPgConnection,
	group_id: Uuid,
) -> Result<HashMap<Uuid, Vec<BaseBackup>>> {
	use diesel::sql_types::Uuid as SqlUuid;
	let rows: Vec<BaseRow> = diesel::sql_query(
		"SELECT a.id AS archive_id,
		        COALESCE(r.snapshot_taken_at, o.snapshot_at) AS moment,
		        o.wal_timeline, o.wal_start, o.wal_segment_size, r.id AS run_id
		 FROM wal_archives a
		 JOIN backup_repo_observed_snapshots o
		   ON o.group_id = a.group_id AND o.system_identifier = a.system_identifier
		 JOIN backup_repo_snapshots s
		   ON s.group_id = o.group_id AND s.source = o.source
		  AND s.machine_id = a.machine_id AND s.type = a.base_type
		 LEFT JOIN LATERAL (
		   SELECT id, snapshot_taken_at FROM backup_runs r
		   WHERE r.group_id = o.group_id AND r.snapshot_id = o.snapshot_id
		   ORDER BY reported_at LIMIT 1
		 ) r ON true
		 WHERE a.group_id = $1
		   AND o.wal_timeline IS NOT NULL AND o.wal_start IS NOT NULL
		   AND o.wal_segment_size IS NOT NULL
		   AND COALESCE(r.snapshot_taken_at, o.snapshot_at) IS NOT NULL
		 ORDER BY a.id, moment",
	)
	.bind::<SqlUuid, _>(group_id)
	.load(db)
	.await?;
	let mut out: HashMap<Uuid, Vec<BaseBackup>> = HashMap::new();
	for r in rows {
		if let Some(base) = r.base() {
			out.entry(r.archive_id).or_default().push(base);
		}
	}
	Ok(out)
}

/// An archive with what its latest inspection made of it, as the operator's
/// views and the detections read it.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ArchiveView {
	/// The archive's record, as its cluster reports it and inspection
	/// updates it.
	pub archive: WalArchive,
	/// The gaps, recoverable ranges and base backups the latest inspection
	/// found; empty for an archive never inspected.
	pub analysis: Analysis,
}

impl ArchiveView {
	/// Every archive of some machines, current or not, with its analysis, by
	/// machine and then newest report first; an archive never inspected has an
	/// empty analysis.
	pub async fn list_for_machines(
		db: &mut AsyncPgConnection,
		machines: &[Uuid],
	) -> Result<Vec<Self>> {
		use crate::schema::wal_archives::dsl;
		let rows: Vec<(WalArchive, Option<serde_json::Value>)> = dsl::wal_archives
			.filter(dsl::machine_id.eq_any(machines))
			.order((
				dsl::machine_id,
				dsl::current.desc(),
				dsl::last_reported_at.desc(),
			))
			.select((WalArchive::as_select(), dsl::analysis))
			.load(db)
			.await?;
		Ok(rows
			.into_iter()
			.map(|(archive, analysis)| Self::with_stored(archive, analysis))
			.collect())
	}

	/// An analysis stored in a shape this build cannot read counts as none,
	/// as one never stored does, until the next inspection rewrites it.
	fn with_stored(archive: WalArchive, analysis: Option<serde_json::Value>) -> Self {
		let analysis = analysis
			.and_then(|v| serde_json::from_value(v).ok())
			.unwrap_or_default();
		Self { archive, analysis }
	}
}

// ---------------------------------------------------------------------------
// The schedule chain
// ---------------------------------------------------------------------------

/// Which schedule chain a machine follows for a type, and since when. A
/// machine and type with no row follow the ordinary chain, and always have.
// spec: BKO#while-wal-is-archived
#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Selectable)]
#[diesel(table_name = crate::schema::machine_schedule_chain)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct MachineScheduleChain {
	pub machine_id: Uuid,
	#[diesel(column_name = type_)]
	#[serde(rename = "type")]
	pub r#type: BackupType,
	pub chain: String,
	#[diesel(deserialize_as = jiff_diesel::Timestamp)]
	pub since: Timestamp,
}

/// The chain a machine's archives put a base backup type on: the archiving
/// chain while every current archive with that base type is archiving and not
/// stalled, so a machine with two clusters on one base type takes the more
/// frequent ordinary schedule while either lags.
// spec: BKO#while-wal-is-archived
pub fn chain_for(archives: &[WalArchive], r#type: &BackupType) -> ScheduleChain {
	let mut of_type = archives
		.iter()
		.filter(|a| a.current && &a.base_type == r#type)
		.peekable();
	if of_type.peek().is_none() {
		return ScheduleChain::Ordinary;
	}
	if of_type.all(|a| a.state() == ArchiveState::Archiving && a.stalled_since.is_none()) {
		ScheduleChain::Archiving
	} else {
		ScheduleChain::Ordinary
	}
}

impl MachineScheduleChain {
	pub fn chain(&self) -> ScheduleChain {
		self.chain.parse().unwrap_or_default()
	}

	pub async fn list(db: &mut AsyncPgConnection, machines: Option<&[Uuid]>) -> Result<Vec<Self>> {
		use crate::schema::machine_schedule_chain::dsl;
		let mut q = dsl::machine_schedule_chain
			.select(Self::as_select())
			.into_boxed();
		if let Some(machines) = machines {
			q = q.filter(dsl::machine_id.eq_any(machines.to_vec()));
		}
		q.load(db).await.map_err(AppError::from)
	}

	/// Bring a machine's chains into line with its current archives, as the
	/// caller read or wrote them, stamping a move between chains with `now`.
	pub async fn refresh(
		db: &mut AsyncPgConnection,
		machine_id: Uuid,
		archives: &[WalArchive],
		now: Timestamp,
	) -> Result<()> {
		use crate::schema::machine_schedule_chain::dsl;
		let held = Self::list(db, Some(&[machine_id])).await?;
		let mut types: HashSet<BackupType> = archives.iter().map(|a| a.base_type.clone()).collect();
		types.extend(held.iter().map(|h| h.r#type.clone()));
		for ty in types {
			let want = chain_for(archives, &ty);
			let had = held
				.iter()
				.find(|h| h.r#type == ty)
				.map(Self::chain)
				.unwrap_or_default();
			if want == had {
				continue;
			}
			diesel::insert_into(dsl::machine_schedule_chain)
				.values((
					dsl::machine_id.eq(machine_id),
					dsl::type_.eq(ty.as_str()),
					dsl::chain.eq(want.to_string()),
					dsl::since.eq(jiff_diesel::Timestamp::from(now)),
				))
				.on_conflict((dsl::machine_id, dsl::type_))
				.do_update()
				.set((
					dsl::chain.eq(want.to_string()),
					dsl::since.eq(jiff_diesel::Timestamp::from(now)),
				))
				.execute(db)
				.await?;
		}
		Ok(())
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn ts(s: &str) -> Timestamp {
		s.parse().unwrap()
	}

	fn rep(state: ArchiveState, writing: &str, archived: Option<&str>) -> ReportedCluster {
		ReportedCluster {
			system_identifier: "7000000000000000001".into(),
			base_type: BackupType::from("postgres"),
			major_version: 16,
			segment_size: None,
			state,
			not_ready_reason: None,
			timeline: Some(1),
			written_lsn: None,
			writing_segment: Some(writing.into()),
			last_archived_segment: archived.map(Into::into),
			last_archived_at: None,
		}
	}

	const S3: &str = "000000010000000000000003";
	const S4: &str = "000000010000000000000004";
	const S5: &str = "000000010000000000000005";
	const S6: &str = "000000010000000000000006";

	#[test]
	fn starting_to_archive_makes_the_base_backup_due() {
		let now = ts("2026-12-01T00:00:00Z");
		let t = advance(None, &rep(ArchiveState::Archiving, S4, Some(S3)), now);
		assert_eq!(t.base_due_since, Some(now));
		assert_eq!(t.pending_since, None);
	}

	#[test]
	fn the_segment_being_written_is_not_unarchived() {
		let now = ts("2026-12-01T00:00:00Z");
		let t = advance(None, &rep(ArchiveState::Archiving, S4, Some(S3)), now);
		let later = now + SignedDuration::from_hours(13);
		let t = advance(
			Some((&t, ArchiveState::Archiving)),
			&rep(ArchiveState::Archiving, S4, Some(S3)),
			later,
		);
		assert_eq!(t.stalled_since, None);
	}

	#[test]
	fn a_completed_segment_unarchived_past_twelve_hours_stalls() {
		let start = ts("2026-12-01T00:00:00Z");
		let t = advance(None, &rep(ArchiveState::Archiving, S5, Some(S3)), start);
		assert_eq!(t.pending_since, Some(start));
		let t = advance(
			Some((&t, ArchiveState::Archiving)),
			&rep(ArchiveState::Archiving, S6, Some(S3)),
			start + SignedDuration::from_hours(11),
		);
		assert_eq!(t.stalled_since, None);
		let at = start + SignedDuration::from_hours(13);
		let t = advance(
			Some((&t, ArchiveState::Archiving)),
			&rep(ArchiveState::Archiving, S6, Some(S3)),
			at,
		);
		assert_eq!(t.stalled_since, Some(at));
		assert_eq!(t.base_due_since, Some(at));
	}

	#[test]
	fn a_busy_server_one_segment_behind_never_stalls() {
		let seg = |n: u32| format!("0000000100000000{n:08X}");
		let mut now = ts("2026-12-01T00:00:00Z");
		let mut t = advance(
			None,
			&rep(ArchiveState::Archiving, &seg(2), Some(&seg(0))),
			now,
		);
		// Always one completed segment waiting, but a different one each time.
		for n in 1..30 {
			now += SignedDuration::from_hours(2);
			t = advance(
				Some((&t, ArchiveState::Archiving)),
				&rep(ArchiveState::Archiving, &seg(n + 2), Some(&seg(n))),
				now,
			);
			assert_eq!(t.stalled_since, None);
		}
	}

	#[test]
	fn a_stall_ends_once_everything_completed_is_archived() {
		let start = ts("2026-12-01T00:00:00Z");
		let t = advance(None, &rep(ArchiveState::Archiving, S5, Some(S3)), start);
		let t = advance(
			Some((&t, ArchiveState::Archiving)),
			&rep(ArchiveState::Archiving, S6, Some(S3)),
			start + SignedDuration::from_hours(13),
		);
		assert!(t.stalled_since.is_some());
		let t = advance(
			Some((&t, ArchiveState::Archiving)),
			&rep(ArchiveState::Archiving, S6, Some(S4)),
			start + SignedDuration::from_hours(14),
		);
		assert!(t.stalled_since.is_some(), "still behind");
		let t = advance(
			Some((&t, ArchiveState::Archiving)),
			&rep(ArchiveState::Archiving, S6, Some(S5)),
			start + SignedDuration::from_hours(15),
		);
		assert_eq!(t.stalled_since, None);
	}

	#[test]
	fn a_new_timeline_makes_the_base_backup_due() {
		let start = ts("2026-12-01T00:00:00Z");
		let t = advance(None, &rep(ArchiveState::Archiving, S4, Some(S3)), start);
		let later = start + SignedDuration::from_hours(1);
		let mut r = rep(
			ArchiveState::Archiving,
			"000000020000000000000005",
			Some(S4),
		);
		r.timeline = Some(2);
		let t = advance(Some((&t, ArchiveState::Archiving)), &r, later);
		assert_eq!(t.base_due_since, Some(later));
	}

	#[test]
	fn a_cluster_not_archiving_carries_no_stall() {
		let start = ts("2026-12-01T00:00:00Z");
		let t = advance(None, &rep(ArchiveState::Archiving, S5, Some(S3)), start);
		let t = advance(
			Some((&t, ArchiveState::Archiving)),
			&rep(ArchiveState::Ready, S6, Some(S3)),
			start + SignedDuration::from_hours(13),
		);
		assert_eq!(t.pending_since, None);
		assert_eq!(t.stalled_since, None);
	}

	/// An hour into the day, as an upload time.
	fn hour(h: u32) -> Timestamp {
		ts("2026-12-01T00:00:00Z") + SignedDuration::from_mins(i64::from(h) * 60)
	}

	fn root() -> barman::ServerRoot {
		barman::ServerRoot::new("barman/m", &barman::ServerName::new("7001").unwrap())
	}

	fn name(tl: u32, n: u32) -> String {
		format!("{tl:08X}00000000{n:08X}")
	}

	/// An object in the archive under `wals/`, uploaded at `at`.
	fn obj(file: &str, at: Timestamp) -> ArchivedObject {
		let file = format!("{file}{}", barman::SUFFIX);
		let key = if file.contains(".history") {
			format!("{}wals/{file}", root())
		} else {
			format!("{}wals/{}/{file}", root(), &file[..16])
		};
		ArchivedObject {
			classified: barman::classify(&root(), &key),
			key,
			size: 1,
			uploaded: at,
		}
	}

	/// An object under `wals/` that is not in the archive's object format.
	fn foreign(file: &str, at: Timestamp) -> ArchivedObject {
		let key = format!("{}wals/{}/{file}", root(), &file[..16]);
		ArchivedObject {
			classified: barman::classify(&root(), &key),
			key,
			size: 1,
			uploaded: at,
		}
	}

	/// Full segments `first..=last` on a timeline, each uploaded at its own
	/// hour.
	fn run(tl: u32, first: u32, last: u32) -> Vec<ArchivedObject> {
		(first..=last).map(|n| obj(&name(tl, n), hour(n))).collect()
	}

	fn base(tl: u32, n: u32, moment: Timestamp) -> BaseBackup {
		BaseBackup {
			moment,
			start: Start {
				timeline: Timeline::new(tl).unwrap(),
				position: WalPosition(u64::from(n) * SegmentSize::DEFAULT.bytes() + 40),
			},
			size: SegmentSize::DEFAULT,
			run_id: None,
		}
	}

	/// Timeline 2's history, branching from timeline 1 at the start of segment
	/// `n`.
	fn history_2(n: u32) -> TimelineHistory {
		let at = WalPosition(u64::from(n) * SegmentSize::DEFAULT.bytes());
		TimelineHistory::parse(
			Timeline::new(2).unwrap(),
			&format!("1\t{at}\tno recovery target specified\n"),
		)
		.unwrap()
	}

	fn analysed(
		listing: &[ArchivedObject],
		history: Option<&TimelineHistory>,
		bases: &[BaseBackup],
	) -> Analysis {
		analyse(listing, history, bases, SegmentSize::DEFAULT)
	}

	// spec: BKJ#inspection
	#[test]
	fn a_base_backup_recovers_to_the_first_gap_after_it() {
		let listing = [run(1, 1, 10), run(1, 15, 20)].concat();
		let a = analysed(&listing, None, &[base(1, 2, hour(2))]);
		assert_eq!(a.gaps.len(), 1);
		let gap = &a.gaps[0];
		assert_eq!(
			(gap.first_missing.as_str(), gap.count),
			(name(1, 11).as_str(), 4)
		);
		assert_eq!((gap.from, gap.to), (hour(10), hour(15)));
		assert_eq!(
			a.ranges,
			vec![RecoverableRange {
				from: hour(2),
				to: hour(10),
			}]
		);
		assert_eq!(a.uncovered_gap.as_ref(), Some(gap));
	}

	// spec: BKJ#inspection
	#[test]
	fn a_base_backup_after_the_gap_covers_it() {
		let listing = [run(1, 1, 10), run(1, 15, 20)].concat();
		let a = analysed(
			&listing,
			None,
			&[base(1, 2, hour(2)), base(1, 16, hour(16))],
		);
		assert_eq!(a.uncovered_gap, None);
		assert_eq!(a.ranges.len(), 2);
		assert_eq!(a.ranges[1].to, hour(20));
	}

	/// A base backup on a timeline that replay cannot leave covers nothing of
	/// the latest timeline, however far its own timeline's segments run.
	// spec: BKJ#wal-archive-inspection
	#[test]
	fn a_base_backup_on_another_timeline_covers_nothing() {
		// Timeline 1 runs well past timeline 2's end, and without timeline 2's
		// history file replay cannot cross to it.
		let listing = [run(1, 1, 20), run(2, 5, 6), run(2, 8, 9)].concat();
		let a = analysed(&listing, None, &[base(1, 2, hour(2))]);
		assert_eq!(a.gaps.len(), 1, "the gap on the latest timeline");
		assert_eq!(
			a.uncovered_gap.as_ref().map(|g| g.first_missing.clone()),
			Some(name(2, 7)),
			"a base backup stranded on timeline 1 does not cover timeline 2"
		);
	}

	// spec: BKJ#inspection
	#[test]
	fn a_base_backup_whose_start_is_missing_recovers_nowhere() {
		let listing = [run(1, 1, 10), run(1, 15, 20)].concat();
		let a = analysed(&listing, None, &[base(1, 12, hour(12))]);
		assert!(a.ranges.is_empty());
		assert!(a.uncovered_gap.is_some());
	}

	/// After a promotion, the switch-point segment is read from the new
	/// timeline and the old timeline's copy is only a partial segment: none of
	/// it is a gap.
	// spec: BKJ#inspection
	#[test]
	fn replay_follows_a_promotion_onto_the_new_timeline() {
		let listing = [
			run(1, 1, 10),
			vec![
				obj(&format!("{}.partial", name(1, 11)), hour(11)),
				obj("00000002.history", hour(11)),
			],
			run(2, 11, 20),
		]
		.concat();
		let history = history_2(11);
		let a = analysed(&listing, Some(&history), &[base(1, 2, hour(2))]);
		assert!(a.gaps.is_empty(), "{:?}", a.gaps);
		assert_eq!(a.ranges[0].to, hour(20));
		assert_eq!(a.uncovered_gap, None);
	}

	/// Segments missing at the end of a timeline before a switch are a gap,
	/// though nothing on that timeline follows them.
	// spec: BKJ#inspection
	#[test]
	fn segments_missing_before_a_switch_are_a_gap() {
		let listing = [
			run(1, 1, 7),
			vec![obj("00000002.history", hour(11))],
			run(2, 11, 20),
		]
		.concat();
		let history = history_2(11);
		let a = analysed(&listing, Some(&history), &[base(1, 2, hour(2))]);
		assert_eq!(a.gaps.len(), 1);
		assert_eq!(a.gaps[0].first_missing, name(1, 8));
		assert_eq!(a.gaps[0].last_missing, name(1, 10));
		assert_eq!(a.ranges[0].to, hour(7));
		assert!(a.uncovered_gap.is_some());
	}

	/// Only a full segment in the archive's object format fills its place in
	/// replay.
	// spec: BKJ#inspection
	#[test]
	fn a_partial_or_unreadable_segment_does_not_fill_a_gap() {
		let listing = [
			run(1, 1, 5),
			vec![
				foreign(&format!("{}.bz2", name(1, 6)), hour(6)),
				obj(&format!("{}.partial", name(1, 7)), hour(7)),
			],
			run(1, 8, 10),
		]
		.concat();
		let a = analysed(&listing, None, &[base(1, 2, hour(2))]);
		assert_eq!(a.gaps.len(), 1);
		assert_eq!(
			(a.gaps[0].first_missing.clone(), a.gaps[0].count),
			(name(1, 6), 2)
		);
	}

	#[test]
	fn an_empty_archive_has_nothing_to_say() {
		assert_eq!(
			analysed(&[], None, &[base(1, 2, hour(2))]),
			Analysis {
				oldest_replay_segment: Some(2),
				..Default::default()
			}
		);
	}

	// spec: BAK#base-backups
	#[test]
	fn a_replay_start_needs_all_four_tags() {
		let tags = [
			("pg-system-identifier", "7401234567890123456"),
			("pg-timeline", "3"),
			("pg-wal-start", "1/A0000028"),
			("pg-wal-segment-size", "16777216"),
		];
		let read = |without: Option<&str>| {
			ReplayStart::from_tags(|n| {
				(Some(n) != without)
					.then(|| tags.iter().find(|(k, _)| *k == n).map(|(_, v)| *v))
					.flatten()
			})
		};
		let start = read(None).expect("all four");
		assert_eq!(start.timeline, 3);
		assert_eq!(start.position, WalPosition(0x1_A000_0028));
		for (missing, _) in tags {
			assert!(read(Some(missing)).is_none(), "{missing}");
		}
	}
}
