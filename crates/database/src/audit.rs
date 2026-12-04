//! The audit log: who did what, to what.
//!
//! Spec: `.workhorse/specs/platform/audit-log.md` (id `AUD`).
//!
//! An entry records an action from one catalogue ([`Action`]), the records it
//! acted on, and the action's own detail. It is written as a condition of the
//! action: either in the transaction that carries the action's change
//! ([`record`]), or committed ahead of it as `pending` ([`commit_ahead`]) and
//! settled afterwards ([`settle`]).
//!
//! The table's trigger is the other half of the contract: nothing about an
//! entry changes except a pending one being settled, once, within an hour.

use std::collections::BTreeMap;

use commons_errors::{AppError, Result};
use commons_types::server::rank::ServerRank;
use diesel::{prelude::*, sql_types};
use diesel_async::{AsyncPgConnection, RunQueryDsl};
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

/// How long a pending entry can still be settled. The table's trigger enforces
/// the same hour by the database's clock.
pub const SETTLE_WINDOW: SignedDuration = SignedDuration::from_hours(1);

/// How far back the log page and the fleet query interface reach.
pub const READ_WINDOW: SignedDuration = SignedDuration::from_hours(90 * 24);

/// How long an entry stays in the database before it can leave it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Retention {
	/// Ninety days.
	Standard,
	/// A year, for the few actions whose entries matter long after the fact.
	Year,
}

impl Retention {
	pub fn as_str(self) -> &'static str {
		match self {
			Self::Standard => "standard",
			Self::Year => "year",
		}
	}
}

/// How much an action is expected to be wanted when reading the log.
///
/// The log is read as the important entries unless the reader asks for more, so
/// an action that is taken at high volume and is not what anyone is looking for
/// by default is routine, and stays out of the way until asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
	/// Read by default.
	Important,
	/// Frequent, and left out unless the reader asks for routine actions or for
	/// the action by name.
	Routine,
}

/// The kinds of record an action can act on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RecordKind {
	Machine,
	Group,
	Application,
	Device,
	MaintenanceWindow,
	UpgradePlan,
	RestoreReplica,
	ReportingSchema,
	Check,
	Cluster,
	Credential,
	Variable,
	Lease,
	Version,
	Artifact,
	Name,
	Certificate,
	RelyingParty,
	/// An OSV advisory, by its identifier.
	Advisory,
	/// A vulnerability source, by its name.
	Source,
	/// An issue, by its check or message.
	Issue,
	/// An incident, by its target and when it opened.
	Incident,
	/// A note on an issue or an incident, by its author.
	Note,
	/// An incident memory entry, by its title.
	MemoryEntry,
	/// A principal, by its name.
	Principal,
	/// A role, by its name.
	Role,
	/// A tailnet grant or a machine grant, by its name.
	Grant,
}

/// A record an action acted on: its identifier, and its name as it was when the
/// action was taken, so the entry still reads once the record is renamed or
/// gone. Held without a foreign key, so an entry never stops a record being
/// deleted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Record {
	/// What kind of record it is.
	pub kind: RecordKind,
	/// Its identifier.
	pub id: String,
	/// Its name when the action was taken.
	pub name: String,
}

impl Record {
	pub fn new(kind: RecordKind, id: impl ToString, name: impl Into<String>) -> Self {
		Self {
			kind,
			id: id.to_string(),
			name: name.into(),
		}
	}
}

impl Record {
	/// A machine, named as it is now.
	pub async fn machine(conn: &mut AsyncPgConnection, id: Uuid) -> Result<Self> {
		let machine = crate::Machine::get_by_id(conn, id).await?;
		Ok(Self::new(RecordKind::Machine, id, machine.name))
	}

	/// Several machines, in the order given, named as they are now, read
	/// together.
	pub async fn machines(conn: &mut AsyncPgConnection, ids: &[Uuid]) -> Result<Vec<Self>> {
		let names: std::collections::HashMap<Uuid, String> = crate::Machine::get_by_ids(conn, ids)
			.await?
			.into_iter()
			.map(|machine| (machine.id, machine.name))
			.collect();
		ids.iter()
			.map(|id| {
				names
					.get(id)
					.map(|name| Self::new(RecordKind::Machine, *id, name.clone()))
					.ok_or_else(|| AppError::NotFound(format!("no machine {id}")))
			})
			.collect()
	}

	/// A group, named as it is now.
	pub async fn group(conn: &mut AsyncPgConnection, id: Uuid) -> Result<Self> {
		let group = crate::server_groups::ServerGroup::get_by_id(conn, id).await?;
		Ok(Self::new(RecordKind::Group, id, group.name))
	}

	/// An application, named as it is now.
	pub async fn application(conn: &mut AsyncPgConnection, id: Uuid) -> Result<Self> {
		let application = crate::applications::Application::get_by_id(conn, id).await?;
		Ok(Self::new(
			RecordKind::Application,
			id,
			application.display_name(),
		))
	}

	/// An issue, named by its title, else its check, else its message.
	pub async fn issue(conn: &mut AsyncPgConnection, id: Uuid) -> Result<Self> {
		let issue = crate::issues::Issue::get_by_id(conn, id).await?;
		let name = issue
			.title
			.or(issue.check_name)
			.unwrap_or(issue.message)
			.chars()
			.take(80)
			.collect::<String>();
		Ok(Self::new(RecordKind::Issue, id, name))
	}

	/// An incident, named by its target and when it opened.
	pub async fn incident(conn: &mut AsyncPgConnection, id: Uuid) -> Result<Self> {
		use crate::memory::{Link, resolve_links};
		let link = Link::Incident { id };
		let name = resolve_links(conn, [link.clone()])
			.await?
			.remove(&link)
			.unwrap_or_default();
		Ok(Self::new(RecordKind::Incident, id, name))
	}

	/// A note, named by who wrote it.
	pub fn note(id: Uuid, author: &str) -> Self {
		Self::new(RecordKind::Note, id, format!("note by {author}"))
	}

	/// A memory entry, named by its title.
	pub fn memory_entry(entry: &crate::memory::MemoryEntry) -> Self {
		Self::new(RecordKind::MemoryEntry, entry.id, entry.title.clone())
	}

	/// What a memory entry is linked to, as a record: a group, an incident, or
	/// a check, none for a fleet-wide entry.
	pub async fn memory_link(
		conn: &mut AsyncPgConnection,
		entry: &crate::memory::MemoryEntry,
	) -> Result<Option<Self>> {
		use crate::memory::Link;
		Ok(match entry.link() {
			None => None,
			Some(Link::Group { id }) => Some(Self::group(conn, id).await?),
			Some(Link::Incident { id }) => Some(Self::incident(conn, id).await?),
			Some(Link::Check { source, name }) => {
				use crate::schema::check_policies::dsl;
				let id: Uuid = dsl::check_policies
					.filter(dsl::source.eq(&source))
					.filter(dsl::check_name.eq(&name))
					.select(dsl::id)
					.first(conn)
					.await
					.map_err(AppError::from)?;
				Some(Self::new(RecordKind::Check, id, name))
			}
		})
	}

	/// A cluster, named as it is now.
	pub async fn cluster(conn: &mut AsyncPgConnection, id: Uuid) -> Result<Self> {
		let cluster = crate::KubernetesCluster::get_by_id(conn, id).await?;
		Ok(Self::new(RecordKind::Cluster, id, cluster.name))
	}

	/// A device, which has no name of its own: it is named by the start of its
	/// identifier.
	pub fn device(id: Uuid) -> Self {
		Self::new(RecordKind::Device, id, id.to_string()[..8].to_owned())
	}

