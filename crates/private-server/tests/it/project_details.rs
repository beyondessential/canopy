//! A group's project details: who edits them, how a change is recorded, and how
//! they read back.
//!
//! Spec: `.workhorse/specs/servers/groups.md` (id `GRP`), "Project details".

use commons_servers::tailnet_directory::TailnetDirectory;
use commons_tests::{axum_test::TestServer, diesel_async::SimpleAsyncConnection};
use database::{
	audit::{Actor, RecordKind},
	diesel_async::AsyncPgConnection,
	tailscale_users::TailscaleUser,
};
use serde_json::{Value, json};

use crate::access_support::{log, post_in, problem, raised};
use crate::access_support::{run_with_directory, run_with_policy, trust_headers};

const PM: &str = "pat@example.com";
const OTHER_PM: &str = "lee@example.com";
const STRANGER: &str = "stranger@example.com";
const LED_BY_OTHER: &str = "11111111-1111-1111-1111-111111111111";
const UNLED: &str = "22222222-2222-2222-2222-222222222222";
const ACTION: &str = "group_project_details_changed";

async fn seed(conn: &mut AsyncPgConnection) {
	conn.batch_execute(&format!(
		"INSERT INTO server_groups (id, name, pm_in_charge) VALUES \
			('{LED_BY_OTHER}', 'Led by another', '{OTHER_PM}'), \
			('{UNLED}', 'Led by no one', NULL);"
	))
	.await
	.expect("seed groups");
}

async fn edit(
	private: &TestServer,
	login: &str,
	session: &str,
	group: &str,
	details: Value,
) -> Value {
	post_in(
		private,
		"/api/fleet/groups/update_project_details",
		Some(login),
		Some(session),
		json!({ "server_group_id": group, "details": details }),
	)
	.await
}

/// The group's project details as its page reads them, read by anyone.
async fn details_of(private: &TestServer, group: &str) -> Value {
	let response = private
		.post("/api/fleet/groups/get")
		.add_header("Tailscale-User-Login", STRANGER)
		.add_header("Tailscale-User-Name", "Someone")
		.json(&json!({ "server_group_id": group }))
		.await;
	response.assert_status_ok();
	response.json::<Value>()["project_details"].clone()
}

// spec: GRP#project-details
#[tokio::test(flavor = "multi_thread")]
async fn a_pm_edits_any_group_and_each_change_is_audited_before_and_after() {
	trust_headers();

	run_with_policy(None, async |mut conn, private, _| {
		seed(&mut conn).await;
		crate::access_support::give(&mut conn, PM, "pm").await;
		let write = raised(&private, PM, "write").await;

		// Someone else is in charge of this one.
		let edited = edit(
			&private,
			PM,
			&write,
			LED_BY_OTHER,
			json!({ "project": "Clinic rollout", "pm_in_charge": OTHER_PM, "ground_contact": "Sam at the clinic" }),
		)
		.await;
		assert_eq!(edited["status"], 200, "{edited}");

		// No one is in charge of this one, and the PM puts themself in charge.
		let edited = edit(
			&private,
			PM,
			&write,
			UNLED,
			json!({ "pm_in_charge": PM }),
		)
		.await;
		assert_eq!(edited["status"], 200, "{edited}");

		let entries = log(&mut conn, ACTION).await;
		assert_eq!(entries.len(), 2, "one entry per edit");
		let by_group = |group: &str| {
			entries
				.iter()
				.find(|entry| entry.records.iter().any(|r| r.id == group))
				.unwrap_or_else(|| panic!("an entry for {group}"))
		};

		let led = by_group(LED_BY_OTHER);
		assert!(matches!(led.records[0].kind, RecordKind::Group));
		assert_eq!(
			led.detail,
			json!({
				"project": { "from": null, "to": "Clinic rollout" },
				"pm_in_charge": null,
				"ground_contact": { "from": null, "to": "Sam at the clinic" },
			}),
			"each changed detail with before and after, nothing for the one left as it was"
		);
		assert!(
			matches!(&led.actor, Actor::Operator { login, .. } if login == PM),
			"{:?}",
			led.actor
		);
		assert_eq!(
			by_group(UNLED).detail,
			json!({
				"project": null,
				"pm_in_charge": { "from": null, "to": PM },
				"ground_contact": null,
			}),
		);

		// The same details again leave everything as it was and record nothing.
		let again = edit(
			&private,
			PM,
			&write,
			LED_BY_OTHER,
			json!({ "project": "Clinic rollout", "pm_in_charge": OTHER_PM, "ground_contact": " Sam at the clinic " }),
		)
		.await;
		assert_eq!(again["status"], 200, "{again}");
		assert_eq!(log(&mut conn, ACTION).await.len(), 2, "no entry for an unchanged save");

		// Clearing one records its old value against none.
		let cleared = edit(
			&private,
			PM,
			&write,
			LED_BY_OTHER,
			json!({ "project": "", "pm_in_charge": OTHER_PM, "ground_contact": "Sam at the clinic" }),
		)
		.await;
		assert_eq!(cleared["status"], 200, "{cleared}");
		let entries = log(&mut conn, ACTION).await;
		assert_eq!(entries.len(), 3);
		assert!(
			entries.iter().any(|entry| entry.detail
				== json!({
					"project": { "from": "Clinic rollout", "to": null },
					"pm_in_charge": null,
					"ground_contact": null,
				})),
			"{entries:?}"
		);
	})
	.await;
}

