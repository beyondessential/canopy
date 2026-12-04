use base64::Engine;
use commons_errors::{AppError, Result};
use diesel::QueryableByName;
use diesel::prelude::*;
use diesel_async::{AsyncConnection, AsyncPgConnection, RunQueryDsl};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

use crate::access::{
	credentials::{Credential, CredentialKind},
	principals::{Principal, PrincipalKind},
};

/// The kinds of principal that authenticate to the device API.
// spec: DTR#device
const DEVICE_KINDS: [&str; 3] = ["machine", "service", "ci_workflow"];

/// A principal that authenticates to the device API, with the credentials and
/// roles that make it a device read separately (see [`DeviceWithInfo`]).
// spec: DTR#device
#[derive(Clone, Debug, Serialize, Deserialize, Queryable, Selectable)]
#[diesel(table_name = crate::schema::principals)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct Device {
	/// The ID of the device, which is its principal's.
	pub id: Uuid,

	/// The created timestamp.
	#[diesel(deserialize_as = jiff_diesel::Timestamp, serialize_as = jiff_diesel::Timestamp)]
	pub created_at: Timestamp,

	/// The updated timestamp.
	#[diesel(deserialize_as = jiff_diesel::Timestamp, serialize_as = jiff_diesel::Timestamp)]
	pub updated_at: Timestamp,

	/// What kind of principal the device is: a machine's, or a service.
	pub kind: PrincipalKind,

	/// The principal's name.
	pub name: String,
}

/// The tailnet node a device's tailnet node credential names, used to attach a
/// device to a tailnet node either on auto-discovery or via an admin
/// pre-attach.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TailscaleIdentity {
	/// Stable Tailscale node ID (e.g. `nodekey:abc...`).
	pub node_id: String,
	/// Tailscale-side hostname (e.g. `device-01.tailnet.ts.net`). Mirrors the
	/// control plane for display; not load-bearing for auth.
	pub node_name: Option<String>,
	/// Tailnet the node belongs to. Same caveat as above.
	pub tailnet: Option<String>,
}

/// An enrolled key credential of a device, as the device pages show it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DeviceKey {
	/// The ID of the credential.
	pub id: Uuid,

	/// When the key was added.
	pub created_at: Timestamp,

	/// The device this key belongs to.
	pub device_id: Uuid,

	/// The public key data in PublicKeyInfo form.
	///
	/// This is the RFC 5280, Section 4.1.2.7 form of the public key as contained by X.509
	/// certificates or by RFC 7250 Raw Public Keys.
	///
	/// This contains both the public key and its algorithm, and is extensible to support all types
	/// of keys that TLS or X.509 in general can support.
	pub key_data: Vec<u8>,

	/// Optional name/description for the key.
	pub name: Option<String>,

	/// Whether this key is active: its credential is not revoked.
	pub is_active: bool,

	/// When the credential last matched a request, which for an enrolled key is
	/// when it last authenticated over mutual TLS.
	// spec: TSI#encryption
	pub last_authenticated_at: Option<Timestamp>,
}

#[derive(Queryable, Selectable)]
#[diesel(table_name = crate::schema::credentials)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct KeyRow {
	id: Uuid,
	#[diesel(deserialize_as = jiff_diesel::Timestamp)]
	created_at: Timestamp,
	principal_id: Uuid,
	key_data: Option<Vec<u8>>,
	name: Option<String>,
	#[diesel(deserialize_as = jiff_diesel::NullableTimestamp)]
	revoked_at: Option<Timestamp>,
	#[diesel(deserialize_as = jiff_diesel::NullableTimestamp)]
	last_matched_at: Option<Timestamp>,
}

impl From<KeyRow> for DeviceKey {
	fn from(row: KeyRow) -> Self {
		Self {
			id: row.id,
			created_at: row.created_at,
			device_id: row.principal_id,
			key_data: row.key_data.unwrap_or_default(),
			name: row.name,
			is_active: row.revoked_at.is_none(),
			last_authenticated_at: row.last_matched_at,
		}
	}
}

/// A new device principal. Its name is provisional, from its kind and the start
/// of its id, until something better names it.
#[derive(Insertable)]
#[diesel(table_name = crate::schema::principals)]
struct NewDevice {
	id: Uuid,
	kind: &'static str,
	name: String,
}

impl NewDevice {
	fn new(kind: PrincipalKind) -> Self {
		let id = Uuid::new_v4();
		Self {
			id,
			kind: kind.as_str(),
			name: format!("{kind}-{}", &id.to_string()[..8]),
		}
	}
}

/// Device with its keys, tailnet identity, roles and latest connection info for
/// management purposes.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DeviceWithInfo {
	pub device: Device,
	pub keys: Vec<DeviceKey>,
	/// The tailnet node its live tailnet node credential names.
	pub tailnet: Option<TailscaleIdentity>,
	/// The names of the roles it holds directly and that have not ended.
	pub roles: Vec<String>,
	pub latest_connection: Option<DeviceConnection>,
}

/// The live tailnet node credential of each of `ids`.
async fn tailnet_identities(
	db: &mut AsyncPgConnection,
	ids: &[Uuid],
) -> Result<HashMap<Uuid, TailscaleIdentity>> {
	use crate::schema::credentials as c;

	let rows: Vec<(Uuid, Option<String>, Option<String>, Option<String>)> = c::table
		.filter(c::principal_id.eq_any(ids))
		.filter(c::kind.eq("tailnet_node"))
		.filter(c::revoked_at.is_null())
		.select((c::principal_id, c::node_id, c::node_name, c::tailnet))
		.load(db)
		.await
		.map_err(AppError::from)?;
	Ok(rows
		.into_iter()
		.filter_map(|(id, node_id, node_name, tailnet)| {
			node_id.map(|node_id| {
				(
					id,
					TailscaleIdentity {
						node_id,
						node_name,
						tailnet,
					},
				)
			})
		})
		.collect())
}