	/// An upgrade plan, named by the environment it moves and the version it
	/// moves to.
	pub async fn upgrade_plan(
		conn: &mut AsyncPgConnection,
		plan: &crate::upgrade_plans::UpgradePlan,
	) -> Result<Self> {
		let group = crate::server_groups::ServerGroup::get_by_id(conn, plan.group_id).await?;
		let version = crate::versions::Version::get_by_id(conn, plan.target_version_id).await?;
		Ok(Self::new(
			RecordKind::UpgradePlan,
			plan.id,
			format!(
				"{} {} to {}.{}.{}",
				group.name, plan.rank, version.major, version.minor, version.patch
			),
		))
	}

	/// What a scope is, as a record: the application, machine, group or cluster
	/// it names, and none for the whole of Canopy.
	pub async fn scope(
		conn: &mut AsyncPgConnection,
		scope: crate::issues::Scope,
	) -> Result<Option<Self>> {
		use crate::issues::Scope;
		Ok(Some(match scope {
			Scope::Application(id) => Self::application(conn, id).await?,
			Scope::Machine(id) => Self::machine(conn, id).await?,
			Scope::Group(id) => Self::group(conn, id).await?,
			Scope::Cluster(id) => Self::cluster(conn, id).await?,
			Scope::Global => return Ok(None),
		}))
	}
}

/// Something an [`Action`] holds as the records it acted on: one, none, or
/// several.
pub trait Records {
	fn extend_records(&self, out: &mut Vec<Record>);
}

impl Records for Record {
	fn extend_records(&self, out: &mut Vec<Record>) {
		out.push(self.clone());
	}
}

impl Records for Option<Record> {
	fn extend_records(&self, out: &mut Vec<Record>) {
		out.extend(self.iter().cloned());
	}
}

impl Records for Vec<Record> {
	fn extend_records(&self, out: &mut Vec<Record>) {
		out.extend(self.iter().cloned());
	}
}

/// A variable an import set, for the entry that records it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct ImportedVariable {
	/// The variable's name.
	pub name: String,
	/// The name of the machine it was set on, `None` where it was set on the
	/// environment.
	pub machine: Option<String>,
	/// Whether it was set as a secret.
	pub secret: bool,
}

/// The application type a run's lease assigned a machine with nothing on it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
pub struct LeaseAssignment {
	/// The machine's name.
	pub machine: String,
	/// The application type it was assigned.
	pub application_type: String,
}

/// Who took an action.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Actor {
	/// An operator, by their tailnet login. The profile picture is not stored
	/// with the entry: it is filled in when entries are read, from the cache of
	/// what Tailscale last said.
	Operator {
		login: String,
		name: Option<String>,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		profile_pic: Option<String>,
	},
	/// A device, by its role, and the application it acted for where it acted
	/// for one.
	Device {
		id: Uuid,
		name: Option<String>,
		role: String,
		application: Option<Uuid>,
	},
	/// A fleet query access token.
	Token { id: Uuid, name: String },
	/// A principal other than a person, by its name and kind, with the tailnet
	/// node that made the request where a tailnet tag credential matched it, and
	/// the application it acted for where it acted for one.
	// spec: ACC#requests
	Principal {
		id: Uuid,
		name: String,
		principal_kind: crate::access::principals::PrincipalKind,
		#[serde(default, skip_serializing_if = "Option::is_none")]
		node: Option<String>,
		application: Option<Uuid>,
	},
	/// Canopy itself, by the job that acted.
	Canopy { job: String },
}

impl Actor {
	pub fn operator(login: impl Into<String>, name: Option<String>) -> Self {
		Self::Operator {
			login: login.into(),
			name,
			profile_pic: None,
		}
	}

	pub fn canopy(job: impl Into<String>) -> Self {
		Self::Canopy { job: job.into() }
	}

	fn kind(&self) -> &'static str {
		match self {
			Self::Operator { .. } => "operator",
			Self::Device { .. } => "device",
			Self::Token { .. } => "token",
			Self::Principal { .. } => "principal",
			Self::Canopy { .. } => "canopy",
		}
	}

	fn id(&self) -> String {
		match self {
			Self::Operator { login, .. } => login.clone(),
			Self::Device { id, .. } => id.to_string(),
			Self::Token { id, .. } | Self::Principal { id, .. } => id.to_string(),
			Self::Canopy { job } => job.clone(),
		}
	}

	fn name(&self) -> Option<String> {
		match self {
			Self::Operator { name, .. } | Self::Device { name, .. } => name.clone(),
			Self::Token { name, .. } | Self::Principal { name, .. } => Some(name.clone()),
			Self::Canopy { .. } => None,
		}
	}

	fn role(&self) -> Option<String> {
		match self {
			Self::Device { role, .. } => Some(role.clone()),
			Self::Principal { principal_kind, .. } => Some(principal_kind.to_string()),
			_ => None,
		}
	}

	fn application(&self) -> Option<Uuid> {
		match self {
			Self::Device { application, .. } | Self::Principal { application, .. } => *application,
			_ => None,
		}
	}

	fn node(&self) -> Option<String> {
		match self {
			Self::Principal { node, .. } => node.clone(),
			_ => None,
		}
	}

	fn from_columns(
		kind: &str,
		id: String,
		name: Option<String>,
		role: Option<String>,
		application: Option<Uuid>,
		node: Option<String>,
	) -> Self {
		match kind {
			"operator" => Self::Operator {
				login: id,
				name,
				profile_pic: None,
			},
			// The table holds a device's and a token's identifier to a UUID, a
			// device's role to being present and a token's name likewise, so
			// the fallbacks below are never taken.
			"device" => Self::Device {
				id: id.parse().unwrap_or_default(),
				name,
				role: role.unwrap_or_else(|| "machine".to_owned()),
				application,
			},
			"token" => Self::Token {
				id: id.parse().unwrap_or_default(),
				name: name.unwrap_or_default(),
			},
			"principal" => Self::Principal {
				id: id.parse().unwrap_or_default(),
				name: name.unwrap_or_default(),
				principal_kind: role
					.and_then(|kind| crate::access::principals::PrincipalKind::from_name(&kind))
					.unwrap_or(crate::access::principals::PrincipalKind::Service),
				node,
				application,
			},
			_ => Self::Canopy { job: id },
		}
	}
}

