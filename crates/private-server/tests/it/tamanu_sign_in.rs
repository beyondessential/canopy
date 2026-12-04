//! Signing in to a Tamanu through Canopy: the token a person is issued, the
//! refusals, the limits, and where sign-in is offered.
//!
//! spec: TSI

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use commons_tests::diesel_async::{AsyncPgConnection, SimpleAsyncConnection};
use database::{
	audit::{self, Action, Actor, Record, RecordKind},
	reported_detail::ReportedDetail,
	tamanu_sign_in,
};
use jiff::Timestamp;
use p384::ecdsa::{Signature, VerifyingKey, signature::Verifier};
use rcgen::{PKCS_ECDSA_P256_SHA256, PKCS_ECDSA_P384_SHA384, PublicKeyData, SignatureAlgorithm};
use serde_json::{Value, json};
use uuid::Uuid;

/// A device key on the curve `alg` names: its PKCS#8 private half and its SPKI
/// public half.
fn device_key(alg: &'static SignatureAlgorithm) -> (Vec<u8>, Vec<u8>) {
	let key = rcgen::KeyPair::generate_for(alg).unwrap();
	(key.serialize_der(), key.subject_public_key_info())
}

struct Tamanu {
	id: Uuid,
	device: Uuid,
	pkcs8: Vec<u8>,
}

/// A Tamanu facility on a box whose device has authenticated with a P-256 key,
/// under one id for the machine and the application.
async fn tamanu(conn: &mut AsyncPgConnection, url: &str, reported_key: Option<&str>) -> Tamanu {
	tamanu_keyed(conn, url, reported_key, &PKCS_ECDSA_P256_SHA256).await
}

/// [`tamanu`], its device's key on the curve `alg` names.
async fn tamanu_keyed(
	conn: &mut AsyncPgConnection,
	url: &str,
	reported_key: Option<&str>,
	alg: &'static SignatureAlgorithm,
) -> Tamanu {
	let id = Uuid::new_v4();
	let device = Uuid::new_v4();
	let (pkcs8, spki) = device_key(alg);
	let reported_key = reported_key.map_or("NULL".to_owned(), |k| format!("'{k}'"));
	conn.batch_execute(&format!(
		"INSERT INTO principals (id, kind, name) VALUES ('{device}', 'machine', 'test-' || gen_random_uuid()::text); INSERT INTO credentials (principal_id, kind, node_id, node_name, tailnet) VALUES ('{device}', 'tailnet_node', 'nodekey:' || '{device}', 'box.tail.ts.net', NULL); \
		 INSERT INTO credentials (principal_id, kind, key_data, last_matched_at, revoked_at) VALUES ('{device}', 'enrolled_key', '\\x{}', now(), NULL); \
		 INSERT INTO machines (id, name, device_id) VALUES ('{id}', 'box', '{device}'); \
		 INSERT INTO applications (id, name, host, type, machine_id, reported_key) \
		   VALUES ('{id}', 'Hospital', '{url}', 'tamanu-facility', '{id}', {reported_key})",
		hex::encode(&spki),
	))
	.await
	.expect("seed a Tamanu");
	Tamanu { id, device, pkcs8 }
}

fn issue(id: Uuid, address: &str) -> Value {
	json!({ "application_id": id, "address": address })
}