impl Device {
	/// The device that holds `key` as an active key.
	pub async fn from_key(db: &mut AsyncPgConnection, key: &[u8]) -> Result<Option<Self>> {
		Self::by_key(db, key, true).await
	}

	/// Like [`Self::from_key`] but matches revoked keys too. Used by enrollment
	/// to rebind a returning box to its existing device row (whose key was
	/// deactivated on the prior server's archival) rather than spawning a
	/// duplicate identity.
	pub async fn from_key_any_state(
		db: &mut AsyncPgConnection,
		key: &[u8],
	) -> Result<Option<Self>> {
		Self::by_key(db, key, false).await
	}

	async fn by_key(db: &mut AsyncPgConnection, key: &[u8], live: bool) -> Result<Option<Self>> {
		use crate::schema::{credentials as c, principals};

		let mut query = principals::table
			.inner_join(c::table.on(c::principal_id.eq(principals::id)))
			.filter(c::kind.eq("enrolled_key"))
			.filter(c::key_data.eq(key))
			.select(Self::as_select())
			.into_boxed();
		if live {
			query = query.filter(c::revoked_at.is_null());
		}
		query.first(db).await.optional().map_err(AppError::from)
	}

	/// Create a machine device with an initial key. This is the enrollment path,
	/// which only ever makes machine principals.
	// spec: DTR#enrolment
	pub async fn create(db: &mut AsyncPgConnection, key: Vec<u8>) -> Result<Self> {
		use crate::schema::principals;

		let device: Self = diesel::insert_into(principals::table)
			.values(NewDevice::new(PrincipalKind::Machine))
			.returning(Self::as_select())
			.get_result(db)
			.await
			.map_err(AppError::from)?;

		DeviceKey::create(
			db,
			device.id,
			key,
			Some("Initial Key".to_string()),
			"enrolment",
		)
		.await?;

		Ok(device)
	}

	/// The device whose live tailnet node credential names `node_id`.
	pub async fn from_tailscale_node_id(
		db: &mut AsyncPgConnection,
		node_id: &str,
	) -> Result<Option<Self>> {
		use crate::schema::{credentials as c, principals};

		principals::table
			.inner_join(c::table.on(c::principal_id.eq(principals::id)))
			.filter(c::kind.eq("tailnet_node"))
			.filter(c::revoked_at.is_null())
			.filter(c::node_id.eq(node_id))
			.select(Self::as_select())
			.first(db)
			.await
			.optional()
			.map_err(AppError::from)
	}

	/// Insert a machine principal holding `identity` as a tailnet node
	/// credential, with no enrolled key. Used by the operator attach flow, which
	/// trusts the tailnet identity as a machine.
	// spec: DTR#tailnet-attachment
	pub async fn create_with_tailscale(
		db: &mut AsyncPgConnection,
		identity: TailscaleIdentity,
		by: &str,
	) -> Result<Self> {
		use crate::schema::principals;

		db.transaction::<_, AppError, _>(async |conn| {
			let device: Self = diesel::insert_into(principals::table)
				.values(NewDevice::new(PrincipalKind::Machine))
				.returning(Self::as_select())
				.get_result(conn)
				.await
				.map_err(AppError::from)?;
			Self::attach_tailscale(conn, device.id, identity, by).await?;
			Ok(device)
		})
		.await
	}

	/// Attach a tailnet identity to an existing device, as a tailnet node
	/// credential. Used by the admin "attach Tailscale identity" workflow when
	/// the operator knows a device is about to come online over the tailnet (or
	/// is being moved off mTLS).
	///
	/// If another device already holds this `node_id`, this returns
	/// `DeviceTailscaleNodeAlreadyClaimed` and the operator must reach for the
	/// merge flow. A device that already holds one has it replaced.
	// spec: DTR#tailnet-attachment
	pub async fn attach_tailscale(
		db: &mut AsyncPgConnection,
		device_id: Uuid,
		identity: TailscaleIdentity,
		by: &str,
	) -> Result<()> {
		db.transaction::<_, AppError, _>(async |conn| {
			let conflict = Self::from_tailscale_node_id(conn, &identity.node_id).await?;
			if conflict.is_some_and(|holder| holder.id != device_id) {
				return Err(AppError::DeviceTailscaleNodeAlreadyClaimed);
			}

			Self::detach_tailscale(conn, device_id, by).await?;
			let principal = Principal::get(conn, device_id).await?;
			Credential::add(
				conn,
				&principal,
				None,
				by,
				CredentialKind::TailnetNode {
					node_id: identity.node_id,
					node_name: identity.node_name,
					tailnet: identity.tailnet,
				},
			)
			.await?;
			Ok(())
		})
		.await
	}

	/// Revoke the device's tailnet node credential. The opposite of
	/// `attach_tailscale`; leaves the device otherwise untouched (keys, roles,
	/// machine binding all stay).
	// spec: DTR#revocation
	pub async fn detach_tailscale(
		db: &mut AsyncPgConnection,
		device_id: Uuid,
		by: &str,
	) -> Result<()> {
		use crate::schema::credentials as c;

		diesel::update(
			c::table
				.filter(c::principal_id.eq(device_id))
				.filter(c::kind.eq("tailnet_node"))
				.filter(c::revoked_at.is_null()),
		)
		.set((
			c::revoked_at.eq(Some(jiff_diesel::Timestamp::from(Timestamp::now()))),
			c::revoked_by.eq(by),
		))
		.execute(db)
		.await
		.map_err(AppError::from)?;
		Ok(())
	}