macro_rules! actions {
	($(
		$(#[$meta:meta])*
		$variant:ident = $name:literal, $label:literal $(, retention = $retention:ident)? $(, tier = $tier:ident)? {
			records { $($rf:ident : $rt:ty),* $(,)? }
			detail { $($df:ident : $dt:ty),* $(,)? }
		}
	)*) => {
		/// Every action Canopy records, with what each acted on and holds.
		///
		/// A variant has no field for a secret, so keeping secrets out of the
		/// log is a property of this type rather than of what someone
		/// remembered to leave out.
		#[derive(Clone, Debug)]
		pub enum Action {
			$(
				$(#[$meta])*
				$variant { $($rf: $rt,)* $($df: $dt,)* },
			)*
		}

		impl Action {
			/// The action's stable name, which does not change when a route
			/// or an interface is reorganised.
			pub fn name(&self) -> &'static str {
				match self {
					$(Self::$variant { .. } => $name,)*
				}
			}

			/// How long entries of this action stay in the database.
			pub fn retention(&self) -> Retention {
				match self {
					$(Self::$variant { .. } => {
						#[allow(unused_mut, unused_assignments)]
						let mut retention = Retention::Standard;
						$(retention = Retention::$retention;)?
						retention
					})*
				}
			}

			/// Whether this action is read by default.
			pub fn tier(&self) -> Tier {
				match self {
					$(Self::$variant { .. } => {
						#[allow(unused_mut, unused_assignments)]
						let mut tier = Tier::Important;
						$(tier = Tier::$tier;)?
						tier
					})*
				}
			}

			/// The records this action acted on.
			pub fn records(&self) -> Vec<Record> {
				match self {
					$(Self::$variant { $($rf,)* .. } => {
						#[allow(unused_mut)]
						let mut out = Vec::new();
						$($rf.extend_records(&mut out);)*
						out
					})*
				}
			}

			/// What the action defines as worth knowing about it.
			pub fn detail(&self) -> Value {
				match self {
					$(Self::$variant { $($df,)* .. } => {
						#[allow(unused_mut)]
						let mut detail = serde_json::Map::new();
						$(detail.insert(
							stringify!($df).to_owned(),
							serde_json::to_value($df).unwrap_or(Value::Null),
						);)*
						Value::Object(detail)
					})*
				}
			}
		}

		/// What each action is called to an operator, and whether it is
		/// routine, by stable name.
		const LABELS: &[(&str, &str, Tier)] = &[$(($name, $label, {
			#[allow(unused_mut, unused_assignments)]
			let mut tier = Tier::Important;
			$(tier = Tier::$tier;)?
			tier
		})),*];

		/// The stable name of each action, by variant, for a route to declare
		/// the actions it takes.
		#[allow(non_upper_case_globals)]
		pub mod names {
			$(pub const $variant: &str = $name;)*
		}

		/// Every action name in the catalogue.
		pub const CATALOGUE: &[&str] = &[$($name),*];
	};
}

actions! {
	/// A maintenance window was declared over a target, or over several machines,
	/// each named among `target`. A run's start declares one for the lease
	/// named in `lease`.
	MaintenanceDeclared = "maintenance_declared", "Declare maintenance" {
		records { window: Record, target: Vec<Record>, upgrade_plan: Option<Record>, lease: Option<Record> }
		detail { rank: Option<ServerRank>, expected_end: Timestamp, note: Option<String> }
	}

	/// An open maintenance window was changed: its end, its note, or what it
	/// covers, including the machines of a window over several. Declaring over a
	/// target that already has a window amends it, and holding a window a run
	/// declared is an amendment too.
	MaintenanceAmended = "maintenance_amended", "Amend maintenance" {
		records { window: Record, target: Vec<Record>, moved_from: Vec<Record> }
		detail { rank: Option<ServerRank>, expected_end: Timestamp, note: Option<String> }
	}

	/// An open maintenance window was lifted before its expected end.
	MaintenanceLifted = "maintenance_lifted", "Lift maintenance" {
		records { window: Record, target: Vec<Record> }
		detail { rank: Option<ServerRank>, already_ended: bool }
	}

	/// An environment was served to Ansible under a lease. Taken at the rate runs read, so it
	/// is routine.
	AnsibleRead = "inventory_read", "Serve environment to Ansible", tier = Routine {
		records { group: Record, lease: Record }
		detail { rank: ServerRank, intent: String }
	}

	/// A run lease on an environment was taken. Started from the operator
	/// interface it records the playbook, its limit and the machines that
	/// matched, the tags run and skipped, and the application type assigned to
	/// each machine with nothing on it. Further arguments are never recorded.
	AnsibleLeaseTaken = "inventory_lease_taken", "Take Ansible lease" {
		records { group: Record, lease: Record, limited_to: Vec<Record> }
		detail {
			rank: ServerRank, intent: String, note: Option<String>, expires_at: Timestamp,
			playbook: Option<String>, limit: Option<String>, tags: Vec<String>,
			skip_tags: Vec<String>, assignments: Vec<LeaseAssignment>,
		}
	}

	/// A run lease another operator held was taken over.
	AnsibleLeaseTakenOver = "inventory_lease_taken_over", "Take over Ansible lease" {
		records { group: Record, lease: Record, limited_to: Vec<Record> }
		detail {
			rank: ServerRank, intent: String, note: Option<String>, expires_at: Timestamp,
			previous_holder: Option<String>,
			playbook: Option<String>, limit: Option<String>, tags: Vec<String>,
			skip_tags: Vec<String>, assignments: Vec<LeaseAssignment>,
		}
	}

	/// A run first read its environment under its lease, which is the run
	/// starting. The reads after it are routine, so this is how a reader of the
	/// log sees each run without asking for them.
	AnsibleRunStarted = "ansible_run_started", "Start Ansible run" {
		records { group: Record, lease: Record }
		detail { rank: ServerRank, intent: String, playbook: Option<String> }
	}

	/// A held lease's expiry was pushed out. A run does it every few minutes,
	/// so it is routine.
	AnsibleLeaseExtended = "inventory_lease_extended", "Extend Ansible lease", tier = Routine {
		records { group: Record, lease: Record }
		detail { rank: ServerRank, expires_at: Timestamp }
	}

	/// A lease was released: by its holder, by someone taking the work over, or
	/// by Canopy itself where no run read it in time (`unstarted`).
	AnsibleLeaseReleased = "inventory_lease_released", "Release Ansible lease" {
		records { group: Record, lease: Record }
		detail { rank: ServerRank, held_by: Option<String>, reason: String }
	}

	/// A lease ran out without being extended, noticed by Canopy itself.
	AnsibleLeaseExpired = "ansible_lease_expired", "Expire Ansible lease" {
		records { group: Record, lease: Record }
		detail { rank: ServerRank, held_by: Option<String> }
	}

	/// An Ansible variable was set, or restored from an earlier entry: the plain
	/// value set, the plain value it replaced, and whether what it replaced was a
	/// secret, whose value is then held for a while. A secret's value is not
	/// recorded.
	AnsibleVariableSet = "inventory_variable_set", "Set Ansible variable" {
		records { variable: Record, scope: Record }
		detail {
			rank: Option<ServerRank>, secret: bool, value: Option<Value>,
			replaced: Option<Value>, replaced_secret: bool, restored_from: Option<Uuid>,
		}
	}

	/// An Ansible variable was removed, with the plain value it took away. A
	/// secret's value is not recorded; it is held for a while instead.
	AnsibleVariableRemoved = "inventory_variable_removed", "Remove Ansible variable" {
		records { variable: Record, scope: Record }
		detail { rank: Option<ServerRank>, secret: bool, value: Option<Value> }
	}

	/// A secret's earlier value, held since the entry that replaced or removed
	/// it, was forgotten by Canopy once its hold ran out. The value is not
	/// recorded.
	AnsibleSecretValueForgotten = "ansible_secret_value_forgotten", "Forget earlier Ansible secret" {
		records { variable: Record, scope: Record }
		detail { rank: Option<ServerRank>, replaced_by: Uuid }
	}

	/// An Ansible inventory file was imported into an environment: the variables
	/// it set, with the machine each was set on, whether it added to the
	/// group's notes, and the machines whose notes it added to. A secret's value
	/// is not recorded.
	AnsibleInventoryImported = "ansible_inventory_imported", "Import Ansible inventory" {
		records { group: Record, machines: Vec<Record> }
		detail { rank: ServerRank, variables: Vec<ImportedVariable>, notes_added: bool, machine_notes: Vec<String> }
	}

	/// The Ansible variable catalogue Canopy reads changed, by Canopy itself
	/// reading a different one. Naming the version it was read at.
	AnsibleCatalogueChanged = "ansible_catalogue_changed", "Read Ansible catalogue" {
		records { }
		detail { commit: Option<String>, digest: String }
	}

	/// A plain Ansible variable was moved into the secret store because the
	/// catalogue came to call it secret. The value is not recorded.
	AnsibleVariableMadeSecret = "ansible_variable_made_secret", "Move Ansible variable into the secret store" {
		records { variable: Record, scope: Record }
		detail { rank: Option<ServerRank>, digest: String }
	}

	/// An upgrade plan was recorded for an environment.
	UpgradePlanRecorded = "upgrade_plan_recorded", "Record upgrade plan" {
		records { plan: Record, group: Record }
		detail {
			rank: ServerRank, planned_for: Option<String>, planned_time: Option<String>,
			note: Option<String>,
		}
	}

	/// An open upgrade plan's date or note was amended.
	UpgradePlanAmended = "upgrade_plan_amended", "Amend upgrade plan" {
		records { plan: Record, group: Record }
		detail {
			rank: ServerRank, planned_for: Option<String>, planned_time: Option<String>,
			note: Option<String>,
		}
	}

	/// An upgrade plan was withdrawn: the group is no longer going there. Kept
	/// a year, since who withdrew a plan matters long after.
	UpgradePlanWithdrawn = "upgrade_plan_withdrawn", "Withdraw upgrade plan", retention = Year {
		records { plan: Record, group: Record }
		detail { rank: ServerRank }
	}

	/// A restore replica declaration was created.
	RestoreReplicaDeclared = "restore_replica_declared", "Declare restore replica" {
		records { replica: Record, group: Record, machine: Option<Record>, consumer: Record }
		detail {
			backup_type: String, intent: String, enabled: bool, redacts: bool,
			publishes_schemas: bool,
		}
	}

	/// A restore replica declaration was changed, enabling and disabling it
	/// among the rest.
	RestoreReplicaUpdated = "restore_replica_updated", "Update restore replica" {
		records { replica: Record, group: Record, machine: Option<Record>, consumer: Record }
		detail {
			backup_type: String, intent: String, enabled: bool, redacts: bool,
			publishes_schemas: bool,
		}
	}

	/// A restore replica declaration was deleted.
	RestoreReplicaDeleted = "restore_replica_deleted", "Delete restore replica" {
		records { replica: Record, group: Record, consumer: Record }
		detail { backup_type: String, intent: String }
	}

	/// A query was run in the SQL playground. A read, recorded before it runs.
	SqlQueryRun = "sql_query_run", "Run SQL query" {
		records { }
		detail { query: String }
	}

	/// An operator minted a device credential.
	DeviceCredentialProvisioned = "device_credential_provisioned", "Provision device credential" {
		records { device: Record, key: Record }
		detail { kind: String }
	}

	/// An operator added a key to a device.
	DeviceKeyAdded = "device_key_added", "Add device key" {
		records { device: Record }
		detail { key_name: Option<String> }
	}

	/// A machine enrolled. The device the enrolment created is the actor.
	MachineEnrolled = "machine_enrolled", "Enrol machine" {
		records { machine: Record }
		detail { }
	}

	/// A machine reported an application Canopy held no record of, and Canopy
	/// created it.
	ApplicationArrived = "application_arrived", "Application arrived" {
		records { application: Record, machine: Record }
		detail { application_type: String }
	}

	/// A check was reported that the catalogue did not hold, and registered.
	CheckRegistered = "check_registered", "Register check" {
		records { check: Record }
		detail { source: String, namespace: String }
	}

	/// Short-lived storage credentials were issued for a backup run. Issued per
	/// run across the fleet, so routine. Committed ahead of the issue and settled
	/// with the access key and expiry it produced, which are added to the detail
	/// when it is settled.
	BackupCredentialsIssued = "backup_credentials_issued", "Issue backup credentials", tier = Routine {
		records { group: Record, machine: Record }
		detail { backup_type: String, purpose: String, run_id: Option<String>, archive: Option<String> }
	}

	/// A layer of the WAL archiving switch was set or cleared. `enabled` is
	/// none when the layer was cleared, falling back to the next.
	// spec: BKO#wal-archiving
	WalArchivingSet = "wal_archiving_set", "Set WAL archiving", retention = Year {
		records { group: Option<Record>, machine: Option<Record> }
		detail { layer: String, enabled: Option<bool> }
	}

	BackupCapabilitySet = "backup_capability_set", "Turn backup type on or off", retention = Year {
		records { machine: Record, group: Option<Record> }
		detail { backup_type: String, enabled: bool }
	}

	/// Short-lived read-only credentials were issued for a restore. Settled with
	/// the access key and expiry it produced, as backup credentials are.
	RestoreCredentialsIssued = "restore_credentials_issued", "Issue restore credentials", tier = Routine {
		records { group: Record, device: Record }
		detail { backup_type: String }
	}

	/// A release version was published, or its record created, by a releaser.
	VersionPublished = "version_published", "Publish version" {
		records { version: Record, device: Record }
		detail { }
	}

	/// A release version was removed by a releaser.
	VersionRemoved = "version_removed", "Remove version" {
		records { version: Record, device: Record }
		detail { }
	}

	/// A vulnerability triage decision was recorded for an advisory within a
	/// source, by an operator or a fleet query access token. The detail holds
	/// the decision's entries.
	// spec: VTR#audit
	VulnerabilityDecided = "vulnerability_decided", "Record vulnerability decision" {
		records { advisory: Record }
		detail {
			source: String, entries: serde_json::Value, via: String,
		}
	}

	/// An item's current triage decision was withdrawn, leaving it needing
	/// triage.
	// spec: VTR#audit
	VulnerabilityDecisionWithdrawn = "vulnerability_decision_withdrawn", "Withdraw vulnerability decision" {
		records { advisory: Record }
		detail {
			source: String, decision_id: String, reason: String, via: String,
		}
	}

	/// The reason or issue link of an entry of a triage decision was edited.
	/// The detail holds the text the edit replaced.
	// spec: VTR#audit
	VulnerabilityDecisionEdited = "vulnerability_decision_edited", "Edit vulnerability decision" {
		records { advisory: Record }
		detail {
			source: String, decision_id: String, entry: serde_json::Value,
			reason: Option<String>, issue_url: Option<String>,
			earlier_reason: Option<String>, earlier_issue_url: Option<String>, via: String,
		}
	}

	/// A repository was asked to be read again, whatever its default branch is
	/// at, by an operator who has reason to think what Canopy holds for it is
	/// not what is there.
	// spec: VUL#repository-reads
	VulnerabilitySourceRescanned = "vulnerability_source_rescanned", "Rescan vulnerability source" {
		records { source: Record }
		detail { }
	}

	/// A decision on a vulnerability stopped standing, because OSV revised the
	/// advisory or a workspace package came to reach it that the decision does
	/// not cover.
	// spec: VTR#decision-lapse
	VulnerabilityReopened = "vulnerability_reopened", "Vulnerability decision lapsed" {
		records { advisory: Record }
		detail { source: String, why: String }
	}

	/// The notes of a group, machine or application changed, by an operator, an
	/// Ansible import or a fleet query access token. The text is in the record's
	/// revision log, not here.
	// spec: FLT#notes
	NotesChanged = "notes_changed", "Change notes" {
		records { record: Record }
		detail { revision: i64, via: String }
	}

	/// A note was added to an issue, by an operator or an agent.
	// spec: INC#notes
	IssueNoteAdded = "issue_note_added", "Add issue note" {
		records { issue: Record, note: Record }
		detail { author_kind: String }
	}

	/// A note was added to an incident, by an operator or an agent.
	// spec: INC#notes
	IncidentNoteAdded = "incident_note_added", "Add incident note" {
		records { incident: Record, note: Record }
		detail { author_kind: String }
	}

	/// A note on an issue or incident was edited, the text it replaced being
	/// kept with the note.
	NoteEdited = "note_edited", "Edit note" {
		records { target: Record, note: Record }
		detail { revision: i64 }
	}

	/// A note on an issue or incident was deleted, and kept as deleted.
	NoteDeleted = "note_deleted", "Delete note" {
		records { target: Record, note: Record }
		detail { author_kind: String }
	}

	/// An incident memory entry was recorded. The text is in the entry's
	/// history, not here.
	// spec: MEM#changing-entries
	MemoryEntryRecorded = "memory_entry_recorded", "Record memory entry" {
		records { entry: Record, link: Option<Record> }
		detail { revision: i64, via: String }
	}

	/// An incident memory entry's title, body or link was amended.
	// spec: MEM#changing-entries
	MemoryEntryAmended = "memory_entry_amended", "Amend memory entry" {
		records { entry: Record, link: Option<Record> }
		detail { revision: i64, via: String }
	}

	/// An incident memory entry was retired.
	// spec: MEM#changing-entries
	MemoryEntryRetired = "memory_entry_retired", "Retire memory entry" {
		records { entry: Record, link: Option<Record> }
		detail { revision: i64, via: String }
	}

	/// An incident memory entry was restored to an earlier version of itself.
	// spec: MEM#changing-entries
	MemoryEntryRestored = "memory_entry_restored", "Restore memory entry" {
		records { entry: Record, link: Option<Record> }
		detail { revision: i64, restored_from: i64, via: String }
	}

	/// A machine reported a changed list of installed packages. Pushed whenever a
	/// machine's list changes, across the fleet, so routine.
	// spec: PKG#report
	MachinePackagesReported = "machine_packages_reported", "Report machine packages", tier = Routine {
		records { machine: Record }
		detail { distribution: String, release: String, package_count: i64 }
	}

	/// An identity token was issued, or refused as not granted, in which case
	/// it is settled failed with the reason. Workloads ask for tokens throughout
	/// the day, so routine.
	// spec: IDT#recording
	IdentityTokenIssued = "identity_token_issued", "Issue identity token", tier = Routine {
		records { subject: Record, relying_party: Record }
		detail {
			sub: Option<String>, jti: Option<String>, kid: Option<String>,
			expires_at: Option<Timestamp>,
		}
	}

	/// A person was issued a token to sign in to a Tamanu. The token itself is
	/// never recorded; `encrypted_to` is the thumbprint of the device key it was
	/// encrypted to.
	// spec: TSI#recording
	TamanuSignInIssued = "tamanu_sign_in_issued", "Sign in to Tamanu" {
		records { application: Record, machine: Record }
		detail {
			sub: String, jti: String, kid: String, expires_at: Timestamp,
			encrypted_to: String, origin: String,
		}
	}

	/// A machine or an application was granted identity tokens for a relying
	/// party.
	// spec: IDP#grants
	IdentityGranted = "identity_granted", "Grant identity tokens", retention = Year {
		records { subject: Record, relying_party: Record }
		detail { }
	}

	/// A grant of identity tokens was revoked, directly or by removing its
	/// relying party.
	// spec: IDP#grants
	IdentityGrantRevoked = "identity_grant_revoked", "Revoke identity token grant", retention = Year {
		records { subject: Record, relying_party: Record }
		detail { }
	}

	/// A relying party was registered.
	// spec: IDP#relying-parties
	RelyingPartyRegistered = "relying_party_registered", "Register relying party", retention = Year {
		records { relying_party: Record }
		detail { audience: String, token_lifetime_minutes: i32 }
	}

	/// A relying party's name or token lifetime was changed.
	// spec: IDP#relying-parties
	RelyingPartyEdited = "relying_party_edited", "Edit relying party", retention = Year {
		records { relying_party: Record }
		detail {
			name_from: String, name_to: String,
			token_lifetime_minutes_from: i32, token_lifetime_minutes_to: i32,
		}
	}

	/// A relying party was removed, revoking every grant for it.
	// spec: IDP#relying-parties
	RelyingPartyRemoved = "relying_party_removed", "Remove relying party", retention = Year {
		records { relying_party: Record }
		detail { audience: String, grants_revoked: usize }
	}

	/// A login was put on a level's list. Nothing records it now that access is
	/// given by holdings (`RoleHoldingGiven`); it stays so the entries made
	/// while the lists existed still read in the log.
	// spec: ACC#principals-list
	AccessListEntryAdded = "access_list_entry_added", "Add to access list", retention = Year {
		records { }
		detail { level: String, login: String }
	}

	/// A login was taken off a level's list. Kept for the entries made while the
	/// lists existed, as for `AccessListEntryAdded`.
	// spec: ACC#principals-list
	AccessListEntryRemoved = "access_list_entry_removed", "Remove from access list", retention = Year {
		records { }
		detail { level: String, login: String }
	}

	/// A principal was created.
	// spec: ACC#principals
	PrincipalCreated = "principal_created", "Create principal", retention = Year {
		records { principal: Record }
		detail { kind: String }
	}

	/// A principal was deleted, which revoked its credentials and ended its
	/// holdings.
	// spec: ACC#principals
	PrincipalDeleted = "principal_deleted", "Delete principal", retention = Year {
		records { principal: Record }
		detail { kind: String, credentials_revoked: usize, holdings_ended: usize }
	}

	/// A principal was suspended.
	// spec: ACC#suspension
	PrincipalSuspended = "principal_suspended", "Suspend principal", retention = Year {
		records { principal: Record }
		detail { reason: String }
	}

	/// A suspended principal was resumed.
	// spec: ACC#suspension
	PrincipalResumed = "principal_resumed", "Resume principal", retention = Year {
		records { principal: Record }
		detail { }
	}

	/// A credential was added to a principal. The credential's secret is never
	/// part of the entry.
	// spec: ACC#credentials
	CredentialAdded = "credential_added", "Add credential", retention = Year {
		records { principal: Record, credential: Record }
		detail { kind: String }
	}

	/// A credential was edited.
	// spec: ACC#credentials
	CredentialEdited = "credential_edited", "Edit credential", retention = Year {
		records { principal: Record, credential: Record }
		detail { kind: String }
	}

	/// A credential was revoked.
	// spec: ACC#credentials
	CredentialRevoked = "credential_revoked", "Revoke credential", retention = Year {
		records { principal: Record, credential: Record }
		detail { kind: String }
	}

	/// A principal was given a role directly.
	// spec: ACCROL#holdings
	RoleHoldingGiven = "role_holding_given", "Give role", retention = Year {
		records { principal: Record, role: Record }
		detail { ends_at: Option<String>, reason: Option<String> }
	}

	/// A principal's direct holding of a role was ended.
	// spec: ACCROL#holdings
	RoleHoldingEnded = "role_holding_ended", "End role holding", retention = Year {
		records { principal: Record, role: Record }
		detail { }
	}

	/// A role was created.
	// spec: ACCROL#roles
	RoleCreated = "role_created", "Create role", retention = Year {
		records { role: Record }
		detail { permissions: Vec<String> }
	}

	/// A role's name or permissions were edited.
	// spec: ACCROL#roles
	RoleEdited = "role_edited", "Edit role", retention = Year {
		records { role: Record }
		detail { before: Vec<String>, after: Vec<String> }
	}

	/// A role was suspended.
	// spec: ACCROL#roles
	RoleSuspended = "role_suspended", "Suspend role", retention = Year {
		records { role: Record }
		detail { reason: String }
	}

	/// A suspended role was resumed.
	// spec: ACCROL#roles
	RoleResumed = "role_resumed", "Resume role", retention = Year {
		records { role: Record }
		detail { }
	}

	/// A role was deleted, which ended every holding of it and removed it from
	/// every grant that gave it.
	// spec: ACCROL#roles
	RoleDeleted = "role_deleted", "Delete role", retention = Year {
		records { role: Record }
		detail { holdings_ended: usize, grants_changed: usize }
	}

	/// A tailnet grant or a machine grant was created.
	// spec: ACCGRT#grants-in-common
	GrantCreated = "grant_created", "Create grant", retention = Year {
		records { grant: Record }
		detail { origin: String, condition: String, roles: Vec<String> }
	}

	/// A grant's name, condition or roles were edited.
	// spec: ACCGRT#grants-in-common
	GrantEdited = "grant_edited", "Edit grant", retention = Year {
		records { grant: Record }
		detail { origin: String, condition: String, roles: Vec<String> }
	}

	/// A grant was suspended.
	// spec: ACCGRT#grants-in-common
	GrantSuspended = "grant_suspended", "Suspend grant", retention = Year {
		records { grant: Record }
		detail { reason: String }
	}

	/// A suspended grant was resumed.
	// spec: ACCGRT#grants-in-common
	GrantResumed = "grant_resumed", "Resume grant", retention = Year {
		records { grant: Record }
		detail { }
	}

	/// A grant was deleted.
	// spec: ACCGRT#grants-in-common
	GrantDeleted = "grant_deleted", "Delete grant", retention = Year {
		records { grant: Record }
		detail { origin: String, roles: Vec<String> }
	}

	/// A group's project details were changed. The detail holds each detail
	/// changed, with its value before and after, and nothing for one left as
	/// it was.
	// spec: GRP#project-details
	GroupProjectDetailsChanged = "group_project_details_changed", "Change project details" {
		records { group: Record }
		detail {
			project: Option<crate::server_groups::DetailChange>,
			pm_in_charge: Option<crate::server_groups::DetailChange>,
			ground_contact: Option<crate::server_groups::DetailChange>,
		}
	}

	/// An artifact was registered against a version.
	ArtifactRegistered = "artifact_registered", "Register artifact" {
		records { artifact: Record, version: Option<Record>, group: Option<Record>, device: Record }
		detail { artifact_type: String, platform: String }
	}
}

/// What an action is called to an operator, from its stable name. An action
/// the catalogue no longer has, read back from an older entry, is its name
/// spelt out.
pub fn label(name: &str) -> String {
	LABELS
		.iter()
		.find(|(known, ..)| *known == name)
		.map(|(_, label, _)| (*label).to_owned())
		.unwrap_or_else(|| {
			let mut label = name.replace('_', " ");
			if let Some(first) = label.get_mut(0..1) {
				first.make_ascii_uppercase();
			}
			label
		})
}

/// The names of the actions that are routine, for leaving them out.
pub fn routine() -> Vec<&'static str> {
	LABELS
		.iter()
		.filter(|(_, _, tier)| *tier == Tier::Routine)
		.map(|(name, ..)| *name)
		.collect()
}

