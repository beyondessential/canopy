//! WAL archiving, as an operator sees and sets it: the switch at each layer,
//! each machine's archives with what inspection found in them, and the
//! archiving schedule chain's layers.
// spec: BKO#wal-archiving
// spec: BKO#while-wal-is-archived

use std::collections::{BTreeSet, HashMap, HashSet};

use axum::Json;
use axum::extract::State;
use canopy_utoipa_axum::{router::OpenApiRouter, routes};
use commons_errors::{AppError, ProblemDetailsSchema, Result};
use commons_servers::{
	audit::Audit,
	tailscale_auth::{TailscaleAdmin, TailscaleUser},
};
use commons_types::{
	Uuid,
	backup::{
		ArchiveState, BackupType, ScheduleChain,
		schedule::{EffectiveSchedule, Schedule, ScheduleLayer},
	},
};
use database::{
	MachineBackupCapability,
	audit::{Action, Record, RecordKind},
	backup::{
		schedules::{self, ARCHIVING_FLEET_DEFAULT, ArchivingSchedule, LayerKey, ScheduleBook},
		wal::{
			ArchiveView, EffectiveSwitch, Naming, SwitchLayer, SwitchSettings, WalArchive,
			WalArchivingSwitch, storage_ready,
		},
	},
	machines::Machine,
};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::state::AppState;

pub fn routes() -> OpenApiRouter<AppState> {
	OpenApiRouter::new()
		.routes(routes!(read_only, silent, needs(Backups: Read): view))
		.routes(
			routes!(danger(unprotects), audit(WalArchivingSet), needs(Backups: Write): set_switch),
		)
		.routes(routes!(read_only, silent, needs(Backups: Read): schedules))
		.routes(routes!(write, silent, needs(Backups: Write): set_schedule))
		.routes(routes!(write, silent, needs(Backups: Write): clear_schedule))
}

/// Which layer an operator is addressing: the fleet default, a group, or a
/// machine. The group layer needs `server_group_id` and the machine layer
/// `machine_id`.
#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
pub struct LayerArgs {
	/// The layer addressed: `fleet`, `group` or `machine`.
	pub layer: ScheduleLayer,
	/// The group whose layer to change, for the `group` layer; ignored at
	/// the others.
	pub server_group_id: Option<Uuid>,
	/// The machine whose layer to change, for the `machine` layer; ignored at
	/// the others.
	pub machine_id: Option<Uuid>,
}

impl LayerArgs {
	fn key(self) -> Result<LayerKey> {
		match (self.layer, self.server_group_id, self.machine_id) {
			(ScheduleLayer::Fleet, _, _) => Ok(LayerKey::Fleet),
			(ScheduleLayer::Group, Some(g), _) => Ok(LayerKey::Group(g)),
			(ScheduleLayer::Machine, _, Some(m)) => Ok(LayerKey::Machine(m)),
			_ => Err(AppError::BadRequest(
				"the group layer needs a server_group_id and the machine layer a machine_id".into(),
			)),
		}
	}

	fn switch(self) -> Result<SwitchLayer> {
		Ok(match self.key()? {
			LayerKey::Fleet => SwitchLayer::Fleet,
			LayerKey::Group(g) => SwitchLayer::Group(g),
			LayerKey::Machine(m) => SwitchLayer::Machine(m),
		})
	}
}

/// One layer's setting of the switch, and who set it when.
#[derive(Debug, Serialize, ToSchema)]
pub struct SwitchSetting {
	/// Whether this layer switches archiving on or off for what it covers.
	pub enabled: bool,
	/// The login of the operator who last set the layer, when known.
	pub set_by: Option<String>,
	/// When the layer was last set.
	#[schema(value_type = String, format = DateTime)]
	pub set_at: Timestamp,
}

impl From<WalArchivingSwitch> for SwitchSetting {
	fn from(row: WalArchivingSwitch) -> Self {
		Self {
			enabled: row.enabled,
			set_by: row.set_by,
			set_at: row.set_at,
		}
	}
}

/// One archive on a machine, as the operator sees it.
#[derive(Debug, Serialize, ToSchema)]
pub struct ArchiveRow {
	#[serde(flatten)]
	pub view: ArchiveView,
	/// Whether Canopy currently names the cluster to archive.
	pub named: bool,
	/// Why a current cluster is not named while the switch is on: it reports
	/// itself not ready, or the machine does not take part in its base backup
	/// type.
	pub not_named_because: Option<String>,
}