	/// Merge `source_id` into `target_id`: every foreign-key reference
	/// to `source_id` is re-parented to `target_id`, then `source_id`
	/// is deleted. Runs in a single transaction.
	///
	/// Conflict cases (returns [`AppError::DeviceMergeConflict`]):
	///
	/// - Both source and target hold a tailnet identity. The
	///   operator must `detach_tailscale` on one side first.
	/// - Both source and target are bound to a machine
	///   (`machines.device_id`). The operator must clear one
	///   `machines.device_id` first; otherwise the unique constraint
	///   would fail during the rewrite.
	/// - A machine is bound to either and the target is not a machine
	///   principal.
	///
	/// The target keeps its holdings, and the source's end with it. If only the
	/// source has a tailnet identity, the merge adopts it onto the target.
	// spec: DTR#device-administration
	pub async fn merge_into(
		db: &mut AsyncPgConnection,
		source_id: Uuid,
		target_id: Uuid,
	) -> Result<()> {
		use crate::schema::{
			artifacts, credentials, device_connections, issues, machines, principals, statuses,
			versions,
		};

		if source_id == target_id {
			return Err(AppError::custom(
				"merge_into: source and target are the same",
			));
		}

		db.transaction::<_, AppError, _>(async |conn| {
			let target: Self = principals::table
				.select(Self::as_select())
				.filter(principals::id.eq(target_id))
				.first(conn)
				.await
				.map_err(AppError::from)?;
			principals::table
				.filter(principals::id.eq(source_id))
				.count()
				.get_result::<i64>(conn)
				.await
				.map_err(AppError::from)?;

			let identities = tailnet_identities(conn, &[source_id, target_id]).await?;
			if identities.contains_key(&source_id) && identities.contains_key(&target_id) {
				return Err(AppError::DeviceMergeConflict);
			}

			let source_machine_count: i64 = machines::table
				.filter(machines::device_id.eq(source_id))
				.count()
				.get_result(conn)
				.await
				.map_err(AppError::from)?;
			let target_machine_count: i64 = machines::table
				.filter(machines::device_id.eq(target_id))
				.count()
				.get_result(conn)
				.await
				.map_err(AppError::from)?;
			if source_machine_count > 0 && target_machine_count > 0 {
				return Err(AppError::DeviceMergeConflict);
			}
			// A device that belongs to a machine is a machine principal.
			// spec: FLT#cardinality
			if (source_machine_count > 0 || target_machine_count > 0)
				&& target.kind != PrincipalKind::Machine
			{
				return Err(AppError::DeviceMergeConflict);
			}

			// Every credential moves across, the tailnet node one included: the
			// conflict check above ruled out both holding one. Naming the kinds
			// here would cascade away the ones left behind when the source goes,
			// losing a tag or a GitHub Actions claim rather than moving it.
			diesel::update(credentials::table.filter(credentials::principal_id.eq(source_id)))
				.set(credentials::principal_id.eq(target_id))
				.execute(conn)
				.await
				.map_err(AppError::from)?;

			diesel::update(
				device_connections::table.filter(device_connections::device_id.eq(source_id)),
			)
			.set(device_connections::device_id.eq(target_id))
			.execute(conn)
			.await
			.map_err(AppError::from)?;
			diesel::update(artifacts::table.filter(artifacts::device_id.eq(source_id)))
				.set(artifacts::device_id.eq(target_id))
				.execute(conn)
				.await
				.map_err(AppError::from)?;
			diesel::update(issues::table.filter(issues::device_id.eq(source_id)))
				.set(issues::device_id.eq(target_id))
				.execute(conn)
				.await
				.map_err(AppError::from)?;
			diesel::update(statuses::table.filter(statuses::device_id.eq(source_id)))
				.set(statuses::device_id.eq(target_id))
				.execute(conn)
				.await
				.map_err(AppError::from)?;
			diesel::update(versions::table.filter(versions::device_id.eq(source_id)))
				.set(versions::device_id.eq(target_id))
				.execute(conn)
				.await
				.map_err(AppError::from)?;

			// machines.device_id is UNIQUE. We already ruled out the
			// both-bound case above; here the only writers are source-bound
			// (rewrite to target) or neither (no-op).
			diesel::update(machines::table.filter(machines::device_id.eq(source_id)))
				.set(machines::device_id.eq(target_id))
				.execute(conn)
				.await
				.map_err(AppError::from)?;

			// The records that name a device without cascading from it.
			for statement in [
				"UPDATE backup_credential_issuances SET device_id = $2 WHERE device_id = $1",
				"UPDATE backup_run_progress SET device_id = $2 WHERE device_id = $1",
				"UPDATE backup_runs SET device_id = $2 WHERE device_id = $1",
				"UPDATE backup_restore_checks SET consumer_device_id = $2 WHERE consumer_device_id = $1",
				"UPDATE restore_replicas SET consumer_device_id = $2 WHERE consumer_device_id = $1",
				"UPDATE kubernetes_clusters SET relay_identity_id = $2 WHERE relay_identity_id = $1",
			] {
				diesel::sql_query(statement)
					.bind::<diesel::sql_types::Uuid, _>(source_id)
					.bind::<diesel::sql_types::Uuid, _>(target_id)
					.execute(conn)
					.await
					.map_err(AppError::from)?;
			}

			// Finally, delete the source principal, and with it its holdings and
			// the credentials left on it.
			diesel::delete(principals::table.filter(principals::id.eq(source_id)))
				.execute(conn)
				.await
				.map_err(AppError::from)?;

			Ok(())
		})
		.await
	}