/// How an entry stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Status {
	/// Written with its action, or settled done.
	Done,
	/// Settled failed: the action knew its effect did not take place.
	Failed,
	/// Committed ahead and never settled, and past the point it can be: what it
	/// records may have taken place though the action did not complete.
	Unconfirmed,
}

#[derive(Queryable, Selectable)]
#[diesel(table_name = crate::schema::audit_entries)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct EntryRow {
	id: Uuid,
	#[diesel(deserialize_as = jiff_diesel::Timestamp)]
	recorded_at: Timestamp,
	retention: String,
	actor_kind: String,
	actor_id: String,
	actor_name: Option<String>,
	actor_role: Option<String>,
	actor_application_id: Option<Uuid>,
	action: String,
	records: Value,
	detail: Value,
	outcome: Option<String>,
	#[diesel(deserialize_as = jiff_diesel::NullableTimestamp)]
	settled_at: Option<Timestamp>,
	actor_node: Option<String>,
}

/// One entry as the log presents it.
#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct Entry {
	/// The entry's identifier.
	pub id: Uuid,
	/// When the entry was recorded.
	#[schema(value_type = String, format = DateTime)]
	pub recorded_at: Timestamp,
	/// How long the entry stays in the database.
	pub retention: Retention,
	/// Who took the action.
	pub actor: Actor,
	/// The action's stable name.
	pub action: String,
	/// What the action is called to an operator.
	pub action_label: String,
	/// The records the action acted on.
	pub records: Vec<Record>,
	/// What the action defines as worth knowing about it.
	#[schema(value_type = Object)]
	pub detail: Value,
	/// Whether the action was done, failed, or is unconfirmed.
	pub status: Status,
	/// When the entry was settled, for one committed ahead of its action.
	#[schema(value_type = Option<String>, format = DateTime)]
	pub settled_at: Option<Timestamp>,
}

