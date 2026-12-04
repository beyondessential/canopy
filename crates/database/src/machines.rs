use commons_errors::{AppError, Result};
use commons_types::{geo::GeoPoint, server::TagMap, server::rank::ServerRank, status::ShortStatus};
use diesel::prelude::*;
use diesel_async::{AsyncPgConnection, RunQueryDsl};
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::pg_duration::PgDuration;
use crate::notes_log::{self, Author, NotesRecord};

/// How long a restore window stays open once an operator allows restores for a
/// machine. Restores read the group's backup repo, so the window is deliberately
/// short-lived; opening it again re-arms it from the moment of the new request.
const RESTORE_WINDOW: SignedDuration = SignedDuration::from_hours(24);

/// A host in the fleet: a box, physical or virtual, that canopy monitors.
///
/// Distinct from the application server running on it. A machine carries the
/// facts that belong to the box — where it is, what identity speaks for it,
/// how long it may be silent — so a host running two workloads reports its
/// platform, memory and filesystems once rather than once per workload.
///
/// A machine hosts any number of applications, including none: one created but
/// not yet reporting presents as awaiting check-in rather than as an error.
// spec: FLT
#[derive(
	Debug, Clone, Serialize, Deserialize, Queryable, Selectable, Insertable, utoipa::ToSchema,
)]
#[diesel(table_name = crate::schema::machines)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct Machine {
	/// Unique identifier for this machine.
	pub id: Uuid,
	/// The name its operator gave it, never blank. Distinct from the hostname
	/// the operating system reports, which is a reported figure rather than a
	/// field an operator sets.
	// spec: FLT#naming
	pub name: String,
	/// The group this machine belongs to. The one thing an operator supplies
	/// when creating a machine: which group a box belongs to is the one
	/// fact the box has no way of knowing. The applications on it take it.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub group_id: Option<Uuid>,
	/// The rank this box carries, which every live application on it shares.
	/// `None` while the machine is pending.
	///
	/// Kept when the machine is archived, as an archived application keeps its
	/// own, so what was on it comes back at it. The environment the box serves
	/// is [`Machine::environment_rank`], which an archived box has none of.
	///
	/// Ranked through [`Machine::set_rank`]; triggers keep it and the
	/// applications' rank together under any other writer.
	// spec: GRP#environments
	#[serde(skip_serializing_if = "Option::is_none")]
	#[diesel(treat_none_as_default_value = false)]
	pub rank: Option<commons_types::server::rank::ServerRank>,
	/// The identity that authenticates this machine, if one is enrolled. A
	/// machine has at most one, and an identity belongs to at most one
	/// machine, so resolving either from the other is unambiguous.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub device_id: Option<Uuid>,
	/// Whether this machine is hosted in the cloud, if known.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub cloud: Option<bool>,
	/// Where this machine is, if known.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub geolocation: Option<GeoPoint>,
	/// How long this machine may go without reporting before it is considered
	/// unreachable. Only enforced while `is_monitored`; the value is kept
	/// while unmonitored so turning monitoring back on does not lose it.
	#[schema(value_type = i64)]
	pub alert_when_down_for: PgDuration,
	/// Whether this machine is actively monitored. Switching it off quiets
	/// the machine's own checks and does not touch the applications on it —
	/// a box excused from monitoring says nothing about its workloads.
	pub is_monitored: bool,
	/// Free-form operator notes about this machine.
	#[serde(default)]
	pub notes: String,
	/// Key/value tags for this machine. A check filed against a machine is
	/// graded by policy against these rather than against any application's.
	/// An application's type is not among them, not being a property of a box.
	#[serde(default)]
	pub tags: TagMap,
	/// When set, the machine is archived: out of the live fleet, with its
	/// record and history retained. Archiving a machine archives the
	/// applications on it.
	#[serde(skip_serializing_if = "Option::is_none")]
	#[diesel(
		deserialize_as = jiff_diesel::NullableTimestamp,
		serialize_as = jiff_diesel::NullableTimestamp,
		treat_none_as_default_value = false
	)]
	pub deleted_at: Option<Timestamp>,
	/// When an identity completed enrolment for this machine. While `None`,
	/// the machine is awaiting its first check-in.
	///
	/// Also the anchor a backup deadline counts from, which is why it belongs
	/// to the machine: anchoring on an application's registration would
	/// restart a box's backup clock every time a workload was added to it.
	#[serde(skip_serializing_if = "Option::is_none")]
	#[diesel(
		deserialize_as = jiff_diesel::NullableTimestamp,
		serialize_as = jiff_diesel::NullableTimestamp,
		treat_none_as_default_value = false
	)]
	pub registered_at: Option<Timestamp>,
	/// Until when this machine is allowed to mint restore credentials for
	/// itself (ad-hoc `bestool canopy restore`). An operator opens this window
	/// and it auto-expires; `None` (or a past instant) means restores are not
	/// currently allowed. Restores read the group's backup repo, so they are
	/// gated behind this deliberate, time-boxed opt-in rather than always
	/// available.
	///
	/// A restore rewrites the box, so the window belongs to the box: a machine
	/// carrying two workloads is opened once and restored once.
	// spec: BKO#allowing-a-restore
	#[serde(skip_serializing_if = "Option::is_none")]
	#[diesel(
		deserialize_as = jiff_diesel::NullableTimestamp,
		serialize_as = jiff_diesel::NullableTimestamp,
		treat_none_as_default_value = false
	)]
	pub restore_allowed_until: Option<Timestamp>,
	/// Who opened the current restore window (Tailscale login), if any.
	#[serde(skip_serializing_if = "Option::is_none")]
	#[diesel(treat_none_as_default_value = false)]
	pub restore_allowed_by: Option<String>,
	#[serde(skip)]
	#[diesel(deserialize_as = jiff_diesel::Timestamp, serialize_as = jiff_diesel::Timestamp)]
	pub created_at: Timestamp,
	#[serde(skip)]
	#[diesel(deserialize_as = jiff_diesel::Timestamp, serialize_as = jiff_diesel::Timestamp)]
	pub updated_at: Timestamp,
}

