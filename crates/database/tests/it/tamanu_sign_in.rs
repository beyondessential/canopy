//! What signing in to a Tamanu reads: the key a box last authenticated with,
//! which Tamanu sign-in can reach, and the counts the limits are held to.
//!
//! spec: TSI

use database::{
	audit::{self, Action, Actor, Record, RecordKind},
	devices::DeviceKey,
	reported_detail::ReportedDetail,
	tamanu_sign_in::{self, Address, Target, Unavailable},
};
use diesel::{sql_query, sql_types};
use diesel_async::{AsyncPgConnection, RunQueryDsl};
use jiff::{SignedDuration, Timestamp};
use uuid::Uuid;

async fn device(conn: &mut AsyncPgConnection, tailnet: Option<&str>) -> Uuid {
	let id = Uuid::new_v4();
	sql_query("INSERT INTO principals (id, kind, name) VALUES ($1, 'machine', 'test-' || gen_random_uuid()::text)")
		.bind::<sql_types::Uuid, _>(id)
		.execute(conn)
		.await
		.unwrap();
	if let Some(tailnet) = tailnet {
		sql_query("INSERT INTO credentials (principal_id, kind, node_id, node_name) VALUES ($1, 'tailnet_node', 'nodekey:' || $1::text, $2)")
			.bind::<sql_types::Uuid, _>(id)
			.bind::<sql_types::Text, _>(tailnet)
			.execute(conn)
			.await
			.unwrap();
	}
	id
}

async fn key(conn: &mut AsyncPgConnection, device: Uuid, data: &[u8]) -> DeviceKey {
	DeviceKey::create(conn, device, data.to_vec(), None, "test")
		.await
		.unwrap()
}

/// Stamps `key` as authenticated `ago` in the past, past any throttling.
async fn authenticated(conn: &mut AsyncPgConnection, key: Uuid, ago: SignedDuration) {
	sql_query("UPDATE credentials SET last_matched_at = $2 WHERE id = $1")
		.bind::<sql_types::Uuid, _>(key)
		.bind::<sql_types::Timestamptz, _>(jiff_diesel::Timestamp::from(Timestamp::now() - ago))
		.execute(conn)
		.await
		.unwrap();
}

/// A machine bound to `device`, and a Tamanu application on it under the same
/// identifier, the shape a migration leaves and most fixtures seed.
async fn tamanu(
	conn: &mut AsyncPgConnection,
	device: Uuid,
	url: Option<&str>,
	reported_key: Option<&str>,
) -> Uuid {
	let id = Uuid::new_v4();
	sql_query("INSERT INTO machines (id, name, device_id) VALUES ($1, 'box', $2)")
		.bind::<sql_types::Uuid, _>(id)
		.bind::<sql_types::Uuid, _>(device)
		.execute(conn)
		.await
		.unwrap();
	sql_query(
		"INSERT INTO applications (id, type, host, machine_id, reported_key) \
		 VALUES ($1, 'tamanu-facility', $2, $1, $3)",
	)
	.bind::<sql_types::Uuid, _>(id)
	.bind::<sql_types::Nullable<sql_types::Text>, _>(url)
	.bind::<sql_types::Nullable<sql_types::Text>, _>(reported_key)
	.execute(conn)
	.await
	.unwrap();
	id
}