/// A machine's switch and archives.
#[derive(Debug, Serialize, ToSchema)]
pub struct MachineArchiving {
	/// The machine the row is for, which `machine_id` names to set the
	/// machine's own layer of the switch or of an archiving schedule.
	pub machine_id: Uuid,
	/// The machine's name, as the view labels the row.
	pub machine_name: String,
	/// The machine's own setting, when it has one.
	pub setting: Option<SwitchSetting>,
	/// The switch as it stands for the machine, and the layer it comes from.
	pub effective: EffectiveSwitch,
	/// Whether the machine reports any cluster able to archive, which a machine
	/// setting of on needs.
	pub can_archive: bool,
	/// Every archive of the machine, current first.
	pub archives: Vec<ArchiveRow>,
}

/// The switch's layers and the machines they reach.
#[derive(Debug, Serialize, ToSchema)]
pub struct WalArchivingView {
	/// The fleet-wide default; null when unset, which is off.
	pub fleet: Option<SwitchSetting>,
	/// The setting of the group addressed, or of the machine's group when a
	/// machine is; null when it has none.
	pub group: Option<SwitchSetting>,
	/// The machine addressed alone, or each of the group's machines; empty
	/// when only the fleet layer is asked for.
	pub machines: Vec<MachineArchiving>,
}

/// Which machines to show: one machine, a group's, or none (the fleet layer
/// alone).
#[derive(Debug, Deserialize, ToSchema)]
pub struct ViewArgs {
	/// The group whose machines and setting to show.
	pub server_group_id: Option<Uuid>,
	/// The machine to show alone, with its group's setting. It is shown alone
	/// even when `server_group_id` is also given.
	pub machine_id: Option<Uuid>,
}

/// One machine's row of the view, from what [`view`] read for every machine at
/// once: the switch's settings, the machine's enabled backup types, whether
/// its group's storage is ready, and its archives with their analyses.
fn machine_archiving(
	machine: Machine,
	switches: &SwitchSettings,
	enabled_types: HashSet<BackupType>,
	storage_ready: bool,
	archives: Vec<ArchiveView>,
) -> MachineArchiving {
	let setting = switches
		.get(SwitchLayer::Machine(machine.id))
		.cloned()
		.map(SwitchSetting::from);
	let effective = switches.resolve(machine.id, machine.group_id);
	let can_archive = archives
		.iter()
		.any(|v| v.archive.current && v.archive.state() != ArchiveState::NotReady);
	let naming = machine
		.group_id
		.filter(|_| storage_ready)
		.map(|group_id| Naming {
			group_id,
			switch_on: effective.enabled,
			enabled_types: enabled_types.clone(),
		});
	let rows = archives
		.into_iter()
		.map(|view| {
			let a = &view.archive;
			let named = naming.as_ref().is_some_and(|n| n.names(a));
			let not_named_because = (effective.enabled && a.current && !named).then(|| {
				if a.state() == ArchiveState::NotReady {
					"not ready".to_string()
				} else if !enabled_types.contains(&a.base_type) {
					format!("{} backups are off for this machine", a.base_type)
				} else if machine.group_id.is_none() {
					"the machine is in no group".to_string()
				} else {
					"the group's backup storage is not ready".to_string()
				}
			});
			ArchiveRow {
				named,
				not_named_because,
				view,
			}
		})
		.collect();
	MachineArchiving {
		machine_id: machine.id,
		machine_name: machine.name,
		setting,
		effective,
		can_archive,
		archives: rows,
	}
}

