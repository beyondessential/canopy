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

use std::collections::{BTreeSet, HashMap, HashSet};

use commons_errors::{AppError, Result};
use commons_types::backup::{
	ArchiveState, BackupType, ScheduleChain,
	wal::{Segment, segments_per_log},
};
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
		for layer in [
			Some(SwitchLayer::Machine(machine_id)),
			group_id.map(SwitchLayer::Group),
			Some(SwitchLayer::Fleet),
		]
		.into_iter()
		.flatten()
		{
			if let Some(row) = Self::get(db, layer).await? {
				return Ok(EffectiveSwitch {
					enabled: row.enabled,
					layer: Some(layer.kind()),
				});
			}
		}
		Ok(EffectiveSwitch {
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
	pub id: Uuid,
	pub group_id: Uuid,
	pub machine_id: Uuid,
	pub system_identifier: String,
	#[schema(value_type = String)]
	pub base_type: BackupType,
	pub major_version: i32,
	pub segment_size: i64,
	#[schema(value_type = String)]
	pub state: String,
	pub not_ready_reason: Option<String>,
	pub timeline: Option<i64>,
	pub written_lsn: Option<String>,
	pub writing_segment: Option<String>,
	pub last_archived_segment: Option<String>,
	#[diesel(deserialize_as = jiff_diesel::NullableTimestamp)]
	#[schema(value_type = Option<String>, format = DateTime)]
	pub last_archived_at: Option<Timestamp>,
	pub current: bool,
	#[diesel(deserialize_as = jiff_diesel::Timestamp)]
	#[schema(value_type = String, format = DateTime)]
	pub first_reported_at: Timestamp,
	#[diesel(deserialize_as = jiff_diesel::Timestamp)]
	#[schema(value_type = String, format = DateTime)]
	pub last_reported_at: Timestamp,
	#[diesel(deserialize_as = jiff_diesel::Timestamp)]
	#[schema(value_type = String, format = DateTime)]
	pub state_since: Timestamp,
	#[schema(value_type = Vec<i64>)]
	pub timelines_seen: Vec<Option<i64>>,
	pub pending_segment: Option<String>,
	#[diesel(deserialize_as = jiff_diesel::NullableTimestamp)]
	#[schema(value_type = Option<String>, format = DateTime)]
	pub pending_since: Option<Timestamp>,
	#[diesel(deserialize_as = jiff_diesel::NullableTimestamp)]
	#[schema(value_type = Option<String>, format = DateTime)]
	pub stalled_since: Option<Timestamp>,
	#[diesel(deserialize_as = jiff_diesel::NullableTimestamp)]
	#[schema(value_type = Option<String>, format = DateTime)]
	pub base_due_since: Option<Timestamp>,
	#[diesel(deserialize_as = jiff_diesel::NullableTimestamp)]
	#[schema(value_type = Option<String>, format = DateTime)]
	pub inspected_at: Option<Timestamp>,
	pub size_bytes: Option<i64>,
	pub newest_segment: Option<String>,
	#[diesel(deserialize_as = jiff_diesel::NullableTimestamp)]
	#[schema(value_type = Option<String>, format = DateTime)]
	pub newest_landed_at: Option<Timestamp>,
	#[schema(value_type = Vec<i64>)]
	pub history_timelines: Vec<Option<i64>>,
}

/// The tracking fields a push moves forward: the state's age, the timelines
/// seen, the stall, and when the base backup type last became due at once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tracking {
	pub state_since: Option<Timestamp>,
	pub timelines_seen: BTreeSet<i64>,
	pub pending_segment: Option<String>,
	pub pending_since: Option<Timestamp>,
	pub stalled_since: Option<Timestamp>,
	pub base_due_since: Option<Timestamp>,
}