/// Open `token` with the box's key, check its signature against the identity
/// provider's key, and return the JWE header, the signed token's header and
/// its claims.
fn open(t: &Tamanu, token: &str) -> (Value, Value, Value) {
	let jwe_header: Value = serde_json::from_slice(
		&URL_SAFE_NO_PAD
			.decode(token.split('.').next().unwrap())
			.unwrap(),
	)
	.unwrap();
	let (cty, signed) = oidc::jwe::decrypt(&t.pkcs8, token).expect("the box's key opens it");
	assert_eq!(cty, "JWT");
	let signed = String::from_utf8(signed).unwrap();
	let mut parts = signed.split('.');
	let (header, claims, signature) = (
		parts.next().unwrap(),
		parts.next().unwrap(),
		parts.next().unwrap(),
	);
	let header: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(header).unwrap()).unwrap();
	let claims: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(claims).unwrap()).unwrap();

	let key = commons_tests::server::identity_key();
	assert_eq!(header["alg"], "ES384");
	let mut point = vec![0x04];
	point.extend(URL_SAFE_NO_PAD.decode(&key.jwk.x).unwrap());
	point.extend(URL_SAFE_NO_PAD.decode(&key.jwk.y).unwrap());
	VerifyingKey::from_sec1_bytes(&point)
		.unwrap()
		.verify(
			&signed.as_bytes()[..signed.rfind('.').unwrap()],
			&Signature::from_slice(&URL_SAFE_NO_PAD.decode(signature).unwrap()).unwrap(),
		)
		.expect("signed with the identity provider's key");
	(jwe_header, header, claims)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pm_is_issued_a_token_the_box_alone_can_open() {
	commons_tests::server::run(async |mut conn, _, private| {
		let t = tamanu(
			&mut conn,
			"https://Hospital.example.org/app",
			Some("facility-1"),
		)
		.await;

		let response = private
			.post("/api/tamanu_sign_in/issue")
			.json(&issue(t.id, "public"))
			.await;
		response.assert_status_ok();
		let body: Value = response.json();
		let url = body["url"].as_str().unwrap();
		let token = url
			.strip_prefix("https://hospital.example.org/login?token=")
			.expect("the sign-in address at the origin chosen");

		let (jwe_header, header, claims) = open(&t, token);
		assert_eq!(jwe_header["epk"]["crv"], "P-256");

		let key = commons_tests::server::identity_key();
		assert_eq!(header["typ"], "canopy-sign-in+jwt");
		assert_eq!(header["kid"], key.kid());

		assert_eq!(claims["iss"], commons_tests::server::IDENTITY_ISSUER);
		assert_eq!(claims["sub"], "person:admin@localhost");
		assert_eq!(claims["origin"], "https://hospital.example.org");
		assert_eq!(claims["application_key"], "facility-1");
		assert_eq!(claims["application_type"], "tamanu-facility");
		assert_eq!(claims["nbf"], claims["iat"]);
		assert_eq!(
			claims["exp"].as_i64().unwrap() - claims["iat"].as_i64().unwrap(),
			60
		);
		assert!(claims.get("aud").is_none());

		let entries = audit::find(
			&mut conn,
			&audit::Filter {
				action: Some("tamanu_sign_in_issued".into()),
				limit: 100,
				..Default::default()
			},
		)
		.await
		.unwrap();
		let [entry] = &entries[..] else {
			panic!("one entry, got {entries:?}")
		};
		assert_eq!(entry.detail["jti"], claims["jti"]);
		assert_eq!(entry.detail["sub"], claims["sub"]);
		assert_eq!(entry.detail["kid"], key.kid());
		assert_eq!(entry.detail["origin"], "https://hospital.example.org");
		assert!(
			!entry.detail.to_string().contains(token),
			"the token itself is never recorded"
		);
	})
	.await;
}