/// The fields an operator supplies when creating a machine. Everything else
/// either has a default or arrives by enrolment and reporting.
#[derive(Debug, Clone, Deserialize, Insertable)]
#[diesel(table_name = crate::schema::machines)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct NewMachine {
	pub name: String,
	pub group_id: Option<Uuid>,
	pub cloud: Option<bool>,
	pub geolocation: Option<GeoPoint>,
	/// The rank the box carries from the start. Nothing is on a new box for
	/// a rank to re-evaluate, so it is written with the row rather than
	/// through [`Machine::set_rank`].
	// spec: FLT#machine-creation
	pub rank: Option<commons_types::server::rank::ServerRank>,
}

/// What an operator supplies when adding a machine (see [`Machine::add`]).
pub struct MachineAddition<'a> {
	pub machine: NewMachine,
	/// The rest of the form, applied as an edit to the machine just made.
	pub settings: MachineUpdate,
	/// Off writes the machine-scoped silence on canopy's reachability check.
	pub alert_when_unreachable: bool,
	/// A tailnet node already resolved for the box, to bind it to.
	pub device_id: Option<Uuid>,
	/// Who is adding it, recorded on the silence.
	pub by: Option<&'a str>,
}

/// A partial update to a machine. An absent field is left alone; a present
/// `Option` field sets or clears it.
///
/// `device_id` and `registered_at` are deliberately absent: an identity is
/// bound by enrolment, not by an operator editing a form.
#[derive(Debug, Clone, Default, Deserialize, AsChangeset)]
#[diesel(table_name = crate::schema::machines)]
#[diesel(check_for_backend(diesel::pg::Pg))]
#[diesel(treat_none_as_null = false)]
pub struct MachineUpdate {
	pub name: Option<String>,
	pub group_id: Option<Option<Uuid>>,
	pub cloud: Option<Option<bool>>,
	pub geolocation: Option<Option<GeoPoint>>,
	pub is_monitored: Option<bool>,
	#[diesel(serialize_as = PgDuration)]
	pub alert_when_down_for: Option<PgDuration>,
	/// Applied through the machine's notes log by [`Machine::update_by`], not
	/// as a column update.
	#[diesel(skip_update)]
	pub notes: Option<String>,
	pub tags: Option<TagMap>,
}

/// A machine's name as an operator gave it, trimmed. A machine always has a
/// name, so a blank one is refused.
// spec: FLT#naming
pub fn normalise_name(name: &str) -> Result<String> {
	let name = name.trim();
	if name.is_empty() {
		return Err(AppError::BadRequest("a machine needs a name".into()));
	}
	Ok(name.to_string())
}

impl NewMachine {
	/// A machine with only its name given, the one field every machine has.
	pub fn named(name: impl Into<String>) -> Self {
		Self {
			name: name.into(),
			group_id: None,
			cloud: None,
			geolocation: None,
			rank: None,
		}
	}
}

