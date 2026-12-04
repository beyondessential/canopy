//! Changing principals, credentials, holdings, roles and grants, and the guards
//! over any change that narrows access.
//!
//! Spec: `ACC`, `ACCROL`, `ACCGRT`.

use commons_tests::axum_test::TestServer;
use serde_json::{Value, json};

use crate::access_support::{
	give, holds, log, post_in, problem, raised, run_with_policy, trust_headers,
};

async fn call(private: &TestServer, path: &str, body: Value) -> Value {
	let response = private.post(path).json(&body).await;
	json!({
		"status": response.status_code().as_u16(),
		"body": response.text().parse::<Value>().unwrap_or(Value::Null),
	})
}

async fn ok(private: &TestServer, path: &str, body: Value) -> Value {
	let answer = call(private, path, body).await;
	assert_eq!(answer["status"], 200, "{path}: {answer}");
	answer["body"].clone()
}

// spec: ACC#principals, ACC#credentials
#[tokio::test(flavor = "multi_thread")]
async fn an_administrator_makes_a_principal_and_adds_it_credentials_of_the_kinds_it_may_hold() {
	commons_tests::server::run(async |mut conn, _public, private| {
		let ci = ok(
			&private,
			"/api/principals/create",
			json!({ "kind": "ci_workflow", "name": "release" }),
		)
		.await;
		let ci_id = ci["id"].as_str().unwrap();

		let added = ok(
			&private,
			"/api/principals/add_credential",
			json!({
				"principal_id": ci_id,
				"credential": {
					"kind": "github_actions",
					"repository": "example/infra",
					"workflow_file": ".github/workflows/release.yml",
				},
			}),
		)
		.await;
		assert_eq!(added["credential"]["kind"], "github_actions");
		assert_eq!(added["secret"], Value::Null);

		// A bearer token belongs to a fleet query agent alone, and its secret is
		// in the response that mints it.
		let refused = call(
			&private,
			"/api/principals/add_credential",
			json!({ "principal_id": ci_id, "credential": { "kind": "bearer_token" } }),
		)
		.await;
		assert_eq!(refused["status"], 400, "{refused}");

		let agent = ok(
			&private,
			"/api/principals/create",
			json!({ "kind": "fleet_query_agent", "name": "assistant" }),
		)
		.await;
		let minted = ok(
			&private,
			"/api/principals/add_credential",
			json!({ "principal_id": agent["id"], "credential": { "kind": "bearer_token" } }),
		)
		.await;
		assert!(
			minted["secret"]
				.as_str()
				.unwrap()
				.starts_with("canopy_mcp_")
		);
		let detail = ok(
			&private,
			"/api/principals/get",
			json!({ "id": agent["id"] }),
		)
		.await;
		assert!(
			!detail
				.to_string()
				.contains(minted["secret"].as_str().unwrap()),
			"the secret is not presented again"
		);

		// Another principal may not hold an identical live credential.
		let other = ok(
			&private,
			"/api/principals/create",
			json!({ "kind": "ci_workflow", "name": "other" }),
		)
		.await;
		let same = call(
			&private,
			"/api/principals/add_credential",
			json!({
				"principal_id": other["id"],
				"credential": {
					"kind": "github_actions",
					"repository": "example/infra",
					"workflow_file": ".github/workflows/release.yml",
				},
			}),
		)
		.await;
		assert_eq!(same["status"], 409, "{same}");

		let name_taken = call(
			&private,
			"/api/principals/create",
			json!({ "kind": "service", "name": "RELEASE" }),
		)
		.await;
		assert_eq!(name_taken["status"], 409, "{name_taken}");
		let blank = call(
			&private,
			"/api/principals/create",
			json!({ "kind": "service", "name": "  " }),
		)
		.await;
		assert_eq!(blank["status"], 400);
		let person = call(
			&private,
			"/api/principals/create",
			json!({ "kind": "person", "name": "someone@example.com" }),
		)
		.await;
		assert_eq!(
			person["status"], 400,
			"a person is made from a login, not by an administrator"
		);

		assert_eq!(log(&mut conn, "principal_created").await.len(), 3);
		let added = log(&mut conn, "credential_added").await;
		assert_eq!(added.len(), 2);
		assert!(
			!serde_json::to_string(&added)
				.unwrap()
				.contains("canopy_mcp_"),
			"no secret is recorded"
		);

		let id = other["id"].as_str().unwrap();
		ok(&private, "/api/principals/delete", json!({ "id": id })).await;
		assert_eq!(log(&mut conn, "principal_deleted").await.len(), 1);
	})
	.await;
}