	/// The devices of `ids` with their keys, tailnet identity, roles and latest
	/// connection: every key where `all_keys`, otherwise the active ones.
	async fn with_info(
		db: &mut AsyncPgConnection,
		ids: &[Uuid],
		all_keys: bool,
	) -> Result<Vec<DeviceWithInfo>> {
		use crate::schema::principals;

		let devices: Vec<Self> = principals::table
			.select(Self::as_select())
			.filter(principals::id.eq_any(ids))
			.order(principals::created_at.desc())
			.load(db)
			.await
			.map_err(AppError::from)?;
		Self::assemble(db, devices, all_keys).await
	}

	async fn assemble(
		db: &mut AsyncPgConnection,
		devices: Vec<Self>,
		all_keys: bool,
	) -> Result<Vec<DeviceWithInfo>> {
		use crate::schema::{holdings, roles};

		let ids: Vec<Uuid> = devices.iter().map(|d| d.id).collect();

		let mut keys_by_device: HashMap<Uuid, Vec<DeviceKey>> = HashMap::new();
		for key in DeviceKey::of_devices(db, &ids, all_keys).await? {
			keys_by_device.entry(key.device_id).or_default().push(key);
		}

		let mut tailnet = tailnet_identities(db, &ids).await?;

		let held: Vec<(Uuid, String)> = holdings::table
			.inner_join(roles::table)
			.filter(holdings::principal_id.eq_any(&ids))
			.filter(roles::suspended_at.is_null())
			.filter(
				holdings::ends_at
					.is_null()
					.or(holdings::ends_at.gt(Some(jiff_diesel::Timestamp::from(Timestamp::now())))),
			)
			.order(roles::name)
			.select((holdings::principal_id, roles::name))
			.load(db)
			.await
			.map_err(AppError::from)?;
		let mut roles_by_device: HashMap<Uuid, Vec<String>> = HashMap::new();
		for (id, role) in held {
			roles_by_device.entry(id).or_default().push(role);
		}

		let mut connections_by_device: HashMap<Uuid, DeviceConnection> =
			DeviceConnection::get_latest_from_device_ids(db, ids.iter().copied())
				.await?
				.into_iter()
				.map(|connection| (connection.device_id, connection))
				.collect();

		Ok(devices
			.into_iter()
			.map(|device| DeviceWithInfo {
				keys: keys_by_device.remove(&device.id).unwrap_or_default(),
				tailnet: tailnet.remove(&device.id),
				roles: roles_by_device.remove(&device.id).unwrap_or_default(),
				latest_connection: connections_by_device.remove(&device.id),
				device,
			})
			.collect())
	}

	/// Get a single device by ID with its keys and latest connection info.
	pub async fn get_with_info(
		db: &mut AsyncPgConnection,
		device_id: Uuid,
	) -> Result<DeviceWithInfo> {
		// All keys, active and inactive: the detail view shows disabled keys
		// (greyed, re-enableable), active first then oldest-first.
		Self::with_info(db, &[device_id], true)
			.await?
			.into_iter()
			.next()
			.ok_or_else(|| AppError::from(diesel::result::Error::NotFound))
	}

	/// List all devices with their keys and latest connection info.
	pub async fn list_trusted_with_info(db: &mut AsyncPgConnection) -> Result<Vec<DeviceWithInfo>> {
		Self::list_trusted_with_info_paginated(db, i64::MAX, 0).await
	}

	/// The principals that hold `role` directly, newest first. Used to list
	/// restore consumers (principals holding `restore-consumer`) for the
	/// operator's replica forms.
	pub async fn list_holding(db: &mut AsyncPgConnection, role: &str) -> Result<Vec<Self>> {
		use crate::schema::{holdings, principals, roles};

		// A holding is live while its role is and its end has not passed, so a
		// suspended role or a lapsed holding takes the principal off the list
		// rather than offering one the access layer refuses.
		principals::table
			.inner_join(holdings::table.on(holdings::principal_id.eq(principals::id)))
			.inner_join(roles::table.on(roles::id.eq(holdings::role_id)))
			.filter(roles::name.eq(role))
			.filter(roles::suspended_at.is_null())
			.filter(
				holdings::ends_at
					.is_null()
					.or(holdings::ends_at.gt(Some(jiff_diesel::Timestamp::from(Timestamp::now())))),
			)
			.select(Self::as_select())
			.distinct()
			.order(principals::created_at.desc())
			.load(db)
			.await
			.map_err(AppError::from)
	}

	/// List devices with pagination.
	pub async fn list_trusted_with_info_paginated(
		db: &mut AsyncPgConnection,
		limit: i64,
		offset: i64,
	) -> Result<Vec<DeviceWithInfo>> {
		use crate::schema::principals;

		let devices: Vec<Self> = principals::table
			.select(Self::as_select())
			.filter(principals::kind.eq_any(DEVICE_KINDS))
			.order(principals::created_at.desc())
			.limit(limit)
			.offset(offset)
			.load(db)
			.await
			.map_err(AppError::from)?;
		Self::assemble(db, devices, false).await
	}

	/// Count all devices.
	pub async fn count_trusted(db: &mut AsyncPgConnection) -> Result<i64> {
		use crate::schema::principals;
		use diesel::dsl::count_star;

		principals::table
			.filter(principals::kind.eq_any(DEVICE_KINDS))
			.select(count_star())
			.first(db)
			.await
			.map_err(AppError::from)
	}