impl Machine {
	/// Create a machine. An operator supplies the group; enrolment and
	/// reporting fill in the rest.
	pub async fn create(db: &mut AsyncPgConnection, mut new: NewMachine) -> Result<Self> {
		new.name = normalise_name(&new.name)?;
		diesel::insert_into(crate::schema::machines::table)
			.values(new)
			.returning(Self::as_select())
			.get_result(db)
			.await
			.map_err(AppError::from)
	}

	/// Add a machine as an operator does from the form: create it, apply the
	/// rest of the form as an edit, quiet its reachability if asked, and bind
	/// the tailnet node already resolved for it. One transaction, so a failure
	/// part-way leaves no machine behind for a retry to duplicate.
	///
	/// A box being added has no alerting yet for a silence to take away, so
	/// the reachability silence is part of the addition rather than the
	/// removal of a protection.
	// spec: SAFE#handler-grades
	pub async fn add(db: &mut AsyncPgConnection, addition: MachineAddition<'_>) -> Result<Self> {
		use diesel_async::AsyncConnection;

		db.transaction::<_, AppError, _>(async move |conn| {
			let machine = Self::create(conn, addition.machine).await?;
			// The rest of the form is an edit applied to the machine just made,
			// so creating and editing cannot disagree about what a field means.
			let machine = Self::update_by(
				conn,
				machine.id,
				addition.settings,
				addition.by.map(Author::operator),
			)
			.await?;
			if !addition.alert_when_unreachable {
				crate::silenced_refs::MachineSilencedRef::add(
					conn,
					machine.id,
					crate::statuses::CANOPY_SOURCE,
					crate::statuses::REACHABILITY_REF,
					None,
					addition.by,
				)
				.await?;
			}
			if let Some(device_id) = addition.device_id {
				Self::bind_device(conn, machine.id, device_id).await?;
			}
			Ok(machine)
		})
		.await
	}

	/// Apply an operator's edit.
	///
	/// Moving a machine between groups moves the applications on it, so this
	/// owns the two things that used to hang off setting an application's
	/// group directly:
	///
	/// - open issues are re-evaluated for anything that gains a group, so
	///   those warranting promotion to an incident do so;
	/// - both the old and the new group recompute their cached effective
	///   version, whose canonical member may have changed.
	///
	/// A trigger propagating the group onto the applications would do neither,
	/// which is why the group write goes through here rather than through raw
	/// SQL.
	// spec: FLT#groups
	pub async fn update(
		db: &mut AsyncPgConnection,
		machine_id: Uuid,
		updates: MachineUpdate,
	) -> Result<Self> {
		Self::update_by(db, machine_id, updates, None).await
	}

	/// [`Self::update`], a change to the machine's notes going through its notes
	/// log under `author`.
	// spec: FLT#notes
	pub async fn update_by(
		db: &mut AsyncPgConnection,
		machine_id: Uuid,
		mut updates: MachineUpdate,
		author: Option<Author<'_>>,
	) -> Result<Self> {
		use crate::schema::machines::dsl;

		if let Some(name) = &updates.name {
			updates.name = Some(normalise_name(name)?);
		}

		if let Some(tags) = &updates.tags {
			crate::tags::reject_reserved_keys(tags)?;
		}

		if let Some(notes) = &updates.notes {
			notes_log::set(db, NotesRecord::Machine(machine_id), notes, author, None).await?;
		}

		let before = Self::get_by_id(db, machine_id).await?;
		// The headline of each group the box may leave or join, since a group's
		// own checks follow it.
		let moving_to = updates.group_id.flatten();
		let mut headlines = Vec::new();
		for group in [before.group_id, moving_to].into_iter().flatten() {
			if !headlines.iter().any(|(held, _)| *held == group) {
				let headline =
					crate::server_groups::ServerGroup::headline_rank(db, Some(group)).await?;
				headlines.push((group, headline));
			}
		}

		diesel::update(dsl::machines.filter(dsl::id.eq(machine_id)))
			.set(updates)
			.execute(db)
			.await
			.optional_empty_changeset()
			.map_err(AppError::from)?;

		let after = Self::get_by_id(db, machine_id).await?;

		if before.group_id != after.group_id {
			// The applications take their machine's group; they never hold one
			// of their own choosing.
			diesel::update(crate::schema::applications::table)
				.filter(crate::schema::applications::machine_id.eq(machine_id))
				.set(crate::schema::applications::group_id.eq(after.group_id))
				.execute(db)
				.await
				.map_err(AppError::from)?;

			if before.group_id.is_none() && after.group_id.is_some() {
				for application in after.applications(db).await? {
					crate::issues::reevaluate_open_issues_for_server(db, application.id).await?;
				}
			}

			for group in [before.group_id, after.group_id].into_iter().flatten() {
				crate::server_groups::ServerGroup::recompute_version(db, group).await?;
			}
			// spec: BAK#archivable-clusters
			crate::backup::wal::WalArchive::machine_moved(db, machine_id, after.group_id).await?;
			for (group, headline) in headlines {
				crate::issues::reevaluate_after_headline_change(db, Some(group), headline).await?;
			}
		}

		Ok(after)
	}