// spec: ACCROL#roles, ACCROL#holdings
#[tokio::test(flavor = "multi_thread")]
async fn a_role_is_made_given_directly_queried_suspended_and_deleted() {
	commons_tests::server::run(async |mut conn, _public, private| {
		let role = ok(
			&private,
			"/api/roles/create",
			json!({
				"name": "Windows",
				"permissions": [{ "noun": "maintenance_windows", "verb": "write" }],
			}),
		)
		.await;
		let role_id = role["id"].as_str().unwrap();

		let blank = call(
			&private,
			"/api/roles/create",
			json!({ "name": " ", "permissions": [] }),
		)
		.await;
		assert_eq!(blank["status"], 400);
		let taken = call(
			&private,
			"/api/roles/create",
			json!({ "name": "windows", "permissions": [] }),
		)
		.await;
		assert_eq!(taken["status"], 409);
		let impossible = call(
			&private,
			"/api/roles/create",
			json!({ "name": "x", "permissions": [{ "noun": "audit_log", "verb": "write" }] }),
		)
		.await;
		assert_eq!(
			impossible["status"], 400,
			"a noun does not accept a verb it lacks"
		);

		let agent = ok(
			&private,
			"/api/principals/create",
			json!({ "kind": "service", "name": "scheduler" }),
		)
		.await;
		ok(
			&private,
			"/api/principals/give_role",
			json!({ "principal_id": agent["id"], "role_id": role_id, "reason": "nightly work" }),
		)
		.await;

		let who = ok(
			&private,
			"/api/query_permissions/ask",
			json!({ "noun": "maintenance_windows", "verb": "write" }),
		)
		.await;
		let holders: Vec<&str> = who["holders"]
			.as_array()
			.unwrap()
			.iter()
			.map(|holder| holder["name"].as_str().unwrap())
			.collect();
		assert_eq!(holders, ["scheduler"]);
		assert_eq!(who["holders"][0]["ways"][0]["role_name"], "Windows");
		assert_eq!(who["holders"][0]["ways"][0]["how"], "direct");

		// A suspended role gives nothing, and a suspended principal is listed apart.
		ok(
			&private,
			"/api/roles/suspend",
			json!({ "id": role_id, "reason": "review" }),
		)
		.await;
		let none = ok(
			&private,
			"/api/query_permissions/ask",
			json!({ "noun": "maintenance_windows", "verb": "write" }),
		)
		.await;
		assert!(none["holders"].as_array().unwrap().is_empty());
		ok(&private, "/api/roles/resume", json!({ "id": role_id })).await;

		ok(
			&private,
			"/api/principals/suspend",
			json!({ "id": agent["id"], "reason": "lost" }),
		)
		.await;
		let suspended = ok(
			&private,
			"/api/query_permissions/ask",
			json!({ "noun": "maintenance_windows", "verb": "write" }),
		)
		.await;
		assert!(suspended["holders"].as_array().unwrap().is_empty());
		assert_eq!(suspended["suspended"][0]["suspended_reason"], "lost");

		let detail = ok(&private, "/api/roles/get", json!({ "id": role_id })).await;
		assert_eq!(detail["members"].as_array().unwrap().len(), 1);

		ok(&private, "/api/roles/delete", json!({ "id": role_id })).await;
		let after = ok(
			&private,
			"/api/principals/get",
			json!({ "id": agent["id"] }),
		)
		.await;
		assert!(
			after["direct"].as_array().unwrap().is_empty(),
			"deleting a role ends its holdings"
		);

		for action in [
			"role_created",
			"role_holding_given",
			"role_suspended",
			"role_resumed",
			"principal_suspended",
			"role_deleted",
		] {
			assert_eq!(log(&mut conn, action).await.len(), 1, "{action}");
		}
	})
	.await;
}