	/// Revoke a device's access: deactivate its keys and detach any tailnet
	/// identity, so it can no longer authenticate by either path. The principal
	/// is kept, with its holdings, for history; re-granting access means
	/// provisioning a fresh credential or re-enrolling.
	// spec: DTR#revocation
	pub async fn revoke(db: &mut AsyncPgConnection, device_id: Uuid, by: &str) -> Result<()> {
		db.transaction::<_, AppError, _>(async |conn| {
			Self::deactivate_keys(conn, device_id, by).await?;
			Self::detach_tailscale(conn, device_id, by).await?;
			Ok(())
		})
		.await
	}

	/// Add (or re-activate) an mTLS key on a device that has no *other* active
	/// key. Idempotent if the key is already active on this device. Refuses if
	/// the device already carries a different active key: adding a second
	/// credential to an already-keyed (e.g. already-enrolled) device is an
	/// operator action, not something an enrolling box may do.
	// spec: DTR#enrolment
	pub async fn add_key(db: &mut AsyncPgConnection, device_id: Uuid, key: Vec<u8>) -> Result<()> {
		let active: Vec<DeviceKey> = DeviceKey::find_by_device(db, device_id).await?;
		if active.iter().any(|k| k.key_data == key) {
			return Ok(());
		}
		if !active.is_empty() {
			return Err(AppError::Conflict(format!(
				"device {device_id} already has an active key; refusing to add another during enrollment",
			)));
		}

		// Re-activate a previously-deactivated copy of this exact key if present
		// (returning box), else insert a fresh row.
		let previous = DeviceKey::of_devices(db, &[device_id], true)
			.await?
			.into_iter()
			.find(|k| k.key_data == key);
		match previous {
			Some(previous) => DeviceKey::reactivate(db, previous.id).await?,
			None => {
				DeviceKey::create(
					db,
					device_id,
					key,
					Some("Enrollment key".to_string()),
					"enrolment",
				)
				.await?;
			}
		}
		Ok(())
	}

	/// Bulk-fetch the Tailscale hostname for each given device that has one.
	/// Used to derive a display URL for applications that have no stored URL but
	/// are bound to a tailnet node.
	pub async fn tailscale_names_by_ids(
		db: &mut AsyncPgConnection,
		ids: &[Uuid],
	) -> Result<HashMap<Uuid, String>> {
		if ids.is_empty() {
			return Ok(HashMap::new());
		}
		Ok(tailnet_identities(db, ids)
			.await?
			.into_iter()
			.filter_map(|(id, identity)| identity.node_name.map(|name| (id, name)))
			.collect())
	}

	/// Deactivate all of a device's keys. Used on machine archival so a
	/// decommissioned box's key cannot silently re-authenticate; re-enrollment
	/// must go through the gated token + proof-of-possession flow.
	pub async fn deactivate_keys(
		db: &mut AsyncPgConnection,
		device_id: Uuid,
		by: &str,
	) -> Result<()> {
		use crate::schema::credentials as c;

		diesel::update(
			c::table
				.filter(c::principal_id.eq(device_id))
				.filter(c::kind.eq("enrolled_key"))
				.filter(c::revoked_at.is_null()),
		)
		.set((
			c::revoked_at.eq(Some(jiff_diesel::Timestamp::from(Timestamp::now()))),
			c::revoked_by.eq(by),
		))
		.execute(db)
		.await
		.map_err(AppError::from)?;
		Ok(())
	}