// spec: GRP#project-details
// spec: ACCROL#roles
#[tokio::test(flavor = "multi_thread")]
async fn an_all_level_caller_is_refused_and_a_pm_cannot_use_the_groups_own_edit() {
	trust_headers();

	run_with_policy(None, async |mut conn, private, _| {
		seed(&mut conn).await;
		crate::access_support::give(&mut conn, PM, "pm").await;

		// Raised as far as a session goes, so each refusal is the level's.
		let stranger = raised(&private, STRANGER, "danger").await;
		let refused = edit(
			&private,
			STRANGER,
			&stranger,
			UNLED,
			json!({ "project": "Mine now" }),
		)
		.await;
		assert_eq!(refused["status"], 403, "{refused}");
		assert!(
			problem(&refused).ends_with("auth-insufficient-permissions"),
			"{refused}"
		);

		let pm = raised(&private, PM, "danger").await;
		let refused = post_in(
			&private,
			"/api/fleet/groups/update",
			Some(PM),
			Some(&pm),
			json!({ "server_group_id": UNLED, "data": { "name": "Renamed" } }),
		)
		.await;
		assert_eq!(refused["status"], 403, "{refused}");
		assert!(
			problem(&refused).ends_with("auth-insufficient-permissions"),
			"{refused}"
		);

		assert_eq!(
			details_of(&private, UNLED).await["project"],
			Value::Null,
			"nothing was changed"
		);
		assert!(log(&mut conn, ACTION).await.is_empty());
	})
	.await;
}

// spec: ACCGRT#resolving-policy-sources
#[tokio::test(flavor = "multi_thread")]
async fn removing_someone_from_the_pm_list_refuses_their_next_project_details_edit() {
	trust_headers();

	run_with_policy(None, async |mut conn, private, _| {
		seed(&mut conn).await;
		crate::access_support::give(&mut conn, PM, "pm").await;
		let write = raised(&private, PM, "write").await;

		let edited = edit(&private, PM, &write, UNLED, json!({ "project": "First" })).await;
		assert_eq!(edited["status"], 200, "{edited}");

		crate::access_support::take(&mut conn, PM, "pm").await;

		let refused = edit(&private, PM, &write, UNLED, json!({ "project": "Second" })).await;
		assert_eq!(refused["status"], 403, "{refused}");
		assert!(
			problem(&refused).ends_with("auth-insufficient-permissions"),
			"{refused}"
		);
		assert_eq!(details_of(&private, UNLED).await["project"], "First");
	})
	.await;
}