	/// Bind an identity to this machine without claiming it has enrolled.
	///
	/// An operator naming a tailnet node on the create form is saying which box
	/// this is, not that the box has checked in. `registered_at` stays null so
	/// the machine reads as awaiting enrolment, and so a backup deadline starts
	/// counting when the box actually arrives rather than when someone typed
	/// its address.
	// spec: FLT#machine-resolution
	pub async fn bind_device(
		db: &mut AsyncPgConnection,
		machine_id: Uuid,
		device_id: Uuid,
	) -> Result<()> {
		use crate::schema::machines::dsl;
		diesel::update(dsl::machines.filter(dsl::id.eq(machine_id)))
			.set(dsl::device_id.eq(Some(device_id)))
			.execute(db)
			.await?;
		Ok(())
	}

	/// Bind a device to this machine in place of the one it held, revoking that
	/// one as enrolment does, so a machine never leaves a device it has let go
	/// of still able to authenticate.
	// spec: DTR#tailnet-attachment
	pub async fn replace_device(
		db: &mut AsyncPgConnection,
		machine_id: Uuid,
		device_id: Uuid,
	) -> Result<()> {
		use diesel_async::AsyncConnection;
		db.transaction::<_, AppError, _>(async |conn| {
			let machine = Self::get_by_id(conn, machine_id).await?;
			if let Some(previous) = machine.device_id
				&& previous != device_id
			{
				crate::devices::Device::revoke(conn, previous, "replaced by another device")
					.await?;
			}
			Self::bind_device(conn, machine_id, device_id).await
		})
		.await
	}

	/// Bind an identity to this machine and mark it enrolled. Idempotent on
	/// `registered_at`: a re-enrolment does not restart the clock a backup
	/// deadline counts from.
	// spec: FLT#machine-resolution
	pub async fn mark_registered(
		db: &mut AsyncPgConnection,
		machine_id: Uuid,
		device_id: Uuid,
	) -> Result<()> {
		use crate::schema::machines::dsl;
		diesel::update(dsl::machines.filter(dsl::id.eq(machine_id)))
			.set((
				dsl::device_id.eq(Some(device_id)),
				dsl::registered_at.eq(diesel::dsl::sql::<
					diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>,
				>("COALESCE(machines.registered_at, NOW())")),
			))
			.execute(db)
			.await?;
		Ok(())
	}

	pub async fn get_by_id(db: &mut AsyncPgConnection, machine_id: Uuid) -> Result<Self> {
		use crate::schema::machines::dsl;
		dsl::machines
			.select(Self::as_select())
			.filter(dsl::id.eq(machine_id))
			.first(db)
			.await
			.map_err(AppError::from)
	}

	/// Like [`Machine::get_by_id`] but takes a `FOR UPDATE` row lock.
	///
	/// A report that finds no application for what it describes creates one,
	/// so two pushes arriving together for one box would otherwise each see
	/// nothing and each create. Serialising them on the machine row means the
	/// second sees what the first created.
	pub async fn get_by_id_for_update(
		db: &mut AsyncPgConnection,
		machine_id: Uuid,
	) -> Result<Self> {
		use crate::schema::machines::dsl;
		dsl::machines
			.select(Self::as_select())
			.filter(dsl::id.eq(machine_id))
			.for_update()
			.first(db)
			.await
			.map_err(AppError::from)
	}

	pub async fn get_by_ids(db: &mut AsyncPgConnection, ids: &[Uuid]) -> Result<Vec<Self>> {
		use crate::schema::machines::dsl;
		if ids.is_empty() {
			return Ok(Vec::new());
		}
		dsl::machines
			.select(Self::as_select())
			.filter(dsl::id.eq_any(ids))
			.load(db)
			.await
			.map_err(AppError::from)
	}

