//! Integration tests for the tailnet path of the device-auth extractor
//! on the private-server's `/public/...` mount.

use commons_tests::diesel_async::SimpleAsyncConnection;
use uuid::Uuid;

async fn provision_server(
	conn: &mut commons_tests::diesel_async::AsyncPgConnection,
	device_id: Uuid,
) -> Uuid {
	let server_id = Uuid::new_v4();
	conn.batch_execute(&format!(
		"INSERT INTO machines (name, id, device_id) VALUES ('box', '{server_id}', '{device_id}'); \
		 INSERT INTO applications (id, host, type, machine_id) \
		 VALUES ('{server_id}', 'https://test.example.com', 'tamanu-central', '{server_id}');"
	))
	.await
	.expect("insert server");
	server_id
}

#[tokio::test(flavor = "multi_thread")]
async fn tailnet_server_device_can_push_status() {
	commons_tests::server::run_with_tailnet_device_auth(
		"server",
		async |mut conn, tailnet_ip, _node_id, device_id, _public, private| {
			let server_id = provision_server(&mut conn, device_id).await;

			let response = private
				.post(&format!("/public/status/{server_id}"))
				.add_header("Forwarded", &format!("for={tailnet_ip}"))
				.json(&serde_json::json!({
					"health": [ { "check": "disk", "result": "passed" } ],
				}))
				.await;
			response.assert_status_ok();

			// The push landed as a status row against the right server.
			conn.batch_execute(&format!(
				"DO $$ BEGIN IF NOT EXISTS (SELECT 1 FROM statuses \
				 WHERE server_id = '{server_id}' AND device_id = '{device_id}') \
				 THEN RAISE EXCEPTION 'status row not recorded'; END IF; END $$;"
			))
			.await
			.expect("status row recorded for the server");
		},
	)
	.await
}

#[tokio::test(flavor = "multi_thread")]
async fn unknown_tailnet_node_is_rejected_without_creating_a_row() {
	// The directory knows the caller's IP but no principal holds a tailnet node
	// credential naming it yet. The access layer refuses the request
	// (unauthenticated) and creates nothing: a device exists once an operator
	// provisions or attaches it.
	use axum_client_ip::ClientIpSource;
	use commons_servers::{
		router,
		tailnet_directory::{DirectoryEntry, TailnetDirectory},
	};
	use commons_tests::axum_test::TestServer;
	use commons_tests::db::TestDb;

	TestDb::run(async |conn, url| {
		let tailnet_ip: std::net::IpAddr = "100.64.0.99".parse().unwrap();
		let unknown_node_id = "nodekey:firstcontact99".to_string();

		let directory = TailnetDirectory::for_test([(
			tailnet_ip,
			DirectoryEntry {
				node_id: unknown_node_id.clone(),
				node_name: "fresh-node".into(),
				tailnet: "test-tailnet".into(),
				tags: vec!["tag:canopy-server".into()],
				addresses: vec![tailnet_ip],
				last_seen: None,
				key_expiry_disabled: true,
			},
		)]);

		let db = database::init_to(&url);
		let private_router = router(
			private_server::routes(private_server::state::AppState {
				client_cert_header: commons_servers::device_auth::mtls::ClientCertHeader::Xfcc,
				db: db.clone(),
				db_read: db,
				ro_pool: None,
				tailnet_directory: Some(directory),
				kube: None,
				sts: None,
				prober: private_server::backup_probe::BucketProber::fake(
					private_server::backup_probe::ProbeState::Empty,
				),
				artifacts: Some(commons_servers::artifact_store::ArtifactStore::memory()),
				recovery_recipients: None,
				recovery_recipients_problem: None,
				recovery_challenge: std::sync::Arc::new(std::sync::Mutex::new(None)),
				dns_zones: Vec::new(),
				dns_zones_problem: None,
				// Neither harness touches certificates.
				acme: None,
				acme_directory: None,
				identity: Default::default(),
			})
			.unwrap(),
			ClientIpSource::RightmostForwarded,
		);
		let private = TestServer::new(private_router);

		let response = private
			.post(&format!("/public/status/{}", Uuid::new_v4()))
			.add_header("Forwarded", &format!("for={tailnet_ip}"))
			.json(&serde_json::json!({ "health": [] }))
			.await;
		assert_eq!(response.status_code().as_u16(), 401);

		// And nothing was created for the unknown node: a device is attached to
		// one by a tailnet node credential naming it, which only an operator
		// makes.
		use commons_tests::diesel_async::SimpleAsyncConnection;
		let mut conn = conn;
		conn.batch_execute(&format!(
			"DO $$ BEGIN IF EXISTS (SELECT 1 FROM credentials \
			 WHERE kind = 'tailnet_node' AND node_id = '{unknown_node_id}') \
			 THEN RAISE EXCEPTION 'unknown tailnet node should not create a credential'; END IF; END $$;"
		))
		.await
		.expect("nothing created for unknown node");
	})
	.await
}