	/// Search devices by key data (supports partial matches).
	pub async fn search_by_key(
		db: &mut AsyncPgConnection,
		query: &str,
	) -> Result<Vec<DeviceWithInfo>> {
		use diesel::sql_query;
		use diesel::sql_types::{Binary, Uuid as SqlUuid};

		// Try different search strategies
		let mut matching_device_ids: Vec<Uuid> = Vec::new();

		#[derive(QueryableByName)]
		struct MatchingDevice {
			#[diesel(sql_type = SqlUuid)]
			device_id: Uuid,
		}

		// Strategy 1: Try hex decode and binary search
		if let Ok(hex_bytes) = hex::decode(query.replace([' ', ':'], "")) {
			let hex_matches: Vec<Uuid> = sql_query(
				"SELECT DISTINCT principal_id AS device_id FROM credentials
				 WHERE kind = 'enrolled_key' AND revoked_at IS NULL AND position($1 in key_data) > 0",
			)
			.bind::<Binary, _>(&hex_bytes)
			.load::<MatchingDevice>(db)
			.await
			.map_err(AppError::from)?
			.into_iter()
			.map(|m| m.device_id)
			.collect();
			matching_device_ids.extend(hex_matches);
		}

		// Strategy 2: For PEM format, extract base64 and decode
		// Handle both newline-separated and space-separated PEM (from text input fields)
		if query.contains("-----BEGIN") && query.contains("-----END") {
			// Extract everything between BEGIN and END markers
			let begin_marker = "-----BEGIN";
			let end_marker = "-----END";

			if let Some(begin_pos) = query.find(begin_marker)
				&& let Some(end_pos) = query.find(end_marker)
			{
				// Get the content between the markers
				// Find the end of the BEGIN header line
				let begin_header_end = if let Some(newline_pos) = query[begin_pos..].find('\n') {
					begin_pos + newline_pos + 1
				} else {
					// For space-separated PEM, find the end of the header
					// Look for "-----" after the key type (e.g., "PUBLIC KEY-----")
					let after_begin = begin_pos + begin_marker.len(); // Skip "-----BEGIN"
					if let Some(end_marker_pos) = query[after_begin..].find("-----") {
						let header_end = after_begin + end_marker_pos + 5; // +5 for "-----"
						// Find the first space after the complete header
						if let Some(space_pos) = query[header_end..].find(' ') {
							header_end + space_pos + 1
						} else {
							header_end
						}
					} else {
						begin_pos
					}
				};
				let content_start = begin_header_end;

				let pem_content = &query[content_start..end_pos];

				// Check if this is malformed PEM with indented base64 lines
				// Only reject multi-line PEM with indented content, not space-separated single-line PEM
				let lines: Vec<&str> = pem_content.lines().collect();
				let has_indented_lines = lines.len() > 1
					&& lines.iter().any(|line| {
						let trimmed = line.trim();
						!trimmed.is_empty()
							&& !trimmed.starts_with("-----")
							&& line.starts_with([' ', '\t'])
					});

				if !has_indented_lines {
					// Remove any remaining header/footer fragments and whitespace
					let base64_part = pem_content
						.split_whitespace()
						.filter(|part| !part.starts_with("-----") && !part.is_empty())
						.collect::<Vec<_>>()
						.join("");

					if let Ok(decoded) = base64::prelude::BASE64_STANDARD.decode(base64_part) {
						let pem_matches: Vec<Uuid> = sql_query(
							"SELECT DISTINCT principal_id AS device_id FROM credentials
								 WHERE kind = 'enrolled_key' AND revoked_at IS NULL AND position($1 in key_data) > 0",
						)
						.bind::<Binary, _>(&decoded)
						.load::<MatchingDevice>(db)
						.await
						.map_err(AppError::from)?
						.into_iter()
						.map(|m| m.device_id)
						.collect();
						matching_device_ids.extend(pem_matches);
					}
				}
			}
		}

		// Strategy 3: Base64 string search by encoding PostgreSQL binary data
		// PostgreSQL's encode() adds line breaks every 76 chars, so we need to remove them
		if query.len() > 3
			&& query
				.chars()
				.all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '/' || c == '=')
		{
			let base64_matches: Vec<Uuid> = sql_query(
				"SELECT DISTINCT principal_id AS device_id FROM credentials
				 WHERE kind = 'enrolled_key' AND revoked_at IS NULL
				   AND replace(encode(key_data, 'base64'), E'\\n', '') LIKE '%' || $1 || '%'",
			)
			.bind::<diesel::sql_types::Text, _>(query)
			.load::<MatchingDevice>(db)
			.await
			.map_err(AppError::from)?
			.into_iter()
			.map(|m| m.device_id)
			.collect();
			matching_device_ids.extend(base64_matches);
		}

		// Strategy 4: Raw byte search as fallback
		if matching_device_ids.is_empty() {
			let raw_matches: Vec<Uuid> = sql_query(
				"SELECT DISTINCT principal_id AS device_id FROM credentials
				 WHERE kind = 'enrolled_key' AND revoked_at IS NULL AND position($1 in key_data) > 0",
			)
			.bind::<Binary, _>(query.as_bytes())
			.load::<MatchingDevice>(db)
			.await
			.map_err(AppError::from)?
			.into_iter()
			.map(|m| m.device_id)
			.collect();
			matching_device_ids.extend(raw_matches);
		}

		// Remove duplicates
		matching_device_ids.sort();
		matching_device_ids.dedup();

		if matching_device_ids.is_empty() {
			return Ok(vec![]);
		}

