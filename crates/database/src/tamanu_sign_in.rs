//! What signing in to a Tamanu through Canopy reads: which Tamanu can be
//! signed in to, at which origins, with which key, and how many sign-ins a
//! person or a Tamanu has had lately.
// spec: TSI

use std::{collections::HashMap, time::Duration};

use commons_errors::{AppError, Result};
use commons_types::server::app_type::ApplicationType;
use diesel::{prelude::*, sql_types};
use diesel_async::{AsyncPgConnection, RunQueryDsl};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
	applications::Application, devices::DeviceKey, reported_detail::ReportedDetail,
	url_field::UrlField,
};

/// The capability a source declares for a Tamanu that accepts sign-in tokens.
// spec: STA#capabilities
pub const CAPABILITY: &str = "tamanu-sign-in";

/// The window sign-ins are counted over for the limits.
// spec: TSI#signing-in
pub const RATE_WINDOW: Duration = Duration::from_secs(10 * 60);

/// How many sign-ins one person may have in [`RATE_WINDOW`], and one Tamanu.
/// Far above what anyone signing in by hand reaches: they only hold back a
/// client or script stuck in a loop.
// spec: TSI#signing-in
pub const PER_PERSON: i64 = 30;
pub const PER_TAMANU: i64 = 30;

const ACTION: &str = "tamanu_sign_in_issued";

/// Which of a Tamanu's addresses sign-in is chosen beside.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Address {
	/// Its configured URL.
	Public,
	/// The tailnet name of the device bound to its machine, over HTTPS.
	Tailnet,
}

/// A live Tamanu central or facility on a live machine with a bound identity,
/// as sign-in reads it.
#[derive(Debug, Clone)]
pub struct Target {
	pub application_id: Uuid,
	pub application_name: String,
	pub r#type: ApplicationType,
	/// The key the application's reporter names it by.
	pub reported_key: Option<String>,
	pub machine_id: Uuid,
	pub machine_name: String,
	/// The origin of its configured URL, where that is served over HTTPS.
	pub public_origin: Option<String>,
	/// The origin of its tailnet address, where its machine's device has a
	/// tailnet name.
	pub tailnet_origin: Option<String>,
	/// The active key the machine's bound identity last authenticated with
	/// over mutual TLS.
	pub key: Option<DeviceKey>,
	/// Whether a source reporting on it declares it accepts sign-in tokens.
	pub declared: bool,
}

/// Why sign-in cannot be made on one of a Tamanu's addresses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unavailable {
	/// Its reporter has not named it, so it could not tell a token was for it.
	Unnamed,
	/// Its box has not authenticated over mutual TLS with a key that is still
	/// active.
	NoKey,
	/// It has no public address served over HTTPS.
	NoHttpsAddress,
	/// Its box has no tailnet name.
	NoTailnetAddress,
}

/// What a token for one of a Tamanu's addresses is made from.
#[derive(Debug, Clone, Copy)]
pub struct SignInAt<'a> {
	/// The origin the token is for.
	pub origin: &'a str,
	/// The key the Tamanu's reporter names it by.
	pub reported_key: &'a str,
	/// The key the token is encrypted to.
	pub key: &'a DeviceKey,
}

impl Target {
	/// What a token for `address` is made from, or why none can be: the one
	/// test of where sign-in is possible, whether or not a source declares it.
	// spec: TSI#sign-in-offer
	pub fn sign_in_at(&self, address: Address) -> std::result::Result<SignInAt<'_>, Unavailable> {
		let reported_key = self.reported_key.as_deref().ok_or(Unavailable::Unnamed)?;
		let key = self.key.as_ref().ok_or(Unavailable::NoKey)?;
		let origin = match address {
			Address::Public => self
				.public_origin
				.as_deref()
				.ok_or(Unavailable::NoHttpsAddress)?,
			Address::Tailnet => self
				.tailnet_origin
				.as_deref()
				.ok_or(Unavailable::NoTailnetAddress)?,
		};
		Ok(SignInAt {
			origin,
			reported_key,
			key,
		})
	}
}

/// The origin of an address, serialised as RFC 6454 serialises one, when it is
/// served over HTTPS. A path is not part of an origin.
// spec: TSI#signing-in
pub fn https_origin(url: &url::Url) -> Option<String> {
	(url.scheme() == "https").then(|| url.origin().ascii_serialization())
}

/// The origin of a tailnet address, linked over HTTPS at its MagicDNS name.
pub fn tailnet_origin(name: &str) -> Option<String> {
	url::Url::parse(&format!("https://{name}"))
		.ok()
		.as_ref()
		.and_then(https_origin)
}