/// A box whose device last authenticated with a P-384 key is sent a token
/// encrypted on that curve, which its key opens.
#[tokio::test(flavor = "multi_thread")]
async fn a_box_with_a_p384_key_opens_its_token() {
	commons_tests::server::run(async |mut conn, _, private| {
		let t = tamanu_keyed(
			&mut conn,
			"https://hospital.example.org",
			Some("facility-1"),
			&PKCS_ECDSA_P384_SHA384,
		)
		.await;

		let response = private
			.post("/api/tamanu_sign_in/issue")
			.json(&issue(t.id, "public"))
			.await;
		response.assert_status_ok();
		let body: Value = response.json();
		let token = body["url"]
			.as_str()
			.unwrap()
			.strip_prefix("https://hospital.example.org/login?token=")
			.expect("the sign-in address");

		let (jwe_header, _, claims) = open(&t, token);
		assert_eq!(jwe_header["epk"]["crv"], "P-384");
		assert_eq!(claims["application_key"], "facility-1");
	})
	.await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_tailnet_address_carries_its_own_origin() {
	commons_tests::server::run(async |mut conn, _, private| {
		let t = tamanu(&mut conn, "http://plain.example.org", Some("k")).await;
		let response = private
			.post("/api/tamanu_sign_in/issue")
			.json(&issue(t.id, "tailnet"))
			.await;
		response.assert_status_ok();
		assert!(
			response.json::<Value>()["url"]
				.as_str()
				.unwrap()
				.starts_with("https://box.tail.ts.net/login?token=")
		);
	})
	.await;
}

#[tokio::test(flavor = "multi_thread")]
async fn sign_in_is_refused_where_no_token_can_be_made() {
	commons_tests::server::run(async |mut conn, _, private| {
		let plain = tamanu(&mut conn, "http://plain.example.org", Some("k")).await;
		let unkeyed = tamanu(&mut conn, "https://unkeyed.example.org", None).await;
		let quiet = tamanu(&mut conn, "https://quiet.example.org", Some("k")).await;
		conn.batch_execute(&format!(
			"UPDATE credentials SET last_matched_at = NULL WHERE principal_id = '{}'",
			quiet.device
		))
		.await
		.unwrap();

		for (id, address) in [
			(plain.id, "public"),
			(unkeyed.id, "public"),
			(quiet.id, "public"),
		] {
			private
				.post("/api/tamanu_sign_in/issue")
				.json(&issue(id, address))
				.await
				.assert_status(axum::http::StatusCode::CONFLICT);
		}
		private
			.post("/api/tamanu_sign_in/issue")
			.json(&issue(Uuid::new_v4(), "public"))
			.await
			.assert_status_not_found();

		let refused = private
			.post("/api/tamanu_sign_in/issue")
			.json(&issue(plain.id, "public"))
			.await
			.json::<Value>();
		assert_eq!(
			refused["title"], "Hospital has no public address served over HTTPS",
			"the reason alone, as the person reads it"
		);
		assert_eq!(refused["type"], "/errors/conflict");
	})
	.await;
}

fn issued(app: Uuid) -> Action {
	Action::TamanuSignInIssued {
		application: Record::new(RecordKind::Application, app, "Hospital"),
		machine: Record::new(RecordKind::Machine, app, "box"),
		sub: "person:someone".into(),
		jti: Uuid::new_v4().to_string(),
		kid: "kid".into(),
		expires_at: Timestamp::now(),
		encrypted_to: "thumbprint".into(),
		origin: "https://hospital.example.org".into(),
	}
}

#[tokio::test(flavor = "multi_thread")]
async fn a_person_at_their_limit_is_refused() {
	commons_tests::server::run(async |mut conn, _, private| {
		let t = tamanu(&mut conn, "https://hospital.example.org", Some("k")).await;
		let me = Actor::operator("admin@localhost", None);
		for _ in 0..tamanu_sign_in::PER_PERSON {
			audit::record(&mut conn, &me, &issued(Uuid::new_v4()))
				.await
				.unwrap();
		}
		private
			.post("/api/tamanu_sign_in/issue")
			.json(&issue(t.id, "public"))
			.await
			.assert_status(axum::http::StatusCode::TOO_MANY_REQUESTS);
	})
	.await;
}

#[tokio::test(flavor = "multi_thread")]
async fn sign_ins_at_once_are_counted_one_after_another() {
	commons_tests::server::run(async |mut conn, _, private| {
		let t = tamanu(&mut conn, "https://hospital.example.org", Some("k")).await;
		let me = Actor::operator("admin@localhost", None);
		for _ in 1..tamanu_sign_in::PER_PERSON {
			audit::record(&mut conn, &me, &issued(Uuid::new_v4()))
				.await
				.unwrap();
		}
		let statuses: Vec<_> = futures::future::join_all((0..5).map(|_| async {
			private
				.post("/api/tamanu_sign_in/issue")
				.json(&issue(t.id, "public"))
				.await
				.status_code()
		}))
		.await;
		assert_eq!(
			statuses
				.iter()
				.filter(|s| **s == axum::http::StatusCode::OK)
				.count(),
			1,
			"one below the limit lets one through: {statuses:?}"
		);
	})
	.await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tamanu_at_its_limit_is_refused() {
	commons_tests::server::run(async |mut conn, _, private| {
		let t = tamanu(&mut conn, "https://hospital.example.org", Some("k")).await;
		let other = Actor::operator("someone@example.org", None);
		for _ in 0..tamanu_sign_in::PER_TAMANU {
			audit::record(&mut conn, &other, &issued(t.id))
				.await
				.unwrap();
		}
		private
			.post("/api/tamanu_sign_in/issue")
			.json(&issue(t.id, "public"))
			.await
			.assert_status(axum::http::StatusCode::TOO_MANY_REQUESTS);
	})
	.await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_caller_below_the_pm_level_is_refused() {
	crate::access_support::trust_headers();
	crate::access_support::run_with_policy(None, async |mut conn, private, _| {
		let t = tamanu(&mut conn, "https://hospital.example.org", Some("k")).await;
		private
			.post("/api/tamanu_sign_in/issue")
			.add_header("Tailscale-User-Login", "someone@example.org")
			.add_header("Tailscale-User-Name", "Someone")
			.json(&issue(t.id, "public"))
			.await
			.assert_status_forbidden();
	})
	.await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_application_page_and_projects_view_say_where_sign_in_is() {
	commons_tests::server::run(async |mut conn, _, private| {
		let t = tamanu(&mut conn, "https://hospital.example.org", Some("k")).await;
		conn.batch_execute(&format!(
			"INSERT INTO server_groups (id, name) VALUES ('{0}', 'Project'); \
			 UPDATE machines SET group_id = '{0}', rank = 'production' WHERE id = '{1}'; \
			 UPDATE applications SET group_id = '{0}' WHERE id = '{1}'",
			Uuid::new_v4(),
			t.id
		))
		.await
		.unwrap();

		let detail = async || {
			private
				.post("/api/fleet/applications/get_detail")
				.json(&json!({ "server_id": t.id }))
				.await
				.json::<Value>()["sign_in"]
				.clone()
		};
		let projects = async || {
			private
				.post("/api/fleet/groups/projects")
				.json(&json!({}))
				.await
				.json::<Value>()[0]["tamanu"][0]["sign_in"]
				.clone()
		};

		assert_eq!(
			detail().await,
			json!({ "address": "public", "declared": false })
		);
		assert_eq!(
			projects().await,
			json!([
				{ "address": "public", "declared": false },
				{ "address": "tailnet", "declared": false },
			])
		);

		ReportedDetail::record_for_application(
			&mut conn,
			t.id,
			"agent",
			&json!({}),
			None,
			&[tamanu_sign_in::CAPABILITY.to_owned()],
		)
		.await
		.unwrap();
		assert_eq!(
			detail().await,
			json!({ "address": "public", "declared": true })
		);
	})
	.await;
}