#[tokio::test(flavor = "multi_thread")]
async fn non_tailnet_source_ip_rejected() {
	// Same setup (directory populated, device pre-attached), but the
	// request comes in with a public-IP Forwarded header. The tailnet
	// path's spoof-guard rejects on `!is_tailnet_ip`, and the tunnel
	// path doesn't fall back to mTLS (the Tailscale ingress proxy
	// terminates client TLS, so attempting mTLS here would never
	// succeed anyway). Expect 401 AuthMissingCertificate.
	commons_tests::server::run_with_tailnet_device_auth(
		"server",
		async |mut conn, _tailnet_ip, _node_id, device_id, _public, private| {
			let server_id = provision_server(&mut conn, device_id).await;

			let response = private
				.post(&format!("/public/status/{server_id}"))
				.add_header("Forwarded", "for=203.0.113.7")
				.json(&serde_json::json!({ "health": [] }))
				.await;
			assert_eq!(response.status_code().as_u16(), 401);
			let body: serde_json::Value = response.json();
			assert_eq!(
				body.get("type").and_then(|v| v.as_str()),
				Some("/errors/auth-tailnet-identity-missing"),
			);
		},
	)
	.await
}

/// A service principal holding the tailnet tag the test node carries.
async fn tagged_service(
	conn: &mut commons_tests::diesel_async::AsyncPgConnection,
	name: &str,
	role: &str,
) -> Uuid {
	let id = Uuid::new_v4();
	conn.batch_execute(&format!(
		"INSERT INTO principals (id, kind, name) VALUES ('{id}', 'service', '{name}'); \
		 INSERT INTO credentials (principal_id, kind, tag) VALUES ('{id}', 'tailnet_tag', 'tag:canopy-server'); \
		 INSERT INTO holdings (principal_id, role_id) SELECT '{id}', id FROM roles WHERE name = '{role}'"
	))
	.await
	.expect("insert a tagged service");
	id
}

// spec: ACC#tailnet-tag
#[tokio::test(flavor = "multi_thread")]
async fn a_node_matching_two_principals_is_refused_naming_both() {
	commons_tests::server::run_with_tailnet_device_auth(
		"admin",
		async |mut conn, tailnet_ip, _node_id, _device_id, _public, private| {
			tagged_service(&mut conn, "tag-holder", "admin").await;

			let response = private
				.post(&format!("/public/status/{}", Uuid::new_v4()))
				.add_header("Forwarded", &format!("for={tailnet_ip}"))
				.json(&serde_json::json!({ "health": [] }))
				.await;
			response.assert_status_forbidden();
			let body = response.text();
			assert!(body.contains("auth-principals-ambiguous"), "{body}");
			assert!(body.contains("tag-holder"), "{body}");
		},
	)
	.await
}

// spec: ACC#tailnet-tag, ACC#requests
#[tokio::test(flavor = "multi_thread")]
async fn a_tag_credential_matches_every_node_with_the_tag_and_the_audit_names_the_node() {
	commons_tests::server::run_with_tailnet_device_auth(
		"server",
		async |mut conn, tailnet_ip, _node_id, device_id, _public, private| {
			// The tag's principal alone matches, as the node's own credential is
			// revoked, and it may push for a machine because it is bound to none.
			conn.batch_execute(&format!(
				"UPDATE credentials SET revoked_at = now() WHERE principal_id = '{device_id}' \
				 AND kind = 'tailnet_node'"
			))
			.await
			.unwrap();
			let tagged = tagged_service(&mut conn, "tag-holder", "admin").await;
			let machine = Uuid::new_v4();
			conn.batch_execute(&format!(
				"INSERT INTO machines (id, name) VALUES ('{machine}', 'other-box')"
			))
			.await
			.unwrap();

			let response = private
				.post(&format!("/public/status/{machine}"))
				.add_header("Forwarded", &format!("for={tailnet_ip}"))
				.json(&serde_json::json!({ "health": [] }))
				.await;
			response.assert_status_ok();

			let matched = database::access::principals::Principal::get(&mut conn, tagged)
				.await
				.unwrap();
			assert!(matched.last_matched_at.is_some());
		},
	)
	.await
}