// spec: ACCGRT#grants-in-common, ACCGRT#machine-conditions
#[tokio::test(flavor = "multi_thread")]
async fn a_grant_is_made_edited_suspended_and_deleted_and_a_default_case_only_changes_its_roles() {
	commons_tests::server::run(async |mut conn, _public, private| {
		let roles = ok(&private, "/api/roles/list", json!({})).await;
		let role = |name: &str| {
			roles
				.as_array()
				.unwrap()
				.iter()
				.find(|row| row["role"]["name"] == name)
				.unwrap()["role"]["id"]
				.clone()
		};

		let grant = ok(
			&private,
			"/api/grants/create",
			json!({
				"origin": "tailnet",
				"name": "releasers",
				"condition": { "kind": "tailnet", "key": "teams", "operator": "contains", "value": "release" },
				"role_ids": [role("releaser")],
			}),
		)
		.await;
		assert_eq!(grant["role_names"], json!(["releaser"]));

		let machine = ok(
			&private,
			"/api/grants/create",
			json!({
				"origin": "machine",
				"name": "production boxes",
				"condition": { "kind": "machine", "condition": { "field": "rank", "value": "production" } },
				"role_ids": [role("releaser")],
			}),
		)
		.await;
		let wrong_kind = call(
			&private,
			"/api/grants/create",
			json!({
				"origin": "machine",
				"name": "mixed up",
				"condition": { "kind": "tailnet", "key": "x", "operator": "equals", "value": true },
				"role_ids": [],
			}),
		)
		.await;
		assert_eq!(wrong_kind["status"], 400);

		let listed = ok(&private, "/api/grants/list", json!({ "origin": "tailnet" })).await;
		let names: Vec<_> = listed
			.as_array()
			.unwrap()
			.iter()
			.map(|grant| {
				(
					grant["name"].clone(),
					grant["is_default"].as_bool().unwrap(),
				)
			})
			.collect();
		assert_eq!(
			names.last().unwrap().1,
			true,
			"the default case is listed last"
		);

		ok(
			&private,
			"/api/grants/suspend",
			json!({ "id": grant["id"], "reason": "review" }),
		)
		.await;
		ok(&private, "/api/grants/resume", json!({ "id": grant["id"] })).await;
		ok(
			&private,
			"/api/grants/delete",
			json!({ "id": machine["id"] }),
		)
		.await;

		let default = listed
			.as_array()
			.unwrap()
			.iter()
			.find(|grant| grant["is_default"] == true)
			.unwrap();
		let renamed = call(
			&private,
			"/api/grants/update",
			json!({ "id": default["id"], "name": "everyone", "role_ids": [role("everyone")] }),
		)
		.await;
		assert_eq!(
			renamed["status"], 400,
			"a default case has no name to change"
		);
		ok(
			&private,
			"/api/grants/update",
			json!({ "id": default["id"], "role_ids": [role("everyone"), role("notes")] }),
		)
		.await;
		let undeletable = call(
			&private,
			"/api/grants/delete",
			json!({ "id": default["id"] }),
		)
		.await;
		assert_eq!(undeletable["status"], 400);

		for action in [
			"grant_created",
			"grant_suspended",
			"grant_resumed",
			"grant_deleted",
			"grant_edited",
		] {
			assert!(!log(&mut conn, action).await.is_empty(), "{action}");
		}
	})
	.await;
}

// spec: ACC#guards
#[tokio::test(flavor = "multi_thread")]
async fn a_change_that_takes_the_callers_own_access_asks_and_one_that_leaves_nobody_is_refused() {
	trust_headers();

	run_with_policy(None, async |mut conn, private, _| {
		give(&mut conn, "lee@example.com", "admin").await;
		let session = raised(&private, "lee@example.com", "danger").await;
		let act = async |path: &str, body: Value| {
			post_in(
				&private,
				path,
				Some("lee@example.com"),
				Some(&session),
				body,
			)
			.await
		};

		let lee = act("/api/principals/list", json!({})).await;
		let lee_id = lee["body"]["shown"]
			.as_array()
			.unwrap()
			.iter()
			.find(|row| row["principal"]["name"] == "lee@example.com")
			.unwrap()["principal"]["id"]
			.clone();
		let detail = act("/api/principals/get", json!({ "id": lee_id })).await;
		let holding = detail["body"]["direct"][0]["holding"]["id"].clone();

		// The only one who can edit principals and roles cannot end their own.
		let lockout = act(
			"/api/principals/end_holding",
			json!({ "holding_id": holding }),
		)
		.await;
		assert_eq!(lockout["status"], 409, "{lockout}");
		assert!(problem(&lockout).ends_with("/conflict"));
		assert!(
			lockout["body"]["title"]
				.as_str()
				.unwrap()
				.contains("nobody able to edit principals and roles")
		);

		// With another who can, ending their own asks first.
		give(&mut conn, "dana@example.com", "admin").await;
		let asked = act(
			"/api/principals/end_holding",
			json!({ "holding_id": holding }),
		)
		.await;
		assert_eq!(asked["status"], 409, "{asked}");
		assert!(problem(&asked).ends_with("access-reduction-unconfirmed"));
		let comparison: Value =
			serde_json::from_str(asked["body"]["detail"].as_str().unwrap()).unwrap();
		assert!(!comparison["caller"].as_array().unwrap().is_empty());

		let still = act("/api/principals/get", json!({ "id": lee_id })).await;
		assert_eq!(
			still["body"]["direct"].as_array().unwrap().len(),
			1,
			"nothing was applied"
		);

		let done = act(
			"/api/principals/end_holding",
			json!({ "holding_id": holding, "confirmed": true }),
		)
		.await;
		assert_eq!(done["status"], 200, "{done}");
	})
	.await;
}

