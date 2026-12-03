//! Detections over WAL archives: stalled, gap, reconcile and pending.
//!
//! Each is one check per machine, whose instances are the machine's archives,
//! keyed by system identifier and labelled with the base backup type, so an
//! operator configures each once for the fleet (see BKJ "Alerting"). All four
//! default to a warning that does not escalate, as every backup signal does.

use std::collections::{HashMap, HashSet};

use commons_errors::Result;
use commons_types::{backup::ArchiveState, status::CheckResult};
use diesel::prelude::*;
use diesel_async::{AsyncPgConnection, RunQueryDsl};
use jiff::{SignedDuration, Timestamp};
use uuid::Uuid;

use crate::{
	backup::{
		refs,
		staleness::label_list,
		wal::{Gap, SwitchSettings, WalArchive, WalArchiveSpan, barman::SegmentName},
	},
	issues::{CheckInstance, CheckOutcome, InstancedCheckFiling, Scope, file_check_instances},
	machines::Machine,
};

/// How long a covered cluster may report itself not ready, or waiting on a
/// restart, before it is raised as pending.
// spec: BKJ#wal-archive-signals
const PENDING_AFTER: SignedDuration = SignedDuration::from_hours(24);

/// How long a cluster's last report stands behind a stall.
///
/// A stall is read from the positions a cluster reports, so a machine that has
/// stopped reporting has nothing to show one with: its archive stays current,
/// since only a later push retires it, and the stall would otherwise be raised
/// for as long as the machine is away. Past this the stall gives way to
/// staleness, the signal for a machine that is not reporting at all.
// spec: BKJ#wal-archive-signals
const STALL_REPORT_STANDS_FOR: SignedDuration = crate::backup::wal::STALL_AFTER;

/// The checks this sweep files, each with whether an instance of it is
/// degraded and the detail it carries.
struct Findings {
	stalled: Vec<CheckInstance>,
	gap: Vec<CheckInstance>,
	reconcile: Vec<CheckInstance>,
	pending: Vec<CheckInstance>,
}

fn instance(archive: &WalArchive, degraded: bool, detail: serde_json::Value) -> CheckInstance {
	CheckInstance {
		key: archive.system_identifier.clone(),
		label: Some(format!(
			"{} cluster {}",
			archive.base_type, archive.system_identifier
		)),
		observed: if degraded {
			CheckResult::Failed
		} else {
			CheckResult::Passed
		},
		detail: Some(detail),
	}
}

/// Whether the inspection taken since the cluster reported the segment it last
/// archived finds that segment missing. No verdict comes from an inspection
/// older than the report it would contradict.
///
/// The report is what the verdict is measured against, not the moment the
/// cluster archived the segment: an upload that was retried lands between the
/// two, so an inspection in that window is listing an archive the report has
/// not caught up with and contradicts nothing.
// spec: BKJ#wal-archive-signals
fn reported_segment_missing(
	a: &WalArchive,
	spans: &[WalArchiveSpan],
	oldest_replay_segment: Option<u64>,
) -> bool {
	let (Some(inspected), Some(segment)) = (a.inspected_at, a.segment(&a.last_archived_segment))
	else {
		return false;
	};
	if inspected <= a.last_reported_at {
		return false;
	}
	let size = a.size();
	let Some(at) = size.segment_number(segment) else {
		return false;
	};
	// A segment archived before the oldest retained base backup's replay start
	// restores nothing and is deleted by retention, and an archive with no
	// retained base backup holds none that restores anything.
	if oldest_replay_segment.is_none_or(|oldest| at < oldest) {
		return false;
	}
	!spans.iter().any(|s| {
		let (Ok(first), Ok(last)) = (
			s.first_segment.parse::<SegmentName>(),
			s.last_segment.parse::<SegmentName>(),
		) else {
			return false;
		};
		i64::from(segment.timeline.get()) == s.timeline
			&& size.segment_number(first).is_some_and(|n| n <= at)
			&& size.segment_number(last).is_some_and(|n| at <= n)
	})
}

/// A current archive as the sweep reads it: its record and the uncovered gap
/// its latest inspection found. The rest of the analysis grows with the
/// archive's gaps and recoverable ranges and no detection reads it, so the
/// sweep, which runs every minute, leaves it in the database.
struct Swept {
	archive: WalArchive,
	uncovered_gap: Option<Gap>,
	oldest_replay_segment: Option<u64>,
}