impl EntryRow {
	fn into_entry(self) -> Entry {
		let status = match self.outcome.as_deref() {
			Some("failed") => Status::Failed,
			// Pending and past the window it can be settled in. One still inside
			// it is not presented, so does not reach here.
			Some("pending") => Status::Unconfirmed,
			_ => Status::Done,
		};
		Entry {
			id: self.id,
			recorded_at: self.recorded_at,
			retention: if self.retention == "year" {
				Retention::Year
			} else {
				Retention::Standard
			},
			actor: Actor::from_columns(
				&self.actor_kind,
				self.actor_id,
				self.actor_name,
				self.actor_role,
				self.actor_application_id,
				self.actor_node,
			),
			action_label: label(&self.action),
			action: self.action,
			records: serde_json::from_value(self.records).unwrap_or_default(),
			detail: self.detail,
			status,
			settled_at: self.settled_at,
		}
	}
}

#[derive(Insertable)]
#[diesel(table_name = crate::schema::audit_entries)]
struct NewEntry {
	id: Uuid,
	retention: &'static str,
	actor_kind: &'static str,
	actor_id: String,
	actor_name: Option<String>,
	actor_role: Option<String>,
	actor_application_id: Option<Uuid>,
	actor_node: Option<String>,
	action: &'static str,
	records: Value,
	detail: Value,
	outcome: Option<&'static str>,
}