	/// The machine an identity speaks for, if it speaks for one at all.
	///
	/// An identity that authenticates something other than a machine — an
	/// operator's credential, a restore consumer — belongs to no machine, so this is the
	/// resolution step a machine-gated route takes and an admin-gated one
	/// never reaches.
	// spec: FLT#machine-resolution
	pub async fn get_by_device_id(
		db: &mut AsyncPgConnection,
		device: Uuid,
	) -> Result<Option<Self>> {
		use crate::schema::machines::dsl;
		dsl::machines
			.select(Self::as_select())
			.filter(dsl::device_id.eq(device))
			.first(db)
			.await
			.optional()
			.map_err(AppError::from)
	}

	/// Every machine still in the live fleet.
	pub async fn list_live(db: &mut AsyncPgConnection) -> Result<Vec<Self>> {
		use crate::schema::machines::dsl;
		dsl::machines
			.select(Self::as_select())
			.filter(dsl::deleted_at.is_null())
			.order(dsl::name.asc())
			.load(db)
			.await
			.map_err(AppError::from)
	}

	/// Every archived machine, for the Archived view.
	pub async fn list_archived(db: &mut AsyncPgConnection) -> Result<Vec<Self>> {
		use crate::schema::machines::dsl;
		dsl::machines
			.select(Self::as_select())
			.filter(dsl::deleted_at.is_not_null())
			.order((dsl::name.asc(), dsl::created_at.desc()))
			.load(db)
			.await
			.map_err(AppError::from)
	}

	/// The live machines in a group.
	pub async fn list_for_group(db: &mut AsyncPgConnection, group: Uuid) -> Result<Vec<Self>> {
		use crate::schema::machines::dsl;
		dsl::machines
			.select(Self::as_select())
			.filter(dsl::group_id.eq(group))
			.filter(dsl::deleted_at.is_null())
			.order(dsl::name.asc())
			.load(db)
			.await
			.map_err(AppError::from)
	}

	/// Whether the group has an environment at this rank.
	///
	/// An environment is the group's members at one rank, and a member is a box
	/// or an application: a box is in its environment whether or not anything
	/// on it has reported, and an application on a cluster has no box and
	/// carries its rank alone. Either answers yes, so both are asked.
	///
	/// One row of work rather than the group's whole fleet, since the question
	/// is a boolean.
	// spec: GRP#environments
	pub async fn group_has_environment(
		db: &mut AsyncPgConnection,
		group: Uuid,
		rank: ServerRank,
	) -> Result<bool> {
		use crate::schema::{applications, machines};
		use diesel::dsl::{exists, select};

		let boxed: bool = select(exists(
			machines::table
				.filter(machines::group_id.eq(group))
				.filter(machines::deleted_at.is_null())
				.filter(machines::rank.eq(rank)),
		))
		.get_result(db)
		.await
		.map_err(AppError::from)?;
		if boxed {
			return Ok(true);
		}

		select(exists(
			applications::table
				.filter(applications::group_id.eq(group))
				.filter(applications::deleted_at.is_null())
				.filter(applications::rank.eq(rank)),
		))
		.get_result(db)
		.await
		.map_err(AppError::from)
	}

	/// Bulk-fetch names for a set of machine ids, for surfaces embedding a
	/// machine's display name beside its id.
	pub async fn names_by_ids(
		db: &mut AsyncPgConnection,
		ids: &[Uuid],
	) -> Result<std::collections::HashMap<Uuid, String>> {
		use crate::schema::machines::dsl;

		if ids.is_empty() {
			return Ok(std::collections::HashMap::new());
		}
		let rows: Vec<(Uuid, String)> = dsl::machines
			.select((dsl::id, dsl::name))
			.filter(dsl::id.eq_any(ids))
			.load(db)
			.await
			.map_err(AppError::from)?;
		Ok(rows.into_iter().collect())
	}

	/// Names for `ids`, taken from `known` where it already holds the machine
	/// and fetched for the rest, so a surface that has loaded a group's
	/// machines pays a query only for boxes that have since left it.
	pub async fn names_with_known(
		db: &mut AsyncPgConnection,
		known: &[Self],
		ids: impl IntoIterator<Item = Uuid>,
	) -> Result<std::collections::HashMap<Uuid, String>> {
		let mut names: std::collections::HashMap<Uuid, String> =
			known.iter().map(|m| (m.id, m.name.clone())).collect();
		let mut missing: Vec<Uuid> = ids
			.into_iter()
			.filter(|id| !names.contains_key(id))
			.collect();
		missing.sort_unstable();
		missing.dedup();
		names.extend(Self::names_by_ids(db, &missing).await?);
		Ok(names)
	}