impl Tracking {
	fn of(archive: &WalArchive) -> Self {
		Self {
			state_since: Some(archive.state_since),
			timelines_seen: archive.timelines_seen.iter().flatten().copied().collect(),
			pending_segment: archive.pending_segment.clone(),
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
	let writing: Segment = rep.writing_segment.as_deref()?.parse().ok()?;
	let per_log = segments_per_log(rep.segment_size.unwrap_or(0).max(0) as u64);
	// Positions carry on across a timeline switch, so they compare across one.
	let writing_at = writing.position(per_log);
	match rep
		.last_archived_segment
		.as_deref()
		.and_then(|s| s.parse::<Segment>().ok())
	{
		Some(archived) => Some(archived.position(per_log) + 1 < writing_at),
		// Nothing archived yet: anything before the segment being written was
		// completed and is waiting. A fresh cluster writes its first segment.
		None => Some(writing_at > 0),
	}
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
// spec: BKO#when-a-backup-is-due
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
		t.pending_segment = None;
		t.pending_since = None;
		t.stalled_since = None;
		return t;
	}

	match holds_unarchived(rep) {
		Some(false) => {
			t.pending_segment = None;
			t.pending_since = None;
			t.stalled_since = None;
		}
		Some(true) => {
			let marker = rep.last_archived_segment.clone().unwrap_or_default();
			if t.pending_segment.as_deref() != Some(marker.as_str()) || t.pending_since.is_none() {
				t.pending_segment = Some(marker);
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

	pub fn segment(&self, s: &Option<String>) -> Option<Segment> {
		s.as_deref().and_then(|s| s.parse().ok())
	}

	pub fn segments_per_log(&self) -> u64 {
		segments_per_log(self.segment_size.max(0) as u64)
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

	/// Every archive of a machine, current or not, newest report first.
	pub async fn list_for_machine(
		db: &mut AsyncPgConnection,
		machine_id: Uuid,
	) -> Result<Vec<Self>> {
		use crate::schema::wal_archives::dsl;
		dsl::wal_archives
			.filter(dsl::machine_id.eq(machine_id))
			.order((dsl::current.desc(), dsl::last_reported_at.desc()))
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

	pub async fn list_all(db: &mut AsyncPgConnection) -> Result<Vec<Self>> {
		use crate::schema::wal_archives::dsl;
		dsl::wal_archives
			.order((dsl::group_id, dsl::machine_id, dsl::system_identifier))
			.select(Self::as_select())
			.load(db)
			.await
			.map_err(AppError::from)
	}

	/// Record a push's whole list of archivable clusters for a machine in its
	/// group: each listed cluster's archive is brought up to date, every other
	/// archive of the machine stops being current, and the machine's schedule
	/// chains follow.
	// spec: BAK#archivable-clusters
	pub async fn observe(
		db: &mut AsyncPgConnection,
		machine_id: Uuid,
		group_id: Uuid,
		clusters: &[ReportedCluster],
		now: Timestamp,
	) -> Result<()> {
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
				let segment_size = rep
					.segment_size
					.filter(|s| *s > 0)
					.unwrap_or(commons_types::backup::wal::DEFAULT_SEGMENT_SIZE as i64);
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
					dsl::pending_segment.eq(t.pending_segment.clone()),
					dsl::pending_since.eq(t.pending_since.map(jiff_diesel::Timestamp::from)),
					dsl::stalled_since.eq(t.stalled_since.map(jiff_diesel::Timestamp::from)),
					dsl::base_due_since.eq(t.base_due_since.map(jiff_diesel::Timestamp::from)),
				);
				match prev {
					Some(prev) => {
						diesel::update(dsl::wal_archives.find(prev.id))
							.set((values, tracking))
							.execute(conn)
							.await?;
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
							.execute(conn)
							.await?;
					}
				}
			}

			MachineScheduleChain::refresh(conn, machine_id, now).await?;
			Ok(())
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
		MachineScheduleChain::refresh(db, machine_id, Timestamp::now()).await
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

/// The clusters Canopy names to archive on a machine: those whose machine has
/// the switch on, whose base backup type is an enabled capability of the
/// machine, and which last reported themselves ready, waiting on a restart, or
/// archiving.
// spec: BAK#enabling-archiving
pub async fn named_clusters(
	db: &mut AsyncPgConnection,
	machine_id: Uuid,
	group_id: Uuid,
) -> Result<Vec<WalArchive>> {
	if !WalArchivingSwitch::resolve(db, machine_id, Some(group_id))
		.await?
		.enabled
	{
		return Ok(Vec::new());
	}
	let enabled: HashSet<BackupType> =
		crate::backups::MachineBackupCapability::list_for_machine(db, machine_id)
			.await?
			.into_iter()
			.filter(|c| c.enabled)
			.map(|c| c.r#type)
			.collect();
	Ok(WalArchive::current_for_machine(db, machine_id)
		.await?
		.into_iter()
		.filter(|a| a.group_id == group_id)
		.filter(|a| a.state() != ArchiveState::NotReady)
		.filter(|a| enabled.contains(&a.base_type))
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
				))
				.execute(conn)
				.await?;
			Ok(())
		})
		.await
	}
}

// ---------------------------------------------------------------------------
// Analysis
// ---------------------------------------------------------------------------

/// A run of segments missing between two an archive holds on one timeline,
/// and the stretch of time it covers by when its neighbours landed.
// spec: BKJ#inspection
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Gap {
	pub timeline: i64,
	/// The last segment held before the gap.
	pub after_segment: String,
	/// The first segment held after it.
	pub before_segment: String,
	#[schema(value_type = String, format = DateTime)]
	pub from: Timestamp,
	#[schema(value_type = String, format = DateTime)]
	pub to: Timestamp,
}

/// A stretch of time an archive can recover to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct RecoverableRange {
	#[schema(value_type = String, format = DateTime)]
	pub from: Timestamp,
	#[schema(value_type = String, format = DateTime)]
	pub to: Timestamp,
}

/// What an archive's inventory and its base backups add up to.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Analysis {
	/// Every gap, oldest first.
	pub gaps: Vec<Gap>,
	/// The points the archive can recover to, merged, oldest first.
	pub ranges: Vec<RecoverableRange>,
	/// The snapshot moments of the archive's base backups, oldest first.
	#[schema(value_type = Vec<String>)]
	pub base_backups: Vec<Timestamp>,
	/// The newest gap, while none of the archive's base backups follows it.
	pub uncovered_gap: Option<Gap>,
}

/// Work out an archive's gaps, base backups and recoverable ranges from its
/// inventory and the snapshot moments of the retained snapshots of its base
/// backup type from its machine.
///
/// A base backup is the archive's when the archive holds WAL from its moment:
/// its moment is no earlier than the first segment the archive holds. It can
/// recover from its moment up to the first gap after it, or to the newest
/// segment; one taken while the archive was in a gap recovers to no point,
/// since the WAL from its moment is missing. A base backup follows a gap when
/// its moment is no earlier than the gap's end.
// spec: BKJ#inspection
pub fn analyse(spans: &[WalArchiveSpan], retained_moments: &[Timestamp]) -> Analysis {
	let Some(earliest) = spans.iter().map(|s| s.first_landed_at).min() else {
		return Analysis::default();
	};
	let newest = spans
		.iter()
		.map(|s| s.last_landed_at)
		.max()
		.unwrap_or(earliest);

	let mut sorted: Vec<&WalArchiveSpan> = spans.iter().collect();
	sorted.sort_by(|a, b| (a.timeline, &a.first_segment).cmp(&(b.timeline, &b.first_segment)));
	let mut gaps: Vec<Gap> = sorted
		.windows(2)
		.filter(|w| w[0].timeline == w[1].timeline)
		.map(|w| Gap {
			timeline: w[0].timeline,
			after_segment: w[0].last_segment.clone(),
			before_segment: w[1].first_segment.clone(),
			from: w[0].last_landed_at,
			to: w[1].first_landed_at,
		})
		.collect();
	gaps.sort_by_key(|g| (g.from, g.to));

	let mut base_backups: Vec<Timestamp> = retained_moments
		.iter()
		.copied()
		.filter(|t| *t >= earliest)
		.collect();
	base_backups.sort();
	base_backups.dedup();

	let mut ranges: Vec<RecoverableRange> = Vec::new();
	for &base in &base_backups {
		if gaps.iter().any(|g| g.from < base && base < g.to) {
			continue;
		}
		let to = gaps
			.iter()
			.filter(|g| g.from >= base)
			.map(|g| g.from)
			.min()
			.unwrap_or(newest);
		ranges.push(RecoverableRange { from: base, to });
	}
	let mut merged: Vec<RecoverableRange> = Vec::new();
	for range in ranges {
		match merged.last_mut() {
			Some(last) if range.from <= last.to => last.to = last.to.max(range.to),
			_ => merged.push(range),
		}
	}

	let uncovered_gap = gaps
		.iter()
		.max_by_key(|g| g.to)
		.filter(|g| !base_backups.iter().any(|b| *b >= g.to))
		.cloned();

	Analysis {
		gaps,
		ranges: merged,
		base_backups,
		uncovered_gap,
	}
}

#[derive(QueryableByName)]
struct Moment {
	#[diesel(sql_type = diesel::sql_types::Timestamptz)]
	#[diesel(deserialize_as = jiff_diesel::Timestamp)]
	moment: Timestamp,
}

/// The snapshot moments of the retained snapshots of a base backup type from
/// one machine, by the group's latest repository inventory: the moment the
/// run that made each one reported, or the snapshot's own time where none
/// did.
// spec: BKJ#inspection
pub async fn base_backup_moments(
	db: &mut AsyncPgConnection,
	group_id: Uuid,
	machine_id: Uuid,
	base_type: &BackupType,
) -> Result<Vec<Timestamp>> {
	use diesel::sql_types::{Text, Uuid as SqlUuid};
	let rows: Vec<Moment> = diesel::sql_query(
		"SELECT COALESCE(r.snapshot_taken_at, o.snapshot_at) AS moment
		 FROM backup_repo_observed_snapshots o
		 JOIN backup_repo_snapshots s ON s.group_id = o.group_id AND s.source = o.source
		 LEFT JOIN LATERAL (
		   SELECT snapshot_taken_at FROM backup_runs r
		   WHERE r.group_id = o.group_id AND r.snapshot_id = o.snapshot_id
		   ORDER BY reported_at LIMIT 1
		 ) r ON true
		 WHERE o.group_id = $1 AND s.machine_id = $2 AND s.type = $3
		   AND COALESCE(r.snapshot_taken_at, o.snapshot_at) IS NOT NULL
		 ORDER BY moment",
	)
	.bind::<SqlUuid, _>(group_id)
	.bind::<SqlUuid, _>(machine_id)
	.bind::<Text, _>(base_type.as_str())
	.load(db)
	.await?;
	Ok(rows.into_iter().map(|r| r.moment).collect())
}

/// An archive with what inspection and its base backups say of it, as the
/// operator's views and the detections read it.
#[derive(Debug, Clone, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ArchiveView {
	pub archive: WalArchive,
	pub analysis: Analysis,
}