impl NewEntry {
	fn new(actor: &Actor, action: &Action, outcome: Option<&'static str>) -> Self {
		Self {
			id: Uuid::new_v4(),
			retention: action.retention().as_str(),
			actor_kind: actor.kind(),
			actor_id: actor.id(),
			actor_name: actor.name(),
			actor_role: actor.role(),
			actor_application_id: actor.application(),
			actor_node: actor.node(),
			action: action.name(),
			records: json!(action.records()),
			detail: action.detail(),
			outcome,
		}
	}
}

/// An entry committed ahead of its action, awaiting settling.
///
/// Carries the whole key of the row so settling goes straight to its partition.
#[derive(Clone, Debug)]
pub struct Pending {
	pub id: Uuid,
	pub recorded_at: Timestamp,
	pub retention: Retention,
}

/// Write an entry in the transaction that carries the action it records, so
/// that either both stand or neither does.
pub async fn record(conn: &mut AsyncPgConnection, actor: &Actor, action: &Action) -> Result<Uuid> {
	use crate::schema::audit_entries::dsl;

	let new = NewEntry::new(actor, action, None);
	let id = new.id;
	diesel::insert_into(dsl::audit_entries)
		.values(&new)
		.execute(conn)
		.await
		.map_err(AppError::from)?;
	Ok(id)
}