		Self::with_info(db, &matching_device_ids, false).await
	}

	/// Search devices by key name.
	pub async fn search_by_key_name(
		db: &mut AsyncPgConnection,
		query: &str,
	) -> Result<Vec<DeviceWithInfo>> {
		use crate::schema::credentials as c;

		let device_ids: Vec<Uuid> = c::table
			.select(c::principal_id)
			.filter(c::kind.eq("enrolled_key"))
			.filter(c::name.ilike(format!("%{}%", query)))
			.distinct()
			.load::<Uuid>(db)
			.await?;

		Self::with_info(db, &device_ids, false).await
	}

	/// Search devices by connection IP.
	pub async fn search_by_connection_ip(
		db: &mut AsyncPgConnection,
		query: &str,
	) -> Result<Vec<DeviceWithInfo>> {
		use diesel::sql_query;
		use diesel::sql_types::Uuid as SqlUuid;

		#[derive(QueryableByName)]
		struct DeviceIdResult {
			#[diesel(sql_type = SqlUuid)]
			device_id: Uuid,
		}

		// Bounded by created_at so partition pruning engages; without this the
		// LIKE is applied to every weekly partition's full contents. Even with
		// the bound this remains a seq scan within the recent partitions —
		// LIKE on ip::text can't use any index — but the search space shrinks
		// from "all history" to "last 90 days".
		let device_ids: Vec<Uuid> = sql_query(
			"SELECT DISTINCT device_id FROM device_connections \
			 WHERE created_at >= NOW() - INTERVAL '90 days' AND ip::text LIKE $1",
		)
		.bind::<diesel::sql_types::Text, _>(format!("%{}%", query))
		.load::<DeviceIdResult>(db)
		.await?
		.into_iter()
		.map(|r| r.device_id)
		.collect();

		Self::with_info(db, &device_ids, false).await
	}

	/// Search devices by the tailnet node their live credential names: its id
	/// (substring match), its name or its tailnet (case-insensitive substring
	/// match). The directory's IP-and-name resolution is handled at the endpoint
	/// layer; this method only consults the stored credentials.
	pub async fn search_by_tailscale_fields(
		db: &mut AsyncPgConnection,
		query: &str,
	) -> Result<Vec<DeviceWithInfo>> {
		use crate::schema::credentials as c;

		let needle = format!("%{query}%");
		let device_ids: Vec<Uuid> = c::table
			.select(c::principal_id)
			.filter(c::kind.eq("tailnet_node"))
			.filter(c::revoked_at.is_null())
			.filter(
				c::node_id
					.ilike(needle.clone())
					.or(c::node_name.ilike(needle.clone()))
					.or(c::tailnet.ilike(needle)),
			)
			.load::<Uuid>(db)
			.await?;

		Self::with_info(db, &device_ids, false).await
	}

	/// Look up a single device by the exact node id of its tailnet node
	/// credential, returning the full `DeviceWithInfo`. Used by the search
	/// endpoint when the user pastes a Tailscale IP/name that the directory
	/// resolves to a known node id.
	pub async fn get_with_info_by_node_id(
		db: &mut AsyncPgConnection,
		node_id: &str,
	) -> Result<Option<DeviceWithInfo>> {
		let Some(device) = Self::from_tailscale_node_id(db, node_id).await? else {
			return Ok(None);
		};
		Self::get_with_info(db, device.id).await.map(Some)
	}

	/// Every `(device, machine_id, node_id)` triple for devices that have a
	/// tailnet node credential and are bound to a machine. Drives the key-expiry
	/// sweep: the tailnet carries plenty of nodes that aren't canopy-managed
	/// boxes (operator laptops, other infra, …), and the sweep deliberately
	/// ignores those; it's scoped to the headless devices canopy actually
	/// runs.
	///
	/// The machine is the subject: a node's key expiring is a fact about the
	/// box, not about any one workload on it.
	// spec: DTR
	pub async fn list_tailnet_bound_machines(
		db: &mut AsyncPgConnection,
	) -> Result<Vec<(Self, Uuid, String)>> {
		use crate::schema::{credentials as c, machines, principals};

		let rows: Vec<(Self, Uuid, Option<String>)> = principals::table
			.inner_join(machines::table.on(machines::device_id.eq(principals::id.nullable())))
			.inner_join(c::table.on(c::principal_id.eq(principals::id)))
			.filter(c::kind.eq("tailnet_node"))
			.filter(c::revoked_at.is_null())
			.filter(machines::deleted_at.is_null())
			.select((Self::as_select(), machines::id, c::node_id))
			.load(db)
			.await?;
		Ok(rows
			.into_iter()
			.filter_map(|(device, machine, node)| node.map(|node| (device, machine, node)))
			.collect())
	}
}

impl DeviceKey {
	/// Add an enrolled key to a device. `by` is who added it.
	pub async fn create(
		db: &mut AsyncPgConnection,
		device_id: Uuid,
		key: Vec<u8>,
		name: Option<String>,
		by: &str,
	) -> Result<Self> {
		let principal = Principal::get(db, device_id).await?;
		let credential = Credential::add(
			db,
			&principal,
			name.as_deref(),
			by,
			CredentialKind::EnrolledKey { key_data: key },
		)
		.await?;
		Self::get(db, credential.id).await
	}

	pub async fn get(db: &mut AsyncPgConnection, id: Uuid) -> Result<Self> {
		use crate::schema::credentials as c;

		c::table
			.filter(c::id.eq(id))
			.filter(c::kind.eq("enrolled_key"))
			.select(KeyRow::as_select())
			.first(db)
			.await
			.map(Self::from)
			.map_err(AppError::from)
	}

	/// The enrolled keys of `device_ids`, active first then oldest first: every
	/// key where `all`, otherwise the active ones.
	async fn of_devices(
		db: &mut AsyncPgConnection,
		device_ids: &[Uuid],
		all: bool,
	) -> Result<Vec<Self>> {
		use crate::schema::credentials as c;

		let mut query = c::table
			.filter(c::principal_id.eq_any(device_ids))
			.filter(c::kind.eq("enrolled_key"))
			.order((c::revoked_at.is_not_null(), c::created_at.asc()))
			.select(KeyRow::as_select())
			.into_boxed();
		if !all {
			query = query.filter(c::revoked_at.is_null());
		}
		Ok(query
			.load(db)
			.await
			.map_err(AppError::from)?
			.into_iter()
			.map(Self::from)
			.collect())
	}

	/// The active key of `device` that most recently authenticated over mutual
	/// TLS, which is the one its own agent holds. None when no active key of
	/// it has.
	// spec: TSI#encryption
	pub async fn last_authenticated(
		db: &mut AsyncPgConnection,
		device_id: Uuid,
	) -> Result<Option<Self>> {
		Ok(Self::last_authenticated_of(db, &[device_id])
			.await?
			.remove(&device_id))
	}

	/// [`Self::last_authenticated`] for several devices at once.
	pub async fn last_authenticated_of(
		db: &mut AsyncPgConnection,
		device_ids: &[Uuid],
	) -> Result<std::collections::HashMap<Uuid, Self>> {
		use crate::schema::credentials as c;

		if device_ids.is_empty() {
			return Ok(Default::default());
		}
		let rows: Vec<KeyRow> = c::table
			.filter(c::principal_id.eq_any(device_ids))
			.filter(c::kind.eq("enrolled_key"))
			.filter(c::revoked_at.is_null())
			.filter(c::last_matched_at.is_not_null())
			.distinct_on(c::principal_id)
			.order((c::principal_id, c::last_matched_at.desc(), c::id))
			.select(KeyRow::as_select())
			.load(db)
			.await
			.map_err(AppError::from)?;
		Ok(rows
			.into_iter()
			.map(Self::from)
			.map(|key| (key.device_id, key))
			.collect())
	}