/// The WAL archiving switch at each layer, and the machines it reaches with
/// their archives.
///
/// For a machine, that machine alone with its group's and the fleet's
/// settings; for a group, each of its machines; with neither, the fleet
/// setting alone.
#[utoipa::path(
	post,
	path = "/view",
	operation_id = "wal_archiving_view",
	tag = "wal_archiving",
	security(("tailscale-user" = [])),
	request_body = ViewArgs,
	responses((status = 200, body = WalArchivingView)),
)]
pub async fn view(
	State(state): State<AppState>,
	_user: TailscaleUser,
	Json(args): Json<ViewArgs>,
) -> Result<Json<WalArchivingView>> {
	let mut conn = state.db.get().await?;
	let machines = match (args.machine_id, args.server_group_id) {
		(Some(id), _) => vec![Machine::get_by_id(&mut conn, id).await?],
		(None, Some(group)) => Machine::list_for_group(&mut conn, group).await?,
		(None, None) => Vec::new(),
	};
	let group_id = args
		.server_group_id
		.or_else(|| machines.first().and_then(|m| m.group_id));

	// Everything a machine's row needs is read for all the machines at once,
	// so a group's page costs the same few queries however many machines it
	// has.
	let machine_ids: Vec<Uuid> = machines.iter().map(|m| m.id).collect();
	let machine_groups: BTreeSet<Uuid> = machines.iter().filter_map(|m| m.group_id).collect();
	let groups: Vec<Uuid> = machine_groups.iter().copied().chain(group_id).collect();
	let switches = SwitchSettings::load(&mut conn, &groups, &machine_ids).await?;
	let mut ready = HashSet::new();
	for &g in &machine_groups {
		if storage_ready(&mut conn, g).await? {
			ready.insert(g);
		}
	}
	let mut enabled_types: HashMap<Uuid, HashSet<BackupType>> = HashMap::new();
	for cap in MachineBackupCapability::list_for_machines(&mut conn, &machine_ids).await? {
		if cap.enabled {
			enabled_types
				.entry(cap.machine_id)
				.or_default()
				.insert(cap.r#type);
		}
	}
	let mut archives: HashMap<Uuid, Vec<ArchiveView>> = HashMap::new();
	for view in ArchiveView::list_for_machines(&mut conn, &machine_ids).await? {
		archives
			.entry(view.archive.machine_id)
			.or_default()
			.push(view);
	}

	Ok(Json(WalArchivingView {
		fleet: switches
			.get(SwitchLayer::Fleet)
			.cloned()
			.map(SwitchSetting::from),
		group: group_id
			.and_then(|g| switches.get(SwitchLayer::Group(g)))
			.cloned()
			.map(SwitchSetting::from),
		machines: machines
			.into_iter()
			.map(|machine| {
				let id = machine.id;
				let storage_ready = machine.group_id.is_some_and(|g| ready.contains(&g));
				machine_archiving(
					machine,
					&switches,
					enabled_types.remove(&id).unwrap_or_default(),
					storage_ready,
					archives.remove(&id).unwrap_or_default(),
				)
			})
			.collect(),
	}))
}

/// Set or clear one layer of the switch.
#[derive(Debug, Deserialize, ToSchema)]
pub struct SetSwitchArgs {
	#[serde(flatten)]
	pub layer: LayerArgs,
	/// On or off; absent clears the layer, falling back to the next.
	pub enabled: Option<bool>,
}

/// Set or clear one layer of the WAL archiving switch.
///
/// A machine setting of on is refused with 409 for a machine that reports no
/// postgres cluster able to archive.
#[utoipa::path(
	post,
	path = "/set_switch",
	operation_id = "wal_archiving_set_switch",
	tag = "wal_archiving",
	security(("tailscale-admin" = [])),
	request_body = SetSwitchArgs,
	responses(
		(status = 200),
		(status = 400, body = ProblemDetailsSchema),
		(status = 409, body = ProblemDetailsSchema),
	),
)]
pub async fn set_switch(
	audit: Audit,
	TailscaleAdmin(admin): TailscaleAdmin,
	Json(args): Json<SetSwitchArgs>,
) -> Result<Json<()>> {
	let layer = args.layer.switch()?;
	let mut conn = audit.begin().await?;
	let before = WalArchivingSwitch::get(&mut conn, layer)
		.await?
		.map(|row| row.enabled);
	if before == args.enabled {
		audit.unchanged();
		return Ok(Json(()));
	}
	match args.enabled {
		Some(enabled) => {
			WalArchivingSwitch::set(&mut conn, layer, enabled, Some(&admin.login)).await?;
		}
		None => {
			WalArchivingSwitch::clear(&mut conn, layer).await?;
		}
	}
	let (group, machine) = match layer {
		SwitchLayer::Fleet => (None, None),
		SwitchLayer::Group(g) => (Some(Record::group(&mut conn, g).await?), None),
		SwitchLayer::Machine(m) => {
			let machine = Machine::get_by_id(&mut conn, m).await?;
			let group = match machine.group_id {
				Some(g) => Some(Record::group(&mut conn, g).await?),
				None => None,
			};
			(
				group,
				Some(Record::new(RecordKind::Machine, machine.id, machine.name)),
			)
		}
	};
	conn.record(Action::WalArchivingSet {
		group,
		machine,
		layer: layer.kind().to_string(),
		enabled: args.enabled,
	})
	.await?;
	Ok(Json(()))
}