/// Write an entry ahead of its action, as pending. The connection should commit
/// on its own, so the entry stands whatever becomes of the action.
pub async fn commit_ahead(
	conn: &mut AsyncPgConnection,
	actor: &Actor,
	action: &Action,
) -> Result<Pending> {
	use crate::schema::audit_entries::dsl;

	let new = NewEntry::new(actor, action, Some("pending"));
	let (id, recorded_at): (Uuid, jiff_diesel::Timestamp) = diesel::insert_into(dsl::audit_entries)
		.values(&new)
		.returning((dsl::id, dsl::recorded_at))
		.get_result(conn)
		.await
		.map_err(AppError::from)?;
	Ok(Pending {
		id,
		recorded_at: recorded_at.to_jiff(),
		retention: action.retention(),
	})
}

/// How a pending entry is settled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
	Done,
	Failed,
}

impl Outcome {
	fn as_str(self) -> &'static str {
		match self {
			Self::Done => "done",
			Self::Failed => "failed",
		}
	}
}

/// Settle a pending entry, once. `extra` is merged into its detail, for what the
/// action has learned since, such as the identifier of a credential an outside
/// service issued.
///
/// The row is locked first, so two settlers cannot both succeed. Settled done
/// belongs in the transaction carrying the rest of the action's work; settled
/// failed, on a connection that commits by itself, since that work is rolled
/// back.
pub async fn settle(
	conn: &mut AsyncPgConnection,
	pending: &Pending,
	outcome: Outcome,
	extra: Option<Value>,
) -> Result<()> {
	use crate::schema::audit_entries::dsl;

	let key = dsl::id
		.eq(pending.id)
		.and(dsl::recorded_at.eq(jiff_diesel::Timestamp::from(pending.recorded_at)))
		.and(dsl::retention.eq(pending.retention.as_str()));

	let locked: Option<Uuid> = dsl::audit_entries
		.filter(key)
		.filter(dsl::outcome.eq("pending"))
		.select(dsl::id)
		.for_update()
		.first(conn)
		.await
		.optional()
		.map_err(AppError::from)?;
	if locked.is_none() {
		return Err(AppError::custom(
			"this audit entry is already settled or has lapsed",
		));
	}

	let extra = extra.unwrap_or_else(|| json!({}));
	diesel::update(dsl::audit_entries.filter(key))
		.set((
			dsl::outcome.eq(outcome.as_str()),
			dsl::detail.eq(dsl::detail.concat(extra)),
		))
		.execute(conn)
		.await
		.map_err(AppError::from)?;
	Ok(())
}

/// What to look for.
#[derive(Clone, Debug, Default)]
pub struct Filter {
	pub actor_kind: Option<String>,
	pub actor_id: Option<String>,
	pub action: Option<String>,
	/// A record acted on, by its identifier or by part of the name it had. One
	/// given as a UUID is matched by identifier alone, which the records index
	/// serves; anything else by either.
	pub acted_on: Option<String>,
	/// Entries whose detail contains this.
	pub detail: Option<Value>,
	/// Include routine actions. Without it they are left out, unless one is
	/// asked for by name with [`Self::action`].
	pub include_routine: bool,
	pub since: Option<Timestamp>,
	/// Entries after this one in the log's order, to read the next page. An
	/// entry is placed by when it was recorded and then by its identifier, since
	/// the entries one action records share their time.
	pub after: Option<Cursor>,
	pub limit: i64,
}

/// Where a page of the log ended: the last entry it held.
#[derive(Clone, Copy, Debug)]
pub struct Cursor {
	pub recorded_at: Timestamp,
	pub id: Uuid,
}

/// Whether one of an entry's records has a name containing this. The names are
/// read as one text, a name to a line, which the trigram index on it serves, so
/// a search spanning a line break would match across two names: it has its line
/// breaks taken out.
macro_rules! name_matches {
	($name:expr) => {
		diesel::dsl::sql::<sql_types::Bool>("audit_record_names(records) ILIKE ")
			.bind::<sql_types::Text, _>(crate::like::contains_pattern(
				&$name.replace(['\n', '\r'], " "),
			))
	};
}

/// Entries matching a filter, newest first.
pub async fn find(conn: &mut AsyncPgConnection, filter: &Filter) -> Result<Vec<Entry>> {
	use crate::schema::audit_entries::dsl;

	let mut query = dsl::audit_entries.into_boxed();
	query = query.filter(
		dsl::outcome
			.is_distinct_from("pending")
			.or(
				dsl::recorded_at.le(diesel::dsl::sql::<sql_types::Timestamptz>(
					"now() - interval '1 hour'",
				)),
			),
	);
	if let Some(kind) = &filter.actor_kind {
		query = query.filter(dsl::actor_kind.eq(kind));
	}
	if let Some(id) = &filter.actor_id {
		query = query.filter(dsl::actor_id.eq(id));
	}
	if let Some(action) = &filter.action {
		query = query.filter(dsl::action.eq(action));
	} else if !filter.include_routine {
		query = query.filter(dsl::action.ne_all(routine()));
	}
	match filter.acted_on.as_deref().map(str::trim) {
		None | Some("") => {}
		Some(id) if id.parse::<Uuid>().is_ok() => {
			query = query.filter(dsl::records.contains(json!([{ "id": id }])));
		}
		Some(either) => {
			query = query.filter(
				dsl::records
					.contains(json!([{ "id": either }]))
					.or(name_matches!(either)),
			);
		}
	}
	if let Some(detail) = &filter.detail {
		query = query.filter(dsl::detail.contains(detail.clone()));
	}
	if let Some(since) = filter.since {
		query = query.filter(dsl::recorded_at.ge(jiff_diesel::Timestamp::from(since)));
	}
	if let Some(after) = filter.after {
		let at = jiff_diesel::Timestamp::from(after.recorded_at);
		query = query.filter(
			dsl::recorded_at
				.lt(at)
				.or(dsl::recorded_at.eq(at).and(dsl::id.lt(after.id))),
		);
	}

	let rows: Vec<EntryRow> = query
		.order((dsl::recorded_at.desc(), dsl::id.desc()))
		.limit(filter.limit.clamp(1, 500))
		.select(EntryRow::as_select())
		.load(conn)
		.await
		.map_err(AppError::from)?;
	Ok(rows.into_iter().map(EntryRow::into_entry).collect())
}

/// The entries of the given actions that name a record, by its exact
/// identifier, newest first: those that took place, leaving out any that failed
/// or are not yet settled. From the database alone, so within its retention.
pub async fn naming(
	conn: &mut AsyncPgConnection,
	record_id: &str,
	actions: &[&str],
	since: Option<Timestamp>,
	limit: i64,
) -> Result<Vec<Entry>> {
	use crate::schema::audit_entries::dsl;

	let mut query = dsl::audit_entries
		.filter(dsl::records.contains(json!([{ "id": record_id }])))
		.filter(dsl::action.eq_any(actions))
		.filter(dsl::outcome.is_distinct_from("failed"))
		.filter(dsl::outcome.is_distinct_from("pending"))
		.into_boxed();
	if let Some(since) = since {
		query = query.filter(dsl::recorded_at.ge(jiff_diesel::Timestamp::from(since)));
	}
	let rows: Vec<EntryRow> = query
		.order((dsl::recorded_at.desc(), dsl::id.desc()))
		.limit(limit.clamp(1, 500))
		.select(EntryRow::as_select())
		.load(conn)
		.await
		.map_err(AppError::from)?;
	Ok(rows.into_iter().map(EntryRow::into_entry).collect())
}