/// The list an operator opens carries the principals it shows, those needing
/// attention first, and the number of the rest. The fleet's machines, and the
/// people holding only the default role, are read when they are asked for.
// spec: ACC#principals-list
#[tokio::test(flavor = "multi_thread")]
async fn the_principals_list_holds_back_the_fleet_until_it_is_asked_for() {
	commons_tests::server::run(async |mut conn, _public, private| {
		use database::diesel_async::SimpleAsyncConnection as _;

		conn.batch_execute(
			"INSERT INTO principals (kind, name) VALUES \
			 ('machine', 'box-one'), ('machine', 'box-two'), ('service', 'ci'); \
			 INSERT INTO principals (kind, name, suspended_at, suspended_by, suspended_reason) \
			 VALUES ('service', 'retired', now(), 'test', 'done'); \
			 INSERT INTO holdings (principal_id, role_id, reason) \
			 SELECT p.id, r.id, 'test' FROM principals p, roles r \
			 WHERE p.name = 'ci' AND r.name = 'releaser'",
		)
		.await
		.expect("seed");

		let shown: Value = private
			.post("/api/principals/list")
			.json(&json!({}))
			.await
			.json();
		let names: Vec<&str> = shown["shown"]
			.as_array()
			.unwrap()
			.iter()
			.map(|row| row["principal"]["name"].as_str().unwrap())
			.collect();
		assert!(
			!names.contains(&"box-one"),
			"a machine is held back: {names:?}"
		);
		assert_eq!(shown["held_back_machines"], 2);
		assert_eq!(
			names.first(),
			Some(&"retired"),
			"the suspended principal comes first: {names:?}"
		);
		assert!(names.contains(&"ci"), "a service is shown: {names:?}");

		// The fleet comes a page at a time.
		let first: Value = private
			.post("/api/principals/list")
			.json(&json!({ "held_back": true, "limit": 1 }))
			.await
			.json();
		assert_eq!(first["shown"].as_array().unwrap().len(), 1, "{first}");
		let second: Value = private
			.post("/api/principals/list")
			.json(&json!({ "held_back": true, "limit": 1, "offset": 1 }))
			.await
			.json();
		assert_ne!(
			first["shown"][0]["principal"]["id"], second["shown"][0]["principal"]["id"],
			"the next page is the next principals"
		);

		let back: Value = private
			.post("/api/principals/list")
			.json(&json!({ "held_back": true }))
			.await
			.json();
		let back_names: Vec<&str> = back["shown"]
			.as_array()
			.unwrap()
			.iter()
			.map(|row| row["principal"]["name"].as_str().unwrap())
			.collect();
		assert!(back_names.contains(&"box-one"), "{back_names:?}");
		assert!(back_names.contains(&"box-two"), "{back_names:?}");
		assert!(!back_names.contains(&"ci"), "{back_names:?}");
	})
	.await;
}

/// Giving a role replaces the end date of a holding the principal already has,
/// so an end that has passed would end it. That is refused, and the guards run
/// over the change as they do over every other that can narrow access.
// spec: ACC#guards
#[tokio::test(flavor = "multi_thread")]
async fn giving_a_role_is_guarded_and_refuses_an_end_that_has_passed() {
	trust_headers();

	run_with_policy(None, async |mut conn, private, _| {
		give(&mut conn, "lee@example.com", "admin").await;
		let session = raised(&private, "lee@example.com", "danger").await;
		let act = async |path: &str, body: Value| {
			post_in(
				&private,
				path,
				Some("lee@example.com"),
				Some(&session),
				body,
			)
			.await
		};

		let lee = act("/api/principals/list", json!({})).await;
		let lee_id = lee["body"]["shown"]
			.as_array()
			.unwrap()
			.iter()
			.find(|row| row["principal"]["name"] == "lee@example.com")
			.unwrap()["principal"]["id"]
			.clone();
		let admin_role = act("/api/roles/list", json!({})).await;
		let admin_id = admin_role["body"]
			.as_array()
			.unwrap()
			.iter()
			.find(|row| row["role"]["name"] == "admin")
			.unwrap()["role"]["id"]
			.clone();

		// An end that has already passed is an ending dressed as a giving.
		let past = act(
			"/api/principals/give_role",
			json!({
				"principal_id": lee_id,
				"role_id": admin_id,
				"ends_at": "2020-01-01T00:00:00Z",
			}),
		)
		.await;
		assert_eq!(past["status"], 400, "{past}");

		// An end still to come takes nothing yet, so it is given, and the
		// holding it replaced keeps its role live.
		let given = act(
			"/api/principals/give_role",
			json!({
				"principal_id": lee_id,
				"role_id": admin_id,
				"ends_at": "2099-01-01T00:00:00Z",
			}),
		)
		.await;
		assert_eq!(given["status"], 200, "{given}");
		assert!(
			holds(&private, "lee@example.com", "write principals").await,
			"the holding is still live"
		);
	})
	.await;
}