	/// Bulk-fetch `(group_id, group_name)` for a set of machine ids, so a
	/// surface listing machine-scoped rows can name the group each belongs
	/// to without a query per row.
	pub async fn group_refs_by_ids(
		db: &mut AsyncPgConnection,
		ids: &[Uuid],
	) -> Result<std::collections::HashMap<Uuid, (Option<Uuid>, Option<String>)>> {
		use crate::schema::{machines, server_groups};
		use std::collections::HashMap;

		if ids.is_empty() {
			return Ok(HashMap::new());
		}
		let rows: Vec<(Uuid, Option<Uuid>, Option<String>)> = machines::table
			.left_join(server_groups::table.on(server_groups::id.nullable().eq(machines::group_id)))
			.select((
				machines::id,
				machines::group_id,
				server_groups::name.nullable(),
			))
			.filter(machines::id.eq_any(ids))
			.load(db)
			.await
			.map_err(AppError::from)?;
		Ok(rows
			.into_iter()
			.map(|(id, gid, gn)| (id, (gid, gn)))
			.collect())
	}

	/// This machine's reachability, from when it last reported and its own
	/// down threshold.
	///
	/// A box's silence is its own fact. An application on it reports on its own
	/// schedule and against its own threshold, so a machine that has gone quiet
	/// and a workload that has are two different findings, and a box carrying
	/// two workloads still has one answer here.
	// spec: CHK#reachability
	pub fn reachability(&self, last_reported_at: Option<Timestamp>) -> ShortStatus {
		ShortStatus::grade(last_reported_at, self.alert_when_down_for.0)
	}

	/// Open the restore window for a machine: allow it to mint restore
	/// credentials for itself until [`RESTORE_WINDOW`] from now. Re-arming an
	/// already-open window resets the expiry. Returns the new expiry so callers
	/// can echo it back to the operator. `allowed_by` is the operator's identity
	/// (Tailscale login) for audit.
	// spec: BKO#allowing-a-restore
	pub async fn allow_restore(
		db: &mut AsyncPgConnection,
		machine_id: Uuid,
		allowed_by: Option<&str>,
	) -> Result<Timestamp> {
		use crate::schema::machines::dsl;
		let until = Timestamp::now() + RESTORE_WINDOW;
		diesel::update(dsl::machines.filter(dsl::id.eq(machine_id)))
			.set((
				dsl::restore_allowed_until.eq(jiff_diesel::NullableTimestamp::from(Some(until))),
				dsl::restore_allowed_by.eq(allowed_by),
			))
			.execute(db)
			.await
			.map_err(AppError::from)?;
		Ok(until)
	}

	/// Close the restore window for a machine immediately (clears both the
	/// expiry and the recorded operator). Clearing an already-closed window is a
	/// no-op.
	// spec: BKO#allowing-a-restore
	pub async fn disallow_restore(db: &mut AsyncPgConnection, machine_id: Uuid) -> Result<()> {
		use crate::schema::machines::dsl;
		diesel::update(dsl::machines.filter(dsl::id.eq(machine_id)))
			.set((
				dsl::restore_allowed_until.eq(jiff_diesel::NullableTimestamp::from(None)),
				dsl::restore_allowed_by.eq::<Option<String>>(None),
			))
			.execute(db)
			.await
			.map_err(AppError::from)?;
		Ok(())
	}

	/// Whether this machine's restore window is currently open (set and not yet
	/// expired).
	pub fn restore_allowed(&self) -> bool {
		self.restore_allowed_until
			.is_some_and(|until| until > Timestamp::now())
	}

	/// Several machines at once, for a view that has a page of them and would
	/// otherwise ask one query per box.
	pub async fn get_many(db: &mut AsyncPgConnection, ids: &[Uuid]) -> Result<Vec<Self>> {
		use crate::schema::machines::dsl;
		if ids.is_empty() {
			return Ok(Vec::new());
		}
		dsl::machines
			.select(Self::as_select())
			.filter(dsl::id.eq_any(ids))
			.load(db)
			.await
			.map_err(AppError::from)
	}

	/// The applications running on this machine.
	pub async fn applications(
		&self,
		db: &mut AsyncPgConnection,
	) -> Result<Vec<crate::applications::Application>> {
		use crate::schema::applications::dsl;
		dsl::applications
			.select(crate::applications::Application::as_select())
			.filter(dsl::machine_id.eq(self.id))
			.filter(dsl::deleted_at.is_null())
			.load(db)
			.await
			.map_err(AppError::from)
	}

	/// The identifiers of the live applications on the machine.
	pub async fn application_ids(&self, db: &mut AsyncPgConnection) -> Result<Vec<Uuid>> {
		use crate::schema::applications::dsl;
		dsl::applications
			.select(dsl::id)
			.filter(dsl::machine_id.eq(self.id))
			.filter(dsl::deleted_at.is_null())
			.load(db)
			.await
			.map_err(AppError::from)
	}