impl ArchiveView {
	/// Every archive in the list with its analysis.
	pub async fn of(db: &mut AsyncPgConnection, archives: Vec<WalArchive>) -> Result<Vec<Self>> {
		let ids: Vec<Uuid> = archives.iter().map(|a| a.id).collect();
		let mut spans = WalArchiveSpan::for_archives(db, &ids).await?;
		let mut out = Vec::with_capacity(archives.len());
		for archive in archives {
			let moments =
				base_backup_moments(db, archive.group_id, archive.machine_id, &archive.base_type)
					.await?;
			let analysis = analyse(&spans.remove(&archive.id).unwrap_or_default(), &moments);
			out.push(Self { archive, analysis });
		}
		Ok(out)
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

	/// Bring a machine's chains into line with its current archives, stamping
	/// a move between chains with `now`.
	pub async fn refresh(
		db: &mut AsyncPgConnection,
		machine_id: Uuid,
		now: Timestamp,
	) -> Result<()> {
		use crate::schema::machine_schedule_chain::dsl;
		let archives = WalArchive::current_for_machine(db, machine_id).await?;
		let held = Self::list(db, Some(&[machine_id])).await?;
		let mut types: HashSet<BackupType> = archives.iter().map(|a| a.base_type.clone()).collect();
		types.extend(held.iter().map(|h| h.r#type.clone()));
		for ty in types {
			let want = chain_for(&archives, &ty);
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
		let seg = |n: u32| {
			Segment {
				timeline: 1,
				log: 0,
				seg: n,
			}
			.to_string()
		};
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

	fn span(tl: i64, first: u32, last: u32, from: &str, to: &str) -> WalArchiveSpan {
		let name = |n: u32| {
			Segment {
				timeline: tl as u32,
				log: 0,
				seg: n,
			}
			.to_string()
		};
		WalArchiveSpan {
			archive_id: Uuid::nil(),
			timeline: tl,
			first_segment: name(first),
			last_segment: name(last),
			first_landed_at: ts(from),
			last_landed_at: ts(to),
		}
	}

	#[test]
	fn a_base_backup_recovers_to_the_first_gap_after_it() {
		let spans = [
			span(1, 1, 10, "2026-12-01T00:00:00Z", "2026-12-01T10:00:00Z"),
			span(1, 15, 20, "2026-12-01T15:00:00Z", "2026-12-01T20:00:00Z"),
		];
		let a = analyse(&spans, &[ts("2026-12-01T02:00:00Z")]);
		assert_eq!(a.gaps.len(), 1);
		assert_eq!(
			a.ranges,
			vec![RecoverableRange {
				from: ts("2026-12-01T02:00:00Z"),
				to: ts("2026-12-01T10:00:00Z"),
			}]
		);
		assert_eq!(
			a.uncovered_gap.as_ref().map(|g| g.to),
			Some(ts("2026-12-01T15:00:00Z"))
		);
	}

	#[test]
	fn a_base_backup_after_the_gap_covers_it() {
		let spans = [
			span(1, 1, 10, "2026-12-01T00:00:00Z", "2026-12-01T10:00:00Z"),
			span(1, 15, 20, "2026-12-01T15:00:00Z", "2026-12-01T20:00:00Z"),
		];
		let a = analyse(
			&spans,
			&[ts("2026-12-01T02:00:00Z"), ts("2026-12-01T16:00:00Z")],
		);
		assert_eq!(a.uncovered_gap, None);
		assert_eq!(a.ranges.len(), 2);
		assert_eq!(a.ranges[1].to, ts("2026-12-01T20:00:00Z"));
	}

	#[test]
	fn a_base_backup_in_a_gap_recovers_nowhere_and_does_not_follow_it() {
		let spans = [
			span(1, 1, 10, "2026-12-01T00:00:00Z", "2026-12-01T10:00:00Z"),
			span(1, 15, 20, "2026-12-01T15:00:00Z", "2026-12-01T20:00:00Z"),
		];
		let a = analyse(&spans, &[ts("2026-12-01T12:00:00Z")]);
		assert!(a.ranges.is_empty());
		assert!(a.uncovered_gap.is_some());
	}

	#[test]
	fn a_base_backup_before_the_archive_is_not_its() {
		let spans = [span(
			1,
			1,
			10,
			"2026-12-01T00:00:00Z",
			"2026-12-01T10:00:00Z",
		)];
		let a = analyse(&spans, &[ts("2026-11-30T00:00:00Z")]);
		assert!(a.base_backups.is_empty());
		assert!(a.ranges.is_empty());
	}

	#[test]
	fn a_new_timeline_is_not_a_gap() {
		let spans = [
			span(1, 1, 10, "2026-12-01T00:00:00Z", "2026-12-01T10:00:00Z"),
			span(2, 11, 20, "2026-12-01T11:00:00Z", "2026-12-01T20:00:00Z"),
		];
		let a = analyse(&spans, &[ts("2026-12-01T01:00:00Z")]);
		assert!(a.gaps.is_empty());
		assert_eq!(a.ranges[0].to, ts("2026-12-01T20:00:00Z"));
	}
}