/// One type's archiving schedule at each layer, and what a machine follows.
#[derive(Debug, Serialize, ToSchema)]
pub struct ArchivingScheduleView {
	/// The base backup type the schedule is for.
	#[serde(rename = "type")]
	#[schema(value_type = String)]
	pub r#type: BackupType,
	/// The fleet layer: its own setting, or weekly when it has none.
	pub fleet: Schedule,
	/// Whether the fleet layer is set rather than weekly by default.
	pub fleet_set: bool,
	/// The group's override, when a group is addressed and it has one.
	pub group: Option<Schedule>,
	/// The machine's override, when a machine is addressed and it has one.
	pub machine: Option<Schedule>,
	/// What the addressed group or machine's archiving chain resolves to.
	pub effective: Schedule,
	/// The layer `effective` comes from, which the view names beside it.
	pub effective_layer: Option<ScheduleLayer>,
	/// For a machine: what it follows for the type now, and from which chain.
	pub follows: Option<EffectiveSchedule>,
}

/// List each backup type's archiving schedule, at every layer.
///
/// The types listed are those with a fleet layer set or an archive reported
/// anywhere for the fleet view, a group's declared types for a group, and a
/// machine's own capabilities for a machine. Each carries what every layer
/// holds, what they resolve to, and, for a machine, the schedule it follows
/// now, which is the ordinary one until every cluster of the type archives.
#[utoipa::path(
	post,
	path = "/schedules",
	operation_id = "wal_archiving_schedules",
	tag = "wal_archiving",
	security(("tailscale-user" = [])),
	request_body = ViewArgs,
	responses((status = 200, body = Vec<ArchivingScheduleView>)),
)]
pub async fn schedules(
	State(state): State<AppState>,
	_user: TailscaleUser,
	Json(args): Json<ViewArgs>,
) -> Result<Json<Vec<ArchivingScheduleView>>> {
	let mut conn = state.db.get().await?;
	let machine = match args.machine_id {
		Some(id) => Some(Machine::get_by_id(&mut conn, id).await?),
		None => None,
	};
	let group_id = args
		.server_group_id
		.or_else(|| machine.as_ref().and_then(|m| m.group_id));
	let group_ids: Vec<Uuid> = group_id.into_iter().collect();
	let machine_ids: Vec<Uuid> = machine.iter().map(|m| m.id).collect();

	// Every archiving layer in scope, read once for all the types rather than
	// once per type and layer. With neither a group nor a machine addressed
	// this is the fleet layer alone.
	let mut layers: HashMap<(LayerKey, BackupType), Schedule> = HashMap::new();
	for row in ArchivingSchedule::list(&mut conn, Some(&group_ids), Some(&machine_ids)).await? {
		layers
			.entry((row.key(), row.r#type.clone()))
			.or_insert_with(|| row.schedule());
	}

	let mut types: Vec<BackupType> = match (&machine, group_id) {
		(Some(m), _) => MachineBackupCapability::list_for_machine(&mut conn, m.id)
			.await?
			.into_iter()
			.map(|c| c.r#type)
			.collect(),
		(None, Some(g)) => MachineBackupCapability::declared_types_for_group(&mut conn, g).await?,
		(None, None) => {
			let mut t: Vec<BackupType> = layers.keys().map(|(_, ty)| ty.clone()).collect();
			t.extend(WalArchive::base_types(&mut conn).await?);
			t
		}
	};
	types.sort_by(|a, b| a.as_str().cmp(b.as_str()));
	types.dedup();

	let book = ScheduleBook::load(&mut conn, Some(&group_ids), Some(&machine_ids)).await?;
	let mut out = Vec::with_capacity(types.len());
	for ty in types {
		let layer = |key| layers.get(&(key, ty.clone())).cloned();
		let fleet_layer = layer(LayerKey::Fleet);
		let group = group_id.and_then(|g| layer(LayerKey::Group(g)));
		let machine_override = machine
			.as_ref()
			.and_then(|m| layer(LayerKey::Machine(m.id)));
		let fleet_set = fleet_layer.is_some();
		let fleet = fleet_layer.unwrap_or(ARCHIVING_FLEET_DEFAULT);
		// For a machine, what the archiving chain resolves to is the book's
		// answer, so this view never drifts from what scheduling applies. With
		// no machine in scope there is no machine layer to resolve through,
		// and the layers below it are read directly.
		let (effective, effective_layer) = match &machine {
			Some(m) => {
				let resolved = book.resolve_chain(m.id, m.group_id, &ty, ScheduleChain::Archiving);
				(resolved.schedule, resolved.layer)
			}
			None => match &group {
				Some(s) => (s.clone(), Some(ScheduleLayer::Group)),
				None => (fleet.clone(), Some(ScheduleLayer::Fleet)),
			},
		};
		let follows = machine
			.as_ref()
			.map(|m| book.resolve(m.id, m.group_id, &ty));
		out.push(ArchivingScheduleView {
			r#type: ty,
			fleet,
			fleet_set,
			group,
			machine: machine_override,
			effective,
			effective_layer,
			follows,
		});
	}
	Ok(Json(out))
}

/// Set one layer of a type's archiving schedule.
#[derive(Debug, Deserialize, ToSchema)]
pub struct SetArchivingScheduleArgs {
	#[serde(flatten)]
	pub layer: LayerArgs,
	/// The base backup type whose archiving schedule to set.
	#[serde(rename = "type")]
	#[schema(value_type = String)]
	pub r#type: BackupType,
	/// What the layer holds: the schedule base backups of the type follow
	/// while the cluster archives WAL and its archive has not stalled.
	pub schedule: Schedule,
}

/// Set one layer of a type's archiving schedule.
///
/// This is the schedule the type's base backups follow while its clusters
/// archive WAL and none has stalled, rather than the ordinary schedule. A
/// schedule the layer would refuse is rejected with 400.
#[utoipa::path(
	post,
	path = "/set_schedule",
	operation_id = "wal_archiving_set_schedule",
	tag = "wal_archiving",
	security(("tailscale-admin" = [])),
	request_body = SetArchivingScheduleArgs,
	responses((status = 200), (status = 400, body = ProblemDetailsSchema)),
)]
pub async fn set_schedule(
	State(state): State<AppState>,
	TailscaleAdmin(admin): TailscaleAdmin,
	Json(args): Json<SetArchivingScheduleArgs>,
) -> Result<Json<()>> {
	let key = args.layer.key()?;
	let mut conn = state.db.get().await?;
	schedules::set_archiving_schedule(
		&mut conn,
		key,
		&args.r#type,
		&args.schedule,
		Some(&admin.login),
	)
	.await?;
	Ok(Json(()))
}

/// Clear one layer of a type's archiving schedule.
#[derive(Debug, Deserialize, ToSchema)]
pub struct ClearArchivingScheduleArgs {
	#[serde(flatten)]
	pub layer: LayerArgs,
	/// The base backup type whose archiving schedule layer to clear.
	#[serde(rename = "type")]
	#[schema(value_type = String)]
	pub r#type: BackupType,
}

/// Clear one layer of a type's archiving schedule.
///
/// The layer below takes over: a machine falls back to its group, a group to
/// the fleet, and the fleet to weekly.
#[utoipa::path(
	post,
	path = "/clear_schedule",
	operation_id = "wal_archiving_clear_schedule",
	tag = "wal_archiving",
	security(("tailscale-admin" = [])),
	request_body = ClearArchivingScheduleArgs,
	responses((status = 200), (status = 400, body = ProblemDetailsSchema)),
)]
pub async fn clear_schedule(
	State(state): State<AppState>,
	TailscaleAdmin(admin): TailscaleAdmin,
	Json(args): Json<ClearArchivingScheduleArgs>,
) -> Result<Json<()>> {
	let key = args.layer.key()?;
	let mut conn = state.db.get().await?;
	schedules::clear_archiving_schedule(&mut conn, key, &args.r#type, Some(&admin.login)).await?;
	Ok(Json(()))
}