/// Every archive a machine still reports, in one query. An archive that
/// stopped being reported is kept as long as anything it holds is retained,
/// which is up to the group's whole retention, so the sweep reads only the
/// current ones rather than every archive ever reported.
///
/// An uncovered gap stored in a shape this build cannot read counts as none,
/// until the next inspection rewrites it.
async fn current_archives(db: &mut AsyncPgConnection) -> Result<Vec<Swept>> {
	use crate::schema::{server_group_backup_config as cfg, wal_archives::dsl};
	// Detection runs only for a group whose backup configuration is ready, as
	// every backup signal does: a switch left on for the fleet would otherwise
	// raise pending against every machine in a group with nowhere to archive.
	// A machine in a group that stops being ready has its findings cleared
	// with those of any machine whose archives are no longer swept.
	let rows: Vec<(
		WalArchive,
		Option<serde_json::Value>,
		Option<serde_json::Value>,
	)> = dsl::wal_archives
		.filter(dsl::current)
		.filter(
			dsl::group_id.eq_any(
				cfg::table
					.filter(cfg::status.eq("ready"))
					.select(cfg::group_id),
			),
		)
		.order((dsl::group_id, dsl::machine_id, dsl::system_identifier))
		.select((
			WalArchive::as_select(),
			dsl::analysis.retrieve_as_object("uncovered_gap"),
			dsl::analysis.retrieve_as_object("oldest_replay_segment"),
		))
		.load(db)
		.await?;
	Ok(rows
		.into_iter()
		.map(|(archive, gap, oldest)| Swept {
			archive,
			uncovered_gap: gap.and_then(|v| serde_json::from_value(v).ok()),
			oldest_replay_segment: oldest.and_then(|v| v.as_u64()),
		})
		.collect())
}