// spec: GRP#project-details
#[tokio::test(flavor = "multi_thread")]
async fn a_pm_in_charge_without_text_either_side_of_an_at_is_refused() {
	commons_tests::server::run(async |mut conn, _, private| {
		seed(&mut conn).await;

		for pm in [
			"pat",
			"@example.com",
			"pat@",
			"@",
			"pat @example.com",
			"p@t@example.com",
			"Pat <pat@example.com>",
		] {
			let response = private
				.post("/api/fleet/groups/update_project_details")
				.json(&json!({
					"server_group_id": UNLED,
					"details": { "project": "Changed", "pm_in_charge": pm },
				}))
				.await;
			assert_eq!(response.status_code().as_u16(), 400, "{pm:?} is refused");
		}
		assert_eq!(
			details_of(&private, UNLED).await,
			json!({
				"project": null,
				"pm_in_charge": null,
				"pm_in_charge_name": null,
				"ground_contact": null,
			}),
			"a refused edit changes nothing"
		);

		private
			.post("/api/fleet/groups/update_project_details")
			.json(&json!({
				"server_group_id": UNLED,
				"details": { "pm_in_charge": " Pat@Example.com " },
			}))
			.await
			.assert_status_ok();
		assert_eq!(
			details_of(&private, UNLED).await["pm_in_charge"],
			"Pat@Example.com"
		);
	})
	.await;
}

// spec: GRP#project-details
#[tokio::test(flavor = "multi_thread")]
async fn the_pm_in_charge_reads_by_display_name_where_known_and_empty_details_read_as_none() {
	commons_tests::server::run(async |mut conn, _, private| {
		seed(&mut conn).await;
		TailscaleUser::upsert(&mut conn, "Pat@Example.com", "Pat Smith", None)
			.await
			.unwrap();

		let saved = private
			.post("/api/fleet/groups/update_project_details")
			.json(&json!({
				"server_group_id": UNLED,
				"details": { "project": "", "pm_in_charge": "pat@EXAMPLE.com", "ground_contact": "   " },
			}))
			.await;
		saved.assert_status_ok();
		let read = details_of(&private, UNLED).await;
		assert_eq!(
			saved.json::<Value>(),
			read,
			"the save answers what a read does"
		);
		assert_eq!(
			read,
			json!({
				"project": null,
				"pm_in_charge": "pat@EXAMPLE.com",
				"pm_in_charge_name": "Pat Smith",
				"ground_contact": null,
			}),
			"known by display name ignoring case, and empty details are none"
		);

		// A login Canopy knows no name for reads as entered.
		assert_eq!(
			details_of(&private, LED_BY_OTHER).await,
			json!({
				"project": null,
				"pm_in_charge": OTHER_PM,
				"pm_in_charge_name": null,
				"ground_contact": null,
			}),
		);
	})
	.await;
}

// spec: GRP#project-details
#[tokio::test(flavor = "multi_thread")]
async fn the_groups_own_edit_does_not_carry_the_project_details() {
	commons_tests::server::run(async |mut conn, _, private| {
		seed(&mut conn).await;

		private
			.post("/api/fleet/groups/update")
			.json(&json!({
				"server_group_id": UNLED,
				"data": { "name": "Renamed", "project": "Smuggled", "pm_in_charge": PM, "ground_contact": "Smuggled" },
			}))
			.await
			.assert_status_ok();
		assert_eq!(
			details_of(&private, UNLED).await,
			json!({
				"project": null,
				"pm_in_charge": null,
				"pm_in_charge_name": null,
				"ground_contact": null,
			}),
		);
	})
	.await;
}

/// The people the form suggests for the PM in charge, read by the debug admin.
async fn pm_candidates(private: &TestServer) -> Vec<Value> {
	let response = private
		.post("/api/fleet/groups/pm_candidates")
		.json(&json!({}))
		.await;
	response.assert_status_ok();
	response.json()
}

