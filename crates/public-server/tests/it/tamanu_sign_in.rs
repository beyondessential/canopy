//! What signing in to a Tamanu needs from the device API: the key a box
//! authenticates with, the issuer its agent verifies against, and the
//! capabilities its reporter declares.
//!
//! spec: TSI
//! spec: STA#capabilities

use database::{DeviceKey, reported_detail::ReportedDetail, tamanu_sign_in::CAPABILITY};
use diesel::{sql_query, sql_types};
use diesel_async::{AsyncPgConnection, RunQueryDsl};
use serde_json::{Value, json};
use uuid::Uuid;

async fn machine(conn: &mut AsyncPgConnection, device_id: Uuid) -> Uuid {
	let id = Uuid::new_v4();
	sql_query("INSERT INTO machines (name, id, device_id) VALUES ('box', $1, $2)")
		.bind::<sql_types::Uuid, _>(id)
		.bind::<sql_types::Uuid, _>(device_id)
		.execute(conn)
		.await
		.unwrap();
	id
}

#[tokio::test(flavor = "multi_thread")]
async fn authenticating_notes_the_key_and_the_box_learns_the_issuer() {
	commons_tests::server::run_with_device_auth(
		"server",
		async |mut conn, cert, device_id, public, _| {
			machine(&mut conn, device_id).await;
			let before = DeviceKey::find_by_device(&mut conn, device_id)
				.await
				.unwrap();
			assert_eq!(before[0].last_authenticated_at, None);

			let response = public
				.get("/machines/self")
				.add_header("x-forwarded-client-cert", &format!("Cert={cert}"))
				.await;
			response.assert_status_ok();
			assert_eq!(
				response.json::<Value>()["issuer"],
				commons_tests::server::IDENTITY_ISSUER
			);

			let after = DeviceKey::find_by_device(&mut conn, device_id)
				.await
				.unwrap();
			assert!(after[0].last_authenticated_at.is_some());
			assert_eq!(
				DeviceKey::last_authenticated(&mut conn, device_id)
					.await
					.unwrap()
					.map(|key| key.id),
				Some(after[0].id)
			);
		},
	)
	.await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_push_declares_capabilities_for_its_source() {
	commons_tests::server::run_with_device_auth(
		"server",
		async |mut conn, cert, device_id, public, _| {
			let id = machine(&mut conn, device_id).await;
			let push = async |body: Value| {
				public
					.post(&format!("/status/{id}"))
					.add_header("x-forwarded-client-cert", &format!("Cert={cert}"))
					.json(&body)
					.await
			};
			let facility = |capabilities: Option<Value>| {
				let mut app = json!({ "type": "tamanu-facility" });
				if let Some(capabilities) = capabilities {
					app["capabilities"] = capabilities;
				}
				json!({ "source": "agent", "machine": {}, "applications": { "f": app } })
			};

			push(facility(Some(json!([CAPABILITY, "something-else"]))))
				.await
				.assert_status_ok();
			let application: Uuid = sql_query("SELECT id FROM applications WHERE machine_id = $1")
				.bind::<sql_types::Uuid, _>(id)
				.get_result::<Id>(&mut conn)
				.await
				.unwrap()
				.id;
			let declares = async |conn: &mut AsyncPgConnection| {
				ReportedDetail::declaring(conn, &[application], CAPABILITY)
					.await
					.unwrap()
					.contains(&application)
			};
			assert!(declares(&mut conn).await);

			push(facility(None)).await.assert_status_ok();
			assert!(
				!declares(&mut conn).await,
				"a push without the list declares none"
			);

			for refused in [json!("tamanu-sign-in"), json!([""]), json!([1])] {
				let response = push(facility(Some(refused))).await;
				response.assert_status_bad_request();
				assert!(
					response.json::<Value>()["detail"]
						.as_str()
						.unwrap_or_default()
						.contains("`applications.f.capabilities`")
				);
			}
		},
	)
	.await
}

#[derive(diesel::QueryableByName)]
struct Id {
	#[diesel(sql_type = sql_types::Uuid)]
	id: Uuid,
}