	/// Rank the machine, and every live application on it with it: a box
	/// serves one environment and its applications share the rank. The
	/// applications take it from the machine's row by trigger, the same one
	/// that keeps any other writer from leaving the two apart.
	///
	/// A machine with nothing on it is ranked all the same, so what arrives on
	/// it later takes the rank rather than being pending. An archived machine
	/// with nothing live on it is refused (see [`Self::check_rankable`]).
	/// Open issues of the machine and of everything on it are re-evaluated
	/// against the environment they now belong to, and so are the group's own
	/// checks when its headline rank moved, `by` attributing an incident that
	/// closes as a result. Ranking a box at the rank it carries writes nothing.
	///
	/// Returns the machine as it stands once ranked.
	// spec: GRP#environments
	pub async fn set_rank(
		db: &mut AsyncPgConnection,
		machine_id: Uuid,
		rank: commons_types::server::rank::ServerRank,
		by: Option<&str>,
	) -> Result<Self> {
		use crate::schema::machines::dsl;
		use diesel_async::AsyncConnection;

		let (ranked, headline, changed) = db
			.transaction::<_, AppError, _>(async |conn| {
				// The box's row serialises this against a report adopting beside it.
				let machine = Self::get_by_id_for_update(conn, machine_id).await?;
				if machine.rank == Some(rank) {
					return Ok((machine, None, false));
				}
				machine.check_rankable(conn, rank).await?;
				let headline =
					crate::server_groups::ServerGroup::headline_rank(conn, machine.group_id)
						.await?;
				let ranked = diesel::update(dsl::machines.filter(dsl::id.eq(machine_id)))
					.set(dsl::rank.eq(rank))
					.returning(Self::as_select())
					.get_result(conn)
					.await?;
				Ok((ranked, headline, true))
			})
			.await?;
		if !changed {
			return Ok(ranked);
		}

		crate::applications::recompute_groups(db, [ranked.group_id]).await?;
		crate::issues::reevaluate_after_rank_change(
			db,
			crate::issues::Scope::Machine(machine_id),
			ranked.group_id,
			headline,
			by,
		)
		.await?;
		Ok(ranked)
	}

	/// Whether any application on the machine is live (not archived).
	pub async fn has_live_application(
		db: &mut AsyncPgConnection,
		machine_id: Uuid,
	) -> Result<bool> {
		use crate::schema::applications::dsl;

		diesel::select(diesel::dsl::exists(
			dsl::applications
				.filter(dsl::machine_id.eq(machine_id))
				.filter(dsl::deleted_at.is_null()),
		))
		.get_result(db)
		.await
		.map_err(AppError::from)
	}

	/// Refuse to move an archived machine to `rank` while nothing on it is
	/// live. Archiving a box archives everything on it, so a rank given then
	/// would describe nothing; an application restored onto it is live again,
	/// and its rank is the box's to change. The rank the box already carries
	/// is never refused, so an edit naming it changes nothing.
	pub async fn check_rankable(
		&self,
		db: &mut AsyncPgConnection,
		rank: commons_types::server::rank::ServerRank,
	) -> Result<()> {
		if self.deleted_at.is_none()
			|| self.rank == Some(rank)
			|| Self::has_live_application(db, self.id).await?
		{
			return Ok(());
		}
		Err(AppError::BadRequest(
			"an archived machine with nothing live on it has no rank to change".into(),
		))
	}

	/// The environment this machine serves: its rank, and none while it is
	/// pending or once it is archived, an archived box serving nothing.
	// spec: GRP#environments
	pub fn environment_rank(&self) -> Option<commons_types::server::rank::ServerRank> {
		if self.deleted_at.is_some() {
			return None;
		}
		self.rank
	}

	/// The environment each of `machines` serves, by the same rule as
	/// [`Self::environment_rank`], without loading the machines themselves.
	///
	/// A box serving none is absent from the map rather than present with a
	/// default.
	// spec: GRP#environments
	pub async fn environment_ranks(
		db: &mut AsyncPgConnection,
		machines: &[Uuid],
	) -> Result<std::collections::HashMap<Uuid, commons_types::server::rank::ServerRank>> {
		use crate::schema::machines::dsl;

		if machines.is_empty() {
			return Ok(std::collections::HashMap::new());
		}
		let rows: Vec<(Uuid, commons_types::server::rank::ServerRank)> = dsl::machines
			.select((dsl::id, dsl::rank.assume_not_null()))
			.filter(dsl::id.eq_any(machines))
			.filter(dsl::rank.is_not_null())
			.filter(dsl::deleted_at.is_null())
			.load(db)
			.await
			.map_err(AppError::from)?;
		Ok(rows.into_iter().collect())
	}