	/// The active keys of a device, oldest first.
	pub async fn find_by_device(db: &mut AsyncPgConnection, device_id: Uuid) -> Result<Vec<Self>> {
		Self::of_devices(db, &[device_id], false).await
	}

	/// Deactivate a key: revoke its credential.
	pub async fn deactivate(db: &mut AsyncPgConnection, key_id: Uuid, by: &str) -> Result<()> {
		Credential::revoke(db, key_id, by).await?;
		Ok(())
	}

	/// Re-enable a previously deactivated key. The inverse of [`Self::deactivate`];
	/// used by the operator's per-key controls to undo a disable (e.g. during a
	/// botched rotation).
	// spec: DTR#device-administration
	pub async fn reactivate(db: &mut AsyncPgConnection, key_id: Uuid) -> Result<()> {
		Credential::reinstate(db, key_id).await?;
		Ok(())
	}

	pub async fn update_name(
		db: &mut AsyncPgConnection,
		key_id: Uuid,
		name: Option<String>,
	) -> Result<()> {
		Credential::rename(db, key_id, name.as_deref()).await?;
		Ok(())
	}
}

#[derive(Clone, Debug, Insertable)]
#[diesel(table_name = crate::schema::device_connections)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct NewDeviceConnection {
	pub device_id: Uuid,
	pub ip: ipnet::IpNet,
	pub user_agent: Option<String>,
}

impl NewDeviceConnection {
	pub async fn create(&self, db: &mut AsyncPgConnection) -> Result<DeviceConnection> {
		use crate::schema::device_connections::dsl as dc;

		diesel::insert_into(dc::device_connections)
			.values(self)
			.returning(DeviceConnection::as_select())
			.get_result::<DeviceConnection>(db)
			.await
			.map_err(AppError::from)
	}
}

#[derive(Clone, Debug, Serialize, Deserialize, Queryable, QueryableByName, Selectable)]
#[diesel(table_name = crate::schema::device_connections)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct DeviceConnection {
	pub id: Uuid,
	#[diesel(deserialize_as = jiff_diesel::Timestamp, serialize_as = jiff_diesel::Timestamp)]
	pub created_at: Timestamp,
	pub device_id: Uuid,
	pub ip: ipnet::IpNet,
	pub user_agent: Option<String>,
}

impl DeviceConnection {
	pub async fn get_latest_from_device_ids(
		db: &mut AsyncPgConnection,
		device_ids: impl Iterator<Item = Uuid>,
	) -> Result<Vec<Self>> {
		let ids: Vec<Uuid> = device_ids.collect();
		if ids.is_empty() {
			return Ok(Vec::new());
		}

		// One LATERAL probe per device rather than DISTINCT ON over the
		// window: DISTINCT ON can't terminate early, so it reads every
		// connection row in the window for each device — and a row is
		// written per authenticated request, so that's ~all of a healthy
		// device's traffic for 90 days. The LIMIT 1 under the lateral join
		// reads one row per partition via the (device_id, created_at DESC)
		// composite index. Still bounded by created_at so partition pruning
		// engages.
		diesel::sql_query(
			"SELECT dc.* FROM unnest($1) AS d(id) \
			 CROSS JOIN LATERAL ( \
				SELECT * FROM device_connections \
				WHERE device_id = d.id AND created_at >= NOW() - INTERVAL '90 days' \
				ORDER BY created_at DESC LIMIT 1 \
			 ) dc",
		)
		.bind::<diesel::sql_types::Array<diesel::sql_types::Uuid>, _>(ids)
		.load(db)
		.await
		.map_err(AppError::from)
	}

	/// Get connection history for a device, newest first, optionally starting
	/// strictly before a `(created_at, id)` cursor (the last row of the
	/// previous page). The cursor pair makes pagination correct under ties on
	/// `created_at`. Backed by the `(device_id, created_at DESC)` composite
	/// index, so the `LIMIT` stops the scan early instead of fetching every
	/// matching row across all partitions.
	pub async fn get_history_for_device(
		db: &mut AsyncPgConnection,
		device_id: Uuid,
		before: Option<(Timestamp, Uuid)>,
		limit: i64,
	) -> Result<Vec<Self>> {
		use crate::schema::device_connections::dsl as dc;
		use diesel::BoolExpressionMethods;

		let mut q = dc::device_connections
			.select(Self::as_select())
			.filter(dc::device_id.eq(device_id))
			.into_boxed();

		if let Some((before_ts, before_id)) = before {
			q = q.filter(
				dc::created_at
					.lt(jiff_diesel::Timestamp::from(before_ts))
					.or(dc::created_at
						.eq(jiff_diesel::Timestamp::from(before_ts))
						.and(dc::id.lt(before_id))),
			);
		}

		q.order((dc::created_at.desc(), dc::id.desc()))
			.limit(limit)
			.load(db)
			.await
			.map_err(AppError::from)
	}

	/// Get total connection count for a specific device.
	pub async fn get_connection_count_for_device(
		db: &mut AsyncPgConnection,
		device_id: Uuid,
	) -> Result<i64> {
		use crate::schema::device_connections::dsl as dc;

		dc::device_connections
			.filter(dc::device_id.eq(device_id))
			.count()
			.get_result(db)
			.await
			.map_err(AppError::from)
	}

	pub fn nodejs_version(&self) -> Option<String> {
		self.user_agent.as_ref().and_then(|ua| {
			ua.split_ascii_whitespace()
				.find_map(|p| p.strip_prefix("Node.js/"))
				.map(ToOwned::to_owned)
		})
	}
}