/// The Tamanu among `applications` that sign-in could reach, by application.
/// An application missing from the result is not a live Tamanu central or
/// facility on a live machine with a bound identity.
pub async fn targets(
	conn: &mut AsyncPgConnection,
	applications: &[Uuid],
) -> Result<HashMap<Uuid, Target>> {
	use crate::schema::{applications, machines, principals};

	if applications.is_empty() {
		return Ok(HashMap::new());
	}
	let types = [
		ApplicationType::TamanuCentral.to_string(),
		ApplicationType::TamanuFacility.to_string(),
	];
	#[allow(clippy::type_complexity)]
	let rows: Vec<(
		Uuid,
		String,
		Option<String>,
		Option<UrlField>,
		Option<String>,
		Uuid,
		String,
		Uuid,
	)> = applications::table
		.inner_join(machines::table.inner_join(principals::table))
		.select((
			applications::id,
			applications::type_,
			applications::name,
			applications::host,
			applications::reported_key,
			machines::id,
			machines::name,
			principals::id,
		))
		.filter(applications::id.eq_any(applications))
		.filter(applications::deleted_at.is_null())
		.filter(applications::type_.eq_any(&types))
		.filter(machines::deleted_at.is_null())
		.load(conn)
		.await
		.map_err(AppError::from)?;

	let device_ids: Vec<Uuid> = rows.iter().map(|row| row.7).collect();
	let keys = DeviceKey::last_authenticated_of(conn, &device_ids).await?;
	let node_names = crate::devices::Device::tailscale_names_by_ids(conn, &device_ids).await?;
	let ids: Vec<Uuid> = rows.iter().map(|row| row.0).collect();
	let declared = ReportedDetail::declaring(conn, &ids, CAPABILITY).await?;

	Ok(rows
		.into_iter()
		.filter_map(
			|(
				id,
				r#type,
				name,
				url,
				reported_key,
				machine_id,
				machine_name,
				device_id,
			)| {
				let tailnet = node_names.get(&device_id);
				let parsed: ApplicationType = r#type.parse().ok()?;
				Some((
					id,
					Target {
						application_id: id,
						application_name: Application::display_name_of(name, &r#type),
						r#type: parsed,
						reported_key,
						machine_id,
						machine_name,
						public_origin: url.as_ref().and_then(|url| https_origin(&url.0)),
						tailnet_origin: tailnet.map(String::as_str).and_then(tailnet_origin),
						// Keys are per device; a device bound to two machines'
						// applications serves each from the same key.
						key: keys.get(&device_id).cloned(),
						declared: declared.contains(&id),
					},
				))
			},
		)
		.collect())
}

/// How many sign-in tokens `login` was issued since `since`.
// spec: TSI#signing-in
pub async fn issued_by(conn: &mut AsyncPgConnection, login: &str, since: Timestamp) -> Result<i64> {
	count(
		conn,
		"actor_kind = 'operator' AND actor_id = $2",
		login,
		since,
	)
	.await
}

/// How many sign-in tokens were issued for `application` since `since`.
// spec: TSI#signing-in
pub async fn issued_for(
	conn: &mut AsyncPgConnection,
	application: Uuid,
	since: Timestamp,
) -> Result<i64> {
	count(
		conn,
		"records @> jsonb_build_array(jsonb_build_object('kind', 'application', 'id', $2))",
		&application.to_string(),
		since,
	)
	.await
}

/// Whether `login` and `application` are both under their limits on what was
/// issued since `since`.
// spec: TSI#signing-in
pub async fn within_limits(
	conn: &mut AsyncPgConnection,
	login: &str,
	application: Uuid,
	since: Timestamp,
) -> Result<bool> {
	Ok(issued_by(conn, login, since).await? < PER_PERSON
		&& issued_for(conn, application, since).await? < PER_TAMANU)
}

/// Hold the limits of `login` and `application` to the end of the
/// transaction, so issuances counting against either are counted and recorded
/// one after another rather than all reading the same count. The person is
/// always locked before the Tamanu, so two issuances never wait on each other
/// in opposite orders.
// spec: TSI#signing-in
pub async fn lock_limits(
	conn: &mut AsyncPgConnection,
	login: &str,
	application: Uuid,
) -> Result<()> {
	for key in [
		format!("tamanu-sign-in:person:{login}"),
		format!("tamanu-sign-in:tamanu:{application}"),
	] {
		diesel::sql_query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
			.bind::<sql_types::Text, _>(key)
			.execute(conn)
			.await
			.map_err(AppError::from)?;
	}
	Ok(())
}

async fn count(
	conn: &mut AsyncPgConnection,
	predicate: &str,
	value: &str,
	since: Timestamp,
) -> Result<i64> {
	#[derive(QueryableByName)]
	struct Row {
		#[diesel(sql_type = sql_types::BigInt)]
		entries: i64,
	}

	let row: Row = diesel::sql_query(format!(
		"SELECT count(*) AS entries FROM audit_entries \
		 WHERE action = $1 AND recorded_at > $3 AND {predicate}"
	))
	.bind::<sql_types::Text, _>(ACTION)
	.bind::<sql_types::Text, _>(value)
	.bind::<sql_types::Timestamptz, _>(jiff_diesel::Timestamp::from(since))
	.get_result(conn)
	.await
	.map_err(AppError::from)?;
	Ok(row.entries)
}

/// The people and the Tamanu at a sign-in limit now.
// spec: SELF
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AtLimit {
	/// People, by tailnet login.
	pub people: Vec<String>,
	/// Tamanu, by application identifier and the name its latest sign-in
	/// recorded.
	pub tamanu: Vec<(Uuid, String)>,
}

impl AtLimit {
	pub fn is_empty(&self) -> bool {
		self.people.is_empty() && self.tamanu.is_empty()
	}
}

/// Who and what is at a sign-in limit over the window ending `now`.
// spec: SELF
pub async fn at_limit(conn: &mut AsyncPgConnection, now: Timestamp) -> Result<AtLimit> {
	#[derive(QueryableByName)]
	struct Person {
		#[diesel(sql_type = sql_types::Text)]
		login: String,
	}
	#[derive(QueryableByName)]
	struct Tamanu {
		#[diesel(sql_type = sql_types::Text)]
		id: String,
		#[diesel(sql_type = sql_types::Text)]
		name: String,
	}

	let since = jiff_diesel::Timestamp::from(
		now - jiff::SignedDuration::try_from(RATE_WINDOW).expect("the window fits"),
	);
	let people: Vec<Person> = diesel::sql_query(
		"SELECT actor_id AS login FROM audit_entries \
		 WHERE action = $1 AND recorded_at > $2 AND actor_kind = 'operator' \
		 GROUP BY actor_id HAVING count(*) >= $3 ORDER BY actor_id",
	)
	.bind::<sql_types::Text, _>(ACTION)
	.bind::<sql_types::Timestamptz, _>(since)
	.bind::<sql_types::BigInt, _>(PER_PERSON)
	.load(conn)
	.await
	.map_err(AppError::from)?;
	let tamanu: Vec<Tamanu> = diesel::sql_query(
		"SELECT id, name FROM ( \
		   SELECT r ->> 'id' AS id, r ->> 'name' AS name, \
		     count(*) OVER (PARTITION BY r ->> 'id') AS issued, \
		     row_number() OVER (PARTITION BY r ->> 'id' ORDER BY recorded_at DESC, id DESC) AS latest \
		   FROM audit_entries, jsonb_array_elements(records) AS r \
		   WHERE action = $1 AND recorded_at > $2 AND r ->> 'kind' = 'application' \
		 ) entries WHERE latest = 1 AND issued >= $3 ORDER BY name, id",
	)
	.bind::<sql_types::Text, _>(ACTION)
	.bind::<sql_types::Timestamptz, _>(since)
	.bind::<sql_types::BigInt, _>(PER_TAMANU)
	.load(conn)
	.await
	.map_err(AppError::from)?;
	Ok(AtLimit {
		people: people.into_iter().map(|p| p.login).collect(),
		tamanu: tamanu
			.into_iter()
			.filter_map(|t| Some((t.id.parse().ok()?, t.name)))
			.collect(),
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn origins_are_serialised_without_path_or_default_port() {
		let origin = |url: &str| https_origin(&url::Url::parse(url).unwrap());
		assert_eq!(
			origin("https://Tamanu.Example.org:443/api/"),
			Some("https://tamanu.example.org".into())
		);
		assert_eq!(
			origin("https://tamanu.example.org:8443"),
			Some("https://tamanu.example.org:8443".into())
		);
		assert_eq!(origin("http://tamanu.example.org"), None);
		assert_eq!(
			tailnet_origin("box.tail1234.ts.net"),
			Some("https://box.tail1234.ts.net".into())
		);
	}
}