	/// This machine's tags over its group's, so a check filed against a
	/// machine is graded by policy against the tags of its own target rather
	/// than against some application that happens to run on it.
	///
	/// An application's type is not among them: it is not a property of a box.
	// spec: FLT#record-fields
	pub async fn tags_merged_with_group(&self, db: &mut AsyncPgConnection) -> Result<TagMap> {
		let Some(gid) = self.group_id else {
			return Ok(self.tags.clone());
		};
		let group = crate::server_groups::ServerGroup::get_by_id(db, gid).await?;
		Ok(self.tags.merged_with(&group.tags))
	}

	/// Archive a machine and, with it, the applications on it — a box going
	/// away takes its workloads with it. Archival is not deletion: the records
	/// and their history remain.
	///
	/// Releases the box's identity: the device is unbound and its credentials
	/// revoked, so a machine coming back has to come back through enrolment.
	/// Idempotent.
	// spec: FLT#archival
	pub async fn archive(db: &mut AsyncPgConnection, machine_id: Uuid) -> Result<()> {
		use diesel_async::AsyncConnection;

		let (group_id, headline) = db
			.transaction::<_, AppError, _>(async |conn| {
				let machine = Self::get_by_id_for_update(conn, machine_id).await?;
				let headline =
					crate::server_groups::ServerGroup::headline_rank(conn, machine.group_id)
						.await?;
				if machine.deleted_at.is_some() {
					return Ok((machine.group_id, headline));
				}

				if let Some(device_id) = machine.device_id {
					crate::devices::Device::revoke(conn, device_id, "machine archived").await?;
				}

				let now = jiff_diesel::Timestamp::from(Timestamp::now());
				diesel::update(crate::schema::machines::table)
					.filter(crate::schema::machines::id.eq(machine_id))
					.set((
						crate::schema::machines::deleted_at.eq(Some(now)),
						crate::schema::machines::device_id.eq(None::<Uuid>),
						crate::schema::machines::registered_at.eq(None::<jiff_diesel::Timestamp>),
					))
					.execute(conn)
					.await?;
				diesel::update(crate::schema::applications::table)
					.filter(crate::schema::applications::machine_id.eq(machine_id))
					.filter(crate::schema::applications::deleted_at.is_null())
					.set(crate::schema::applications::deleted_at.eq(Some(now)))
					.execute(conn)
					.await?;
				Ok((machine.group_id, headline))
			})
			.await?;
		// The group's own checks follow its headline environment, which may have
		// been this box's.
		crate::issues::reevaluate_after_headline_change(db, group_id, headline).await
	}

	/// Bring an archived machine back into the live fleet.
	///
	/// The box comes back as it was archived, at the rank it kept, but not
	/// enrolled: archival released its identity, so it has to be enrolled
	/// again. The applications archived with it stay archived and are restored
	/// one at a time, each coming back at the box's rank. A box in an archived
	/// group is refused: the group is restored first. Idempotent.
	// spec: FLT#archival
	pub async fn restore(db: &mut AsyncPgConnection, machine_id: Uuid) -> Result<()> {
		use diesel_async::AsyncConnection;

		let (group_id, headline) = db
			.transaction::<_, AppError, _>(async |conn| {
				let machine = Self::get_by_id_for_update(conn, machine_id).await?;
				if machine.deleted_at.is_some()
					&& let Some(group_id) = machine.group_id
				{
					let group =
						crate::server_groups::ServerGroup::get_by_id(conn, group_id).await?;
					if group.deleted_at.is_some() {
						return Err(AppError::Conflict(format!(
							"group \"{}\" is archived; restore it before its machines",
							group.name
						)));
					}
				}
				let headline =
					crate::server_groups::ServerGroup::headline_rank(conn, machine.group_id)
						.await?;
				if machine.deleted_at.is_some() {
					diesel::update(crate::schema::machines::table)
						.filter(crate::schema::machines::id.eq(machine_id))
						.set(crate::schema::machines::deleted_at.eq(None::<jiff_diesel::Timestamp>))
						.execute(conn)
						.await?;
				}
				Ok((machine.group_id, headline))
			})
			.await?;
		// A box serving an environment again can change the group's headline.
		crate::issues::reevaluate_after_headline_change(db, group_id, headline).await
	}
}