/// Run the WAL archive detections over every machine with an archive in a
/// group whose backup configuration is ready.
///
/// The archives, their spans, the machines, the switch and the open checks are
/// each read once for the fleet and looked up per machine, since the sweep
/// runs every minute; only the filing goes machine by machine.
// spec: BKJ#detection
pub async fn sweep(db: &mut AsyncPgConnection) -> Result<usize> {
	let now = Timestamp::now();
	let views = current_archives(db).await?;
	// Only the reconcile check reads spans, and only for an inspected archive
	// its cluster reports archiving to.
	let ids: Vec<Uuid> = views
		.iter()
		.map(|v| &v.archive)
		.filter(|a| a.state() == ArchiveState::Archiving && a.inspected_at.is_some())
		.map(|a| a.id)
		.collect();
	let mut spans = WalArchiveSpan::for_archives(db, &ids).await?;
	let mut by_machine: HashMap<Uuid, Vec<Swept>> = HashMap::new();
	let mut order = Vec::new();
	for v in views {
		by_machine
			.entry(v.archive.machine_id)
			.or_insert_with(|| {
				order.push(v.archive.machine_id);
				Vec::new()
			})
			.push(v);
	}
	// Machines whose archives are no longer current still need their open
	// findings cleared.
	let mut held = open_wal_checks(db).await?;
	for &machine_id in held.keys() {
		if let std::collections::hash_map::Entry::Vacant(e) = by_machine.entry(machine_id) {
			order.push(machine_id);
			e.insert(Vec::new());
		}
	}

	let machines: HashMap<Uuid, Machine> = Machine::get_many(db, &order)
		.await?
		.into_iter()
		.map(|m| (m.id, m))
		.collect();
	let groups: Vec<Uuid> = {
		let set: HashSet<Uuid> = machines.values().filter_map(|m| m.group_id).collect();
		set.into_iter().collect()
	};
	let switches = SwitchSettings::load(db, &groups, &order).await?;

	let mut filed = 0;
	for machine_id in order {
		let views = by_machine.remove(&machine_id).unwrap_or_default();
		// A machine deleted since its archives were read took them and its
		// checks with it, so there is nothing left to file or clear.
		let Some(machine) = machines.get(&machine_id) else {
			continue;
		};
		let switch = switches.resolve(machine_id, machine.group_id);
		let held = held.remove(&machine_id).unwrap_or_default();

		let mut f = Findings {
			stalled: Vec::new(),
			gap: Vec::new(),
			reconcile: Vec::new(),
			pending: Vec::new(),
		};
		for view in &views {
			let a = &view.archive;
			let state = a.state();
			if state == ArchiveState::Archiving {
				let reporting = now.duration_since(a.last_reported_at) <= STALL_REPORT_STANDS_FOR;
				f.stalled.push(instance(
					a,
					a.stalled_since.is_some() && reporting,
					serde_json::json!({
						"base_type": a.base_type.to_string(),
						"stalled_since": a.stalled_since.map(|t| t.to_string()),
						"last_archived_segment": a.last_archived_segment,
						"last_archived_at": a.last_archived_at.map(|t| t.to_string()),
						"writing_segment": a.writing_segment,
						"last_reported_at": a.last_reported_at.to_string(),
					}),
				));
				let own_spans = spans.remove(&a.id).unwrap_or_default();
				if a.inspected_at.is_some() {
					f.reconcile.push(instance(
						a,
						reported_segment_missing(a, &own_spans, view.oldest_replay_segment),
						serde_json::json!({
							"base_type": a.base_type.to_string(),
							"last_archived_segment": a.last_archived_segment,
							"inspected_at": a.inspected_at.map(|t| t.to_string()),
						}),
					));
				}
			}
			if a.inspected_at.is_some() {
				let gap = view.uncovered_gap.as_ref();
				f.gap.push(instance(
					a,
					gap.is_some(),
					serde_json::json!({
						"base_type": a.base_type.to_string(),
						"gap_from": gap.map(|g| g.from.to_string()),
						"gap_to": gap.map(|g| g.to.to_string()),
						"timeline": gap.map(|g| g.timeline),
					}),
				));
			}
			if switch.enabled {
				let waiting =
					matches!(state, ArchiveState::NotReady | ArchiveState::WaitingRestart)
						&& now.duration_since(a.state_since) > PENDING_AFTER;
				f.pending.push(instance(
					a,
					waiting,
					serde_json::json!({
						"base_type": a.base_type.to_string(),
						"state": a.state,
						"since": a.state_since.to_string(),
						"reason": a.not_ready_reason,
					}),
				));
			}
		}

		let name = machine.name.clone();
		for (check, doc, instances, text) in [
			(
				refs::WAL_STALLED,
				refs::WAL_STALLED_DOC,
				f.stalled,
				("is archiving WAL again", "has stopped archiving WAL for"),
			),
			(
				refs::WAL_GAP,
				refs::WAL_GAP_DOC,
				f.gap,
				(
					"has a base backup after every WAL archive gap",
					"has a WAL archive gap no base backup follows for",
				),
			),
			(
				refs::WAL_RECONCILE,
				refs::WAL_RECONCILE_DOC,
				f.reconcile,
				(
					"has WAL archives holding what it reported",
					"reported archiving WAL its archive does not hold for",
				),
			),
			(
				refs::WAL_PENDING,
				refs::WAL_PENDING_DOC,
				f.pending,
				(
					"is archiving WAL where it is switched on",
					"has WAL archiving switched on but not started for",
				),
			),
		] {
			let degraded = instances.iter().any(|i| i.observed != CheckResult::Passed);
			if !degraded && !held.contains(check) {
				continue;
			}
			let (recovered, raised) = text;
			let name = name.clone();
			file_check_instances(
				db,
				InstancedCheckFiling {
					source: crate::statuses::CANOPY_SOURCE,
					scope: Scope::Machine(machine_id),
					device_id: machine.device_id,
					check,
					title: None,
					detail: None,
					outcome: CheckOutcome::Instances(instances),
					default_ceiling: CheckResult::Warning,
					default_escalates: false,
					documentation: Some(doc),
				},
				&|graded| match graded.degraded().as_slice() {
					[] => format!("Machine {name} {recovered}"),
					many => format!("Machine {name} {raised} {}", label_list(many)),
				},
			)
			.await?;
			filed += 1;
		}
	}
	Ok(filed)
}

/// The WAL archive checks open on each machine with any open, in one query
/// for the fleet.
async fn open_wal_checks(
	db: &mut AsyncPgConnection,
) -> Result<HashMap<Uuid, HashSet<&'static str>>> {
	use crate::schema::issues::dsl;
	let rows: Vec<(Option<Uuid>, String)> = dsl::issues
		.select((dsl::machine_id, dsl::ref_))
		.filter(dsl::machine_id.is_not_null())
		.filter(dsl::source.eq(refs::CANOPY_SOURCE))
		.filter(dsl::ref_.eq_any(refs::WAL_CHECKS))
		.filter(dsl::active.eq(true))
		.filter(dsl::resolved_at.is_null())
		.load(db)
		.await?;
	let mut out: HashMap<Uuid, HashSet<&'static str>> = HashMap::new();
	for (machine_id, open) in rows {
		let Some(machine_id) = machine_id else {
			continue;
		};
		let checks = out.entry(machine_id).or_default();
		checks.extend(refs::WAL_CHECKS.into_iter().filter(|c| *c == open));
	}
	Ok(out)
}