// spec: GRP#project-details
#[tokio::test(flavor = "multi_thread")]
async fn the_pm_in_charge_is_suggested_from_the_pms_on_the_list_and_in_the_policy() {
	let policy = json!({
		"groups": {
			"group:pm": ["Amy@Example.com", "nameless@example.com"],
			"group:ops": ["ops@example.com"],
		},
		"grants": [
			{
				"app": { "bes.au/cap/canopy": [{ "pm": true }] },
				"dst": ["tag:server-canopy"],
				"src": ["group:pm"],
			},
			{
				"app": { "bes.au/cap/canopy": [{ "admin": true }] },
				"dst": ["tag:server-canopy"],
				"src": ["group:ops"],
			},
		],
	});
	let directory = TailnetDirectory::for_test_with_policy([], policy).with_users(json!({
		"users": [
			{ "loginName": "pat@example.com", "displayName": "Pat Smith", "status": "active" },
			{
				"loginName": "amy@example.com",
				"displayName": "amy Tailnet",
				"profilePicUrl": "https://pic/amy",
				"status": "idle",
			},
			{ "loginName": "nameless@example.com", "status": "active" },
			{ "loginName": "ops@example.com", "displayName": "Ops Admin", "status": "active" },
			{ "loginName": "dev@example.com", "displayName": "Not A PM", "status": "active" },
		],
	}));
	run_with_directory(Some(directory), async |mut conn, private, directory| {
		crate::access_support::give(&mut conn, "Pat@Example.com", "pm").await;
		// Suggestions are of person principals, which the monitor loop makes for
		// the logins the policy covers.
		commons_servers::access::provision_people(&mut conn, &directory.unwrap())
			.await
			.unwrap();
		crate::access_support::give(&mut conn, "zed@example.com", "pm").await;
		TailscaleUser::upsert(
			&mut conn,
			"Pat@Example.com",
			"Pat (old)",
			Some("https://pic/old"),
		)
		.await
		.unwrap();
		TailscaleUser::upsert(&mut conn, "zed@example.com", "Zed Used Canopy", None)
			.await
			.unwrap();
		TailscaleUser::upsert(&mut conn, "visitor@example.com", "Just Visiting", None)
			.await
			.unwrap();

		assert_eq!(
			json!(pm_candidates(&private).await),
			json!([
				{ "login": "amy@example.com", "name": "amy Tailnet", "profile_pic": "https://pic/amy" },
				{ "login": "nameless@example.com", "name": "nameless@example.com", "profile_pic": null },
				{ "login": "pat@example.com", "name": "Pat Smith", "profile_pic": "https://pic/old" },
				{ "login": "zed@example.com", "name": "Zed Used Canopy", "profile_pic": null },
			]),
			"the PMs of the list and of the policy, each once by login ignoring case, \
			 named by the tailnet with Canopy filling its gaps; no admin, member or \
			 visitor who is not a PM"
		);
	})
	.await;
}

// spec: GRP#project-details
#[tokio::test(flavor = "multi_thread")]
async fn a_pm_grant_to_everyone_suggests_every_tailnet_member() {
	let policy = json!({
		"grants": [{
			"app": { "bes.au/cap/canopy": [{ "pm": true }] },
			"dst": ["tag:server-canopy"],
			"src": ["*"],
		}],
	});
	let directory = TailnetDirectory::for_test_with_policy([], policy).with_users(json!({
		"users": [
			{ "loginName": "pat@example.com", "displayName": "Pat Smith", "status": "active" },
			{ "loginName": "lee@example.com", "displayName": "Lee Jones", "status": "active" },
		],
	}));
	run_with_directory(Some(directory), async |mut conn, private, directory| {
		commons_servers::access::provision_people(&mut conn, &directory.unwrap())
			.await
			.unwrap();
		let logins: Vec<Value> = pm_candidates(&private)
			.await
			.into_iter()
			.map(|candidate| candidate["login"].clone())
			.collect();
		assert_eq!(logins, [json!("lee@example.com"), json!("pat@example.com")]);
	})
	.await;
}

// spec: GRP#project-details
#[tokio::test(flavor = "multi_thread")]
async fn without_a_tailnet_api_the_pm_in_charge_is_suggested_from_the_pm_list() {
	run_with_directory(None, async |mut conn, private, _| {
		crate::access_support::give(&mut conn, "pat@example.com", "pm").await;
		TailscaleUser::upsert(&mut conn, "pat@example.com", "Pat Smith", None)
			.await
			.unwrap();
		TailscaleUser::upsert(&mut conn, "visitor@example.com", "Just Visiting", None)
			.await
			.unwrap();

		assert_eq!(
			json!(pm_candidates(&private).await),
			json!([{ "login": "pat@example.com", "name": "Pat Smith", "profile_pic": null }]),
		);
	})
	.await;
}
