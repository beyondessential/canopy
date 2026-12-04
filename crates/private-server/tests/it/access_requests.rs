//! A caller's principal and permissions, resolved through the real identity path
//! end to end.
//!
//! Spec: `ACC#requests`, `ACCGRT`.

use database::diesel_async::SimpleAsyncConnection as _;
use serde_json::{Value, json};

use commons_servers::tailnet_directory::TailnetDirectory;

use crate::access_support::{
	give, holds, post, principal_of, problem, run_with_directory, run_with_policy, trust_headers,
};

// spec: ACC#principals, ACCGRT#provisioning
#[tokio::test(flavor = "multi_thread")]
async fn the_first_request_of_a_login_makes_its_person_who_holds_what_the_default_case_gives() {
	trust_headers();

	run_with_policy(None, async |mut conn, private, _| {
		let answer = principal_of(&private, Some("Pat@Example.com")).await;
		assert_eq!(answer["principal"]["kind"], "person");
		assert_eq!(answer["principal"]["name"], "Pat@Example.com");

		assert!(holds(&private, "pat@example.com", "read machines").await);
		assert!(!holds(&private, "pat@example.com", "write machines").await);
		assert!(!holds(&private, "pat@example.com", "read principals").await);

		let same = principal_of(&private, Some("PAT@EXAMPLE.COM")).await;
		assert_eq!(
			same["principal"]["id"], answer["principal"]["id"],
			"a login is compared ignoring case"
		);
		let people = database::access::principals::Principal::list_by_kind(
			&mut conn,
			database::access::principals::PrincipalKind::Person,
		)
		.await
		.unwrap();
		assert_eq!(people.len(), 1);

		assert_eq!(principal_of(&private, None).await, Value::Null);
	})
	.await;
}

// spec: ACCGRT#canopy-capability-value
#[tokio::test(flavor = "multi_thread")]
async fn the_tailnet_policy_gives_roles_through_the_tailnet_grants() {
	trust_headers();

	let policy = json!({
		"groups": { "group:ops": ["Lee@BES.au"], "group:pms": ["pat@bes.au"] },
		"grants": [
			{
				"app": { "bes.au/cap/canopy": [{ "admin": true }] },
				"dst": ["tag:server-canopy"],
				"src": ["group:ops"],
			},
			{
				"app": { "bes.au/cap/canopy": [{ "pm": true }] },
				"dst": ["tag:server-canopy"],
				"src": ["group:pms"],
			},
			{
				"app": { "bes.au/cap/canopy": [{ "pm": true }] },
				"dst": ["tag:server-other"],
				"src": ["sam@bes.au"],
			},
		],
	});
	run_with_policy(Some(policy), async |_, private, directory| {
		assert!(holds(&private, "lee@bes.au", "write principals").await);
		assert!(holds(&private, "pat@bes.au", "write projects").await);
		assert!(!holds(&private, "pat@bes.au", "write principals").await);
		assert!(
			!holds(&private, "sam@bes.au", "write projects").await,
			"a grant to another tag gives nothing"
		);

		// An unreadable policy withdraws nothing: the last good read stands.
		directory
			.expect("a directory")
			.refresh_policy()
			.await
			.expect_err("the test directory's API is unreachable");
		assert!(holds(&private, "lee@bes.au", "write principals").await);
	})
	.await;
}

/// A directory configured but never read tells Canopy nothing about what the
/// policy gives, which is not a policy that gives nothing. The layer that
/// decides a request and the probe that reports permissions must answer that
/// state the same way: an error, never narrower permissions.
// spec: ACC#reporting-permissions-to-a-caller
#[tokio::test(flavor = "multi_thread")]
async fn a_configured_but_unread_tailnet_policy_refuses_rather_than_narrowing() {
	trust_headers();

	// `for_test` builds a directory whose policy no read has succeeded against.
	run_with_directory(
		Some(TailnetDirectory::for_test([])),
		async |_, private, _| {
			let refused = post(
				&private,
				"/api/fleet/machines/list",
				Some("pat@example.com"),
				json!({}),
			)
			.await;
			assert_eq!(refused["status"], 503, "{refused}");
			assert!(
				problem(&refused).ends_with("auth-tailnet-directory-unavailable"),
				"{refused}"
			);

			let probe = post(
				&private,
				"/api/commons/current_principal",
				Some("pat@example.com"),
				json!({}),
			)
			.await;
			assert_eq!(
				probe["status"], refused["status"],
				"the probe and the layer answer an unread policy alike: {probe}"
			);
		},
	)
	.await;

	// With no directory configured at all there is no policy to read, and the
	// default grant decides the request as before.
	run_with_policy(None, async |_, private, _| {
		let served = post(
			&private,
			"/api/fleet/machines/list",
			Some("pat@example.com"),
			json!({}),
		)
		.await;
		assert_eq!(served["status"], 200, "{served}");
	})
	.await;
}

// spec: ACCROL#holdings
#[tokio::test(flavor = "multi_thread")]
async fn a_direct_holding_gives_its_role_until_its_date_passes() {
	trust_headers();

	run_with_policy(None, async |mut conn, private, _| {
		give(&mut conn, "dana@example.com", "pm").await;
		assert!(holds(&private, "dana@example.com", "write projects").await);

		conn.batch_execute(
			"UPDATE holdings SET ends_at = now() - interval '1 minute' \
			 WHERE principal_id = (SELECT id FROM principals WHERE name = 'dana@example.com')",
		)
		.await
		.unwrap();
		assert!(!holds(&private, "dana@example.com", "write projects").await);
	})
	.await;
}

// spec: ACC#suspension, ACC#credentials
#[tokio::test(flavor = "multi_thread")]
async fn a_suspended_principal_and_a_revoked_login_are_refused_whatever_they_hold() {
	trust_headers();

	run_with_policy(None, async |mut conn, private, _| {
		give(&mut conn, "dana@example.com", "admin").await;
		give(&mut conn, "lee@example.com", "admin").await;

		conn.batch_execute(
			"UPDATE principals SET suspended_at = now(), suspended_by = 'x', suspended_reason = 'y' \
			 WHERE name = 'dana@example.com'; \
			 UPDATE credentials SET revoked_at = now() \
			 WHERE kind = 'tailnet_login' AND login = 'lee@example.com'",
		)
		.await
		.unwrap();

		let suspended = post(
			&private,
			"/api/audit/list",
			Some("dana@example.com"),
			json!({}),
		)
		.await;
		assert_eq!(suspended["status"], 403);
		assert!(problem(&suspended).ends_with("auth-principal-suspended"));

		let revoked = post(
			&private,
			"/api/audit/list",
			Some("lee@example.com"),
			json!({}),
		)
		.await;
		assert_eq!(revoked["status"], 401);
		assert!(problem(&revoked).ends_with("auth-credential-revoked"));
	})
	.await;
}

// spec: ACC#requests
#[tokio::test(flavor = "multi_thread")]
async fn a_request_needing_a_permission_the_caller_lacks_is_refused_naming_it() {
	trust_headers();

	run_with_policy(None, async |_, private, _| {
		let refused = post(
			&private,
			"/api/audit/list",
			Some("stranger@example.com"),
			json!({}),
		)
		.await;
		assert_eq!(refused["status"], 403);
		assert!(problem(&refused).ends_with("auth-insufficient-permissions"));
		assert!(
			refused["body"]["title"]
				.as_str()
				.unwrap()
				.contains("Audit log"),
			"{refused}"
		);

		let anonymous = post(&private, "/api/audit/list", None, json!({})).await;
		assert_eq!(anonymous["status"], 401);
	})
	.await;
}