/// [`naming`], for every record whose identifier begins with `prefix`: the
/// entries naming any of a family of records, such as every variable at one
/// scope. `within` is a record each of them also names, whose exact identifier
/// narrows the search before the prefix is looked for.
pub async fn naming_prefixed(
	conn: &mut AsyncPgConnection,
	within: &str,
	prefix: &str,
	actions: &[&str],
	since: Option<Timestamp>,
	limit: i64,
) -> Result<Vec<Entry>> {
	use crate::schema::audit_entries::dsl;

	let mut query = dsl::audit_entries
		.filter(dsl::records.contains(json!([{ "id": within }])))
		.filter(
			diesel::dsl::sql::<sql_types::Bool>(
				"EXISTS (SELECT 1 FROM jsonb_array_elements(records) AS r WHERE starts_with(r->>'id', ",
			)
			.bind::<sql_types::Text, _>(prefix.to_owned())
			.sql("))"),
		)
		.filter(dsl::action.eq_any(actions))
		.filter(dsl::outcome.is_distinct_from("failed"))
		.filter(dsl::outcome.is_distinct_from("pending"))
		.into_boxed();
	if let Some(since) = since {
		query = query.filter(dsl::recorded_at.ge(jiff_diesel::Timestamp::from(since)));
	}
	let rows: Vec<EntryRow> = query
		.order((dsl::recorded_at.desc(), dsl::id.desc()))
		.limit(limit.clamp(1, 500))
		.select(EntryRow::as_select())
		.load(conn)
		.await
		.map_err(AppError::from)?;
	Ok(rows.into_iter().map(EntryRow::into_entry).collect())
}

/// One entry, by its identifier, where it took place: one that failed or is
/// not yet settled is none.
pub async fn get_done(conn: &mut AsyncPgConnection, id: Uuid) -> Result<Option<Entry>> {
	use crate::schema::audit_entries::dsl;

	let row: Option<EntryRow> = dsl::audit_entries
		.filter(dsl::id.eq(id))
		.filter(dsl::outcome.is_distinct_from("failed"))
		.filter(dsl::outcome.is_distinct_from("pending"))
		.select(EntryRow::as_select())
		.first(conn)
		.await
		.optional()
		.map_err(AppError::from)?;
	Ok(row.map(EntryRow::into_entry))
}

/// Fill in each operator's profile picture from the cache of what Tailscale last
/// said, where it has one. For the operator interface, which shows them; the
/// fleet query interface, open beyond administrators, has no use for them.
pub async fn with_pictures<'a>(
	conn: &mut AsyncPgConnection,
	actors: impl Iterator<Item = &'a mut Actor>,
) -> Result<()> {
	let mut actors: Vec<&mut Actor> = actors.collect();
	let logins: Vec<&str> = actors
		.iter()
		.filter_map(|actor| match &**actor {
			Actor::Operator { login, .. } => Some(login.as_str()),
			_ => None,
		})
		.collect();
	let known = crate::tailscale_users::TailscaleUser::by_logins(conn, &logins).await?;
	for actor in actors.iter_mut() {
		if let Actor::Operator {
			login, profile_pic, ..
		} = &mut **actor
		{
			*profile_pic = known
				.get(login.as_str())
				.and_then(|user| user.profile_pic.clone());
		}
	}
	Ok(())
}

/// How many entries of an action carry each value of one key of their detail,
/// over a window. This is how a count per signing key, or per anything else an
/// action puts in its detail, is read. An entry whose detail holds no value for
/// the key, or holds it as null, is not counted.
pub async fn count_by_detail(
	conn: &mut AsyncPgConnection,
	action: &str,
	key: &str,
	since: Timestamp,
	until: Timestamp,
) -> Result<BTreeMap<String, i64>> {
	#[derive(QueryableByName)]
	struct Row {
		#[diesel(sql_type = sql_types::Text)]
		value: String,
		#[diesel(sql_type = sql_types::BigInt)]
		entries: i64,
	}

	let rows: Vec<Row> = diesel::sql_query(
		"SELECT detail ->> $2 AS value, count(*) AS entries \
		 FROM audit_entries \
		 WHERE action = $1 AND recorded_at >= $3 AND recorded_at < $4 \
		   AND detail ->> $2 IS NOT NULL \
		   AND (outcome IS DISTINCT FROM 'pending' OR recorded_at <= now() - interval '1 hour') \
		 GROUP BY 1",
	)
	.bind::<sql_types::Text, _>(action)
	.bind::<sql_types::Text, _>(key)
	.bind::<sql_types::Timestamptz, _>(jiff_diesel::Timestamp::from(since))
	.bind::<sql_types::Timestamptz, _>(jiff_diesel::Timestamp::from(until))
	.load(conn)
	.await
	.map_err(AppError::from)?;
	Ok(rows
		.into_iter()
		.map(|row| (row.value, row.entries))
		.collect())
}

/// Who has acted in a window, each actor once, as they last appeared: what an
/// actor filter offers.
///
/// Walks the actor index one actor at a time rather than reading every entry in
/// the window, so it costs what the number of actors does, not the volume of
/// the log.
pub async fn actors(conn: &mut AsyncPgConnection, since: Timestamp) -> Result<Vec<Actor>> {
	#[derive(QueryableByName)]
	struct Row {
		#[diesel(sql_type = sql_types::Text)]
		actor_kind: String,
		#[diesel(sql_type = sql_types::Text)]
		actor_id: String,
		#[diesel(sql_type = sql_types::Nullable<sql_types::Text>)]
		actor_name: Option<String>,
		#[diesel(sql_type = sql_types::Nullable<sql_types::Text>)]
		actor_role: Option<String>,
		#[diesel(sql_type = sql_types::Nullable<sql_types::Uuid>)]
		actor_application_id: Option<Uuid>,
		#[diesel(sql_type = sql_types::Nullable<sql_types::Text>)]
		actor_node: Option<String>,
	}

	let rows: Vec<Row> = diesel::sql_query(
		"WITH RECURSIVE seen AS ( \
		   (SELECT actor_kind, actor_id FROM audit_entries \
		    WHERE recorded_at >= $1 ORDER BY actor_kind, actor_id LIMIT 1) \
		   UNION ALL \
		   SELECT next.actor_kind, next.actor_id FROM seen, LATERAL ( \
		     SELECT actor_kind, actor_id FROM audit_entries \
		     WHERE (actor_kind, actor_id) > (seen.actor_kind, seen.actor_id) \
		       AND recorded_at >= $1 \
		     ORDER BY actor_kind, actor_id LIMIT 1 \
		   ) AS next \
		 ) \
		 SELECT seen.actor_kind, seen.actor_id, latest.actor_name, latest.actor_role, \
		        latest.actor_application_id, latest.actor_node \
		 FROM seen, LATERAL ( \
		   SELECT actor_name, actor_role, actor_application_id, actor_node FROM audit_entries \
		   WHERE actor_kind = seen.actor_kind AND actor_id = seen.actor_id \
		     AND recorded_at >= $1 \
		   ORDER BY recorded_at DESC LIMIT 1 \
		 ) AS latest \
		 ORDER BY seen.actor_kind, seen.actor_id",
	)
	.bind::<sql_types::Timestamptz, _>(jiff_diesel::Timestamp::from(since))
	.load(conn)
	.await
	.map_err(AppError::from)?;
	let mut actors: Vec<Actor> = rows
		.into_iter()
		.map(|row| {
			Actor::from_columns(
				&row.actor_kind,
				row.actor_id,
				row.actor_name,
				row.actor_role,
				row.actor_application_id,
				row.actor_node,
			)
		})
		.collect();
	with_pictures(conn, actors.iter_mut()).await?;
	Ok(actors)
}

/// Every action in the catalogue with what it is called to an operator, and
/// whether it is routine.
pub fn catalogue() -> Vec<(&'static str, String, Tier)> {
	LABELS
		.iter()
		.map(|(name, label, tier)| (*name, (*label).to_owned(), *tier))
		.collect()
}