// spec: ACC#requests
#[tokio::test(flavor = "multi_thread")]
async fn matching_a_credential_notes_it_at_most_once_a_minute() {
	use database::access::credentials::Credential;
	use std::time::Duration;

	commons_tests::db::TestDb::run(async |mut conn, _url| {
		let device = device(&mut conn, None).await;
		let key = key(&mut conn, device, b"spki").await;
		let matched = async |conn: &mut AsyncPgConnection| {
			Credential::list_for(conn, device)
				.await
				.unwrap()
				.into_iter()
				.find(|credential| credential.id == key.id)
				.unwrap()
				.last_matched_at
		};
		assert_eq!(matched(&mut conn).await, None);

		let every = Duration::from_secs(60);
		Credential::stamp_matched(&mut conn, key.id, Timestamp::now(), every)
			.await
			.unwrap();
		let first = matched(&mut conn).await.unwrap();

		Credential::stamp_matched(&mut conn, key.id, Timestamp::now(), every)
			.await
			.unwrap();
		assert_eq!(
			first,
			matched(&mut conn).await.unwrap(),
			"a second match within the minute writes nothing"
		);

		authenticated(&mut conn, key.id, SignedDuration::from_mins(2)).await;
		Credential::stamp_matched(&mut conn, key.id, Timestamp::now(), every)
			.await
			.unwrap();
		assert!(
			matched(&mut conn).await.unwrap() > Timestamp::now() - SignedDuration::from_secs(30)
		);
	})
	.await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_key_chosen_is_the_active_one_that_last_authenticated() {
	commons_tests::db::TestDb::run(async |mut conn, _url| {
		let device = device(&mut conn, None).await;
		let agent = key(&mut conn, device, b"agent").await;
		// Provisioned later, never presented over mutual TLS.
		key(&mut conn, device, b"provisioned").await;
		authenticated(&mut conn, agent.id, SignedDuration::from_mins(5)).await;
		assert_eq!(
			DeviceKey::last_authenticated(&mut conn, device)
				.await
				.unwrap()
				.map(|k| k.id),
			Some(agent.id)
		);

		let newer = key(&mut conn, device, b"newer").await;
		authenticated(&mut conn, newer.id, SignedDuration::from_mins(1)).await;
		assert_eq!(
			DeviceKey::last_authenticated(&mut conn, device)
				.await
				.unwrap()
				.map(|k| k.id),
			Some(newer.id)
		);

		DeviceKey::deactivate(&mut conn, newer.id, "test")
			.await
			.unwrap();
		assert_eq!(
			DeviceKey::last_authenticated(&mut conn, device)
				.await
				.unwrap()
				.map(|k| k.id),
			Some(agent.id),
			"an inactive key is never chosen"
		);

		DeviceKey::deactivate(&mut conn, agent.id, "test")
			.await
			.unwrap();
		assert!(
			DeviceKey::last_authenticated(&mut conn, device)
				.await
				.unwrap()
				.is_none()
		);
	})
	.await;
}

fn origin(target: &Target, address: Address) -> Result<&str, Unavailable> {
	target.sign_in_at(address).map(|at| at.origin)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_target_offers_the_origins_it_can_be_signed_in_at() {
	commons_tests::db::TestDb::run(async |mut conn, _url| {
		let device = device(&mut conn, Some("box.tail.ts.net")).await;
		let key = key(&mut conn, device, b"agent").await;
		let app = tamanu(
			&mut conn,
			device,
			Some("https://Tamanu.example.org/app/"),
			Some("facility-1"),
		)
		.await;

		let targets = tamanu_sign_in::targets(&mut conn, &[app]).await.unwrap();
		let target = &targets[&app];
		assert_eq!(
			target.machine_id, app,
			"the machine shares the application's id"
		);
		assert_eq!(
			target.public_origin.as_deref(),
			Some("https://tamanu.example.org")
		);
		assert_eq!(
			target.tailnet_origin.as_deref(),
			Some("https://box.tail.ts.net")
		);
		assert!(!target.declared);
		assert_eq!(
			origin(target, Address::Public),
			Err(Unavailable::NoKey),
			"no key has authenticated yet"
		);

		authenticated(&mut conn, key.id, SignedDuration::from_mins(1)).await;
		let targets = tamanu_sign_in::targets(&mut conn, &[app]).await.unwrap();
		assert_eq!(
			origin(&targets[&app], Address::Public),
			Ok("https://tamanu.example.org")
		);
		assert_eq!(
			origin(&targets[&app], Address::Tailnet),
			Ok("https://box.tail.ts.net")
		);
	})
	.await;
}

/// A Tamanu on a box of its own, whose key has authenticated.
async fn on_an_authenticated_box(
	conn: &mut AsyncPgConnection,
	url: &str,
	reported_key: Option<&str>,
) -> Uuid {
	let device = device(conn, None).await;
	let key = key(conn, device, url.as_bytes()).await;
	authenticated(conn, key.id, SignedDuration::from_mins(1)).await;
	tamanu(conn, device, Some(url), reported_key).await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_target_needs_https_and_its_reporters_key() {
	commons_tests::db::TestDb::run(async |mut conn, _url| {
		let plain =
			on_an_authenticated_box(&mut conn, "http://tamanu.example.org", Some("k")).await;
		let unkeyed = on_an_authenticated_box(&mut conn, "https://t.example.org", None).await;

		let targets = tamanu_sign_in::targets(&mut conn, &[plain, unkeyed])
			.await
			.unwrap();
		assert_eq!(
			origin(&targets[&plain], Address::Public),
			Err(Unavailable::NoHttpsAddress)
		);
		assert_eq!(
			origin(&targets[&plain], Address::Tailnet),
			Err(Unavailable::NoTailnetAddress)
		);
		assert_eq!(
			origin(&targets[&unkeyed], Address::Public),
			Err(Unavailable::Unnamed)
		);
	})
	.await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_declaration_is_held_per_source_and_withdrawn_by_omission() {
	commons_tests::db::TestDb::run(async |mut conn, _url| {
		let device = device(&mut conn, None).await;
		let app = tamanu(&mut conn, device, None, Some("k")).await;
		let declares = async |conn: &mut AsyncPgConnection| {
			ReportedDetail::declaring(conn, &[app], tamanu_sign_in::CAPABILITY)
				.await
				.unwrap()
				.contains(&app)
		};
		let detail = serde_json::json!({});
		let with = [tamanu_sign_in::CAPABILITY.to_owned()];

		ReportedDetail::record_for_application(&mut conn, app, "a", &detail, None, &with)
			.await
			.unwrap();
		ReportedDetail::record_for_application(&mut conn, app, "b", &detail, None, &[])
			.await
			.unwrap();
		assert!(declares(&mut conn).await, "one source declaring is enough");

		ReportedDetail::record_for_application(&mut conn, app, "a", &detail, None, &[])
			.await
			.unwrap();
		assert!(!declares(&mut conn).await);
	})
	.await;
}

fn issued(app: Uuid) -> Action {
	issued_named(app, "Facility")
}

fn issued_named(app: Uuid, name: &str) -> Action {
	Action::TamanuSignInIssued {
		application: Record::new(RecordKind::Application, app, name),
		machine: Record::new(RecordKind::Machine, app, "box"),
		sub: "person:pm@example.org".into(),
		jti: Uuid::new_v4().to_string(),
		kid: "kid".into(),
		expires_at: Timestamp::now(),
		encrypted_to: "thumbprint".into(),
		origin: "https://t.example.org".into(),
	}
}

#[tokio::test(flavor = "multi_thread")]
async fn sign_ins_are_counted_per_person_and_per_tamanu() {
	commons_tests::db::TestDb::run(async |mut conn, _url| {
		let (one, other) = (Uuid::new_v4(), Uuid::new_v4());
		let pm = Actor::operator("pm@example.org", None);
		let since = Timestamp::now() - SignedDuration::from_mins(1);
		for _ in 0..3 {
			audit::record(&mut conn, &pm, &issued(one)).await.unwrap();
		}
		audit::record(
			&mut conn,
			&Actor::operator("x@example.org", None),
			&issued(other),
		)
		.await
		.unwrap();

		assert_eq!(
			tamanu_sign_in::issued_by(&mut conn, "pm@example.org", since)
				.await
				.unwrap(),
			3
		);
		assert_eq!(
			tamanu_sign_in::issued_for(&mut conn, one, since)
				.await
				.unwrap(),
			3
		);
		assert_eq!(
			tamanu_sign_in::issued_for(&mut conn, other, since)
				.await
				.unwrap(),
			1
		);
		assert!(
			tamanu_sign_in::at_limit(&mut conn, Timestamp::now())
				.await
				.unwrap()
				.is_empty()
		);

		for _ in 3..tamanu_sign_in::PER_PERSON - 1 {
			audit::record(&mut conn, &pm, &issued(one)).await.unwrap();
		}
		// Renamed within the window, to a name sorting before the old one.
		audit::record(&mut conn, &pm, &issued_named(one, "Clinic"))
			.await
			.unwrap();
		let at = tamanu_sign_in::at_limit(&mut conn, Timestamp::now())
			.await
			.unwrap();
		assert_eq!(at.people, vec!["pm@example.org".to_owned()]);
		assert_eq!(
			at.tamanu,
			vec![(one, "Clinic".to_owned())],
			"named as its latest sign-in recorded it"
		);
	})
	.await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_keys_figures_count_the_sign_in_tokens_it_signed() {
	commons_tests::db::TestDb::run(async |mut conn, _url| {
		let pm = Actor::operator("pm@example.org", None);
		let action = issued(Uuid::new_v4());
		audit::record(&mut conn, &pm, &action).await.unwrap();
		let Action::TamanuSignInIssued { expires_at, .. } = action else {
			unreachable!()
		};

		let usage = database::identity::key_usage(&mut conn, &["kid".to_owned()])
			.await
			.unwrap();
		let usage = &usage["kid"];
		assert_eq!(usage.signed_30d, 1);
		assert!(usage.last_signed_at.is_some());
		assert_eq!(
			usage.latest_expiry.map(|t| t.as_second()),
			Some(expires_at.as_second())
		);
	})
	.await;
}

#[tokio::test(flavor = "multi_thread")]
async fn reaching_a_limit_raises_a_self_alert_that_clears_with_the_window() {
	commons_tests::db::TestDb::run(async |mut conn, _url| {
		let app = Uuid::new_v4();
		let pm = Actor::operator("pm@example.org", None);
		for _ in 0..tamanu_sign_in::PER_PERSON {
			audit::record(&mut conn, &pm, &issued(app)).await.unwrap();
		}

		let now = Timestamp::now();
		let raised = database::self_alerts::sweep_tamanu_sign_in_limits(&mut conn, now)
			.await
			.unwrap()
			.expect("raised");
		assert!(raised.active);
		assert!(raised.message.contains("pm@example.org"));

		let later = now + SignedDuration::try_from(tamanu_sign_in::RATE_WINDOW).unwrap();
		let cleared = database::self_alerts::sweep_tamanu_sign_in_limits(&mut conn, later)
			.await
			.unwrap()
			.expect("recovered");
		assert!(!cleared.active);
	})
	.await;
}
