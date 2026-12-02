//! Detections over WAL archives: stalled, gap, reconcile and pending.
//!
//! Each is one check per machine, whose instances are the machine's archives,
//! keyed by system identifier and labelled with the base backup type, so an
//! operator configures each once for the fleet (see BKJ "Alerting"). All four
//! default to a warning that does not escalate, as every backup signal does.

use std::collections::HashMap;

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
		wal::{ArchiveView, WalArchive, WalArchivingSwitch, barman::SegmentName},
	},
	issues::{CheckInstance, CheckOutcome, InstancedCheckFiling, Scope, file_check_instances},
};

/// How long a covered cluster may report itself not ready, or waiting on a
/// restart, before it is raised as pending.
// spec: BKJ#detection
const PENDING_AFTER: SignedDuration = SignedDuration::from_hours(24);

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
	view: &ArchiveView,
	spans: &[crate::backup::wal::WalArchiveSpan],
) -> bool {
	let a = &view.archive;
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

/// Run the WAL archive detections over every machine with an archive.
// spec: BKJ#detection
pub async fn sweep(db: &mut AsyncPgConnection) -> Result<usize> {
	let now = Timestamp::now();
	let archives: Vec<WalArchive> = WalArchive::list_current(db).await?;
	let mut by_machine: HashMap<Uuid, Vec<WalArchive>> = HashMap::new();
	let mut order = Vec::new();
	for a in archives {
		by_machine
			.entry(a.machine_id)
			.or_insert_with(|| {
				order.push(a.machine_id);
				Vec::new()
			})
			.push(a);
	}
	// Machines whose archives are no longer current still need their open
	// findings cleared.
	for machine_id in open_wal_checks(db).await? {
		if let std::collections::hash_map::Entry::Vacant(e) = by_machine.entry(machine_id) {
			order.push(machine_id);
			e.insert(Vec::new());
		}
	}

	let mut filed = 0;
	for machine_id in order {
		let archives = by_machine.remove(&machine_id).unwrap_or_default();
		let machine = crate::machines::Machine::get_by_id(db, machine_id).await?;
		let switch = WalArchivingSwitch::resolve(db, machine_id, machine.group_id).await?;
		let ids: Vec<Uuid> = archives.iter().map(|a| a.id).collect();
		let mut spans = crate::backup::wal::WalArchiveSpan::for_archives(db, &ids).await?;
		let views = ArchiveView::of(db, archives).await?;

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
				f.stalled.push(instance(
					a,
					a.stalled_since.is_some(),
					serde_json::json!({
						"base_type": a.base_type.to_string(),
						"stalled_since": a.stalled_since.map(|t| t.to_string()),
						"last_archived_segment": a.last_archived_segment,
						"last_archived_at": a.last_archived_at.map(|t| t.to_string()),
						"writing_segment": a.writing_segment,
					}),
				));
				let own_spans = spans.remove(&a.id).unwrap_or_default();
				if a.inspected_at.is_some() {
					f.reconcile.push(instance(
						a,
						reported_segment_missing(view, &own_spans),
						serde_json::json!({
							"base_type": a.base_type.to_string(),
							"last_archived_segment": a.last_archived_segment,
							"inspected_at": a.inspected_at.map(|t| t.to_string()),
						}),
					));
				}
			}
			if a.inspected_at.is_some() {
				let gap = view.analysis.uncovered_gap.as_ref();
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
		let held = held_wal_checks(db, machine_id).await?;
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

/// The WAL archive checks open on a machine.
async fn held_wal_checks(
	db: &mut AsyncPgConnection,
	machine_id: Uuid,
) -> Result<std::collections::HashSet<&'static str>> {
	use crate::schema::issues::dsl;
	let refs_open: Vec<String> = dsl::issues
		.select(dsl::ref_)
		.filter(dsl::machine_id.eq(machine_id))
		.filter(dsl::source.eq(refs::CANOPY_SOURCE))
		.filter(dsl::ref_.eq_any(refs::WAL_CHECKS))
		.filter(dsl::active.eq(true))
		.filter(dsl::resolved_at.is_null())
		.load(db)
		.await?;
	Ok(refs::WAL_CHECKS
		.into_iter()
		.filter(|c| refs_open.iter().any(|r| r == c))
		.collect())
}

/// Machines with any WAL archive check open.
async fn open_wal_checks(db: &mut AsyncPgConnection) -> Result<Vec<Uuid>> {
	use crate::schema::issues::dsl;
	let rows: Vec<Option<Uuid>> = dsl::issues
		.select(dsl::machine_id)
		.filter(dsl::machine_id.is_not_null())
		.filter(dsl::source.eq(refs::CANOPY_SOURCE))
		.filter(dsl::ref_.eq_any(refs::WAL_CHECKS))
		.filter(dsl::active.eq(true))
		.filter(dsl::resolved_at.is_null())
		.distinct()
		.load(db)
		.await?;
	Ok(rows.into_iter().flatten().collect())
}
