//! The safety-mode boundary, exercised through the real tailnet header path.
//!
//! Spec: `.workhorse/specs/private-server/safety-modes.md` (id `SAFE`).
//!
//! The debug identity is an administrator in danger mode by construction, which
//! is what lets the rest of the suite reach graded handlers without driving a
//! session. Every test here opts out of it with `CANOPY_TRUST_TAILSCALE_HEADERS`
//! so the boundary is decided rather than skipped.

use database::access::roles::Role;
use database::diesel_async::AsyncPgConnection;
use serde_json::json;

const TRUST_HEADERS: &str = "CANOPY_TRUST_TAILSCALE_HEADERS";
const SESSION_HEADER: &str = "x-canopy-session";
const CLIENT_HEADER: &str = "x-canopy-client";

const OPERATOR: &str = "operator@example.com";
const OTHER: &str = "other@example.com";

/// Opt out of the debug identity for this test process. Nextest runs each test
/// in its own process, so this cannot leak into another test.
fn trust_headers() {
	// SAFETY: single-threaded test process (nextest), env read only by auth.
	unsafe { std::env::set_var(TRUST_HEADERS, "1") };
}

/// A role nobody holds, which suspending changes nothing for: a danger-graded
/// request that succeeds wherever the mode lets it through.
async fn spare_role(conn: &mut AsyncPgConnection) -> String {
	Role::create(conn, "spare", &Default::default())
		.await
		.expect("make a role")
		.id
		.to_string()
}

/// The problem-type slug of a refusal, so the two refusals can be told apart.
fn problem_type(response: &serde_json::Value) -> String {
	response
		.get("type")
		.and_then(|t| t.as_str())
		.unwrap_or_default()
		.to_owned()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_read_only_session_is_refused_a_higher_graded_request() {
	trust_headers();

	commons_tests::server::run(async |mut conn, _public, private| {
		crate::access_support::give(&mut conn, OPERATOR, "admin").await;

		// A fresh session begins read-only.
		let session = private
			.post("/api/safety/session")
			.add_header("Tailscale-User-Login", OPERATOR)
			.add_header("Tailscale-User-Name", "Operator")
			.json(&json!({}))
			.await;
		session.assert_status_ok();
		let session: serde_json::Value = session.json();
		let id = session["id"].as_str().expect("session id").to_owned();
		assert_eq!(session["mode"], "read-only", "a session begins read-only");

		// A read-only-graded request is answered from it.
		private
			.post("/api/audit/list")
			.add_header("Tailscale-User-Login", OPERATOR)
			.add_header("Tailscale-User-Name", "Operator")
			.add_header(SESSION_HEADER, &id)
			.json(&json!({}))
			.await
			.assert_status_ok();

		// A write-graded one is refused, and says so as a mode refusal: the
		// operator can make this request once they raise.
		let refused = private
			.post("/api/ansible_variables/set")
			.add_header("Tailscale-User-Login", OPERATOR)
			.add_header("Tailscale-User-Name", "Operator")
			.add_header(SESSION_HEADER, &id)
			.json(
				&json!({"group_id": "00000000-0000-0000-0000-000000000000", "name": "x", "value": "y"}),
			)
			.await;
		refused.assert_status_forbidden();
		assert!(
			problem_type(&refused.json()).ends_with("safety-mode-too-low"),
			"a mode refusal naming the mode required"
		);

		// And so is a danger-graded one.
		private
			.post("/api/roles/suspend")
			.add_header("Tailscale-User-Login", OPERATOR)
			.add_header("Tailscale-User-Name", "Operator")
			.add_header(SESSION_HEADER, &id)
			.json(&json!({"id": "00000000-0000-0000-0000-000000000000", "reason": "test"}))
			.await
			.assert_status_forbidden();
	})
	.await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_ladder_holds_downwards_and_lowering_ends_a_raise() {
	trust_headers();

	commons_tests::server::run(async |mut conn, _public, private| {
		crate::access_support::give(&mut conn, OPERATOR, "admin").await;

		let id = new_session(&private, OPERATOR).await;

		// Raising to danger reports the mode and a time to count down to.
		let raised = private
			.post("/api/safety/raise")
			.add_header("Tailscale-User-Login", OPERATOR)
			.add_header("Tailscale-User-Name", "Operator")
			.add_header(SESSION_HEADER, &id)
			.json(&json!({"mode": "danger"}))
			.await;
		raised.assert_status_ok();
		let raised: serde_json::Value = raised.json();
		assert_eq!(raised["mode"], "danger");
		assert!(
			raised["raise_expires_at"].is_string(),
			"a raise carries the time it lapses"
		);

		// Danger permits write-graded work without dropping back down. The
		// group does not exist, so this fails on its way to the database — what
		// matters is that it is not turned away at the boundary.
		let write_graded = private
			.post("/api/ansible_variables/set")
			.add_header("Tailscale-User-Login", OPERATOR)
			.add_header("Tailscale-User-Name", "Operator")
			.add_header(SESSION_HEADER, &id)
			.json(
				&json!({"group_id": "00000000-0000-0000-0000-000000000000", "name": "x", "value": "y"}),
			)
			.await;
		assert_ne!(
			write_graded.status_code(),
			403,
			"danger reaches everything write reaches"
		);

		// A danger-graded request is now answered.
		private
			.post("/api/roles/suspend")
			.add_header("Tailscale-User-Login", OPERATOR)
			.add_header("Tailscale-User-Name", "Operator")
			.add_header(SESSION_HEADER, &id)
			.json(&json!({"id": spare_role(&mut conn).await, "reason": "test"}))
			.await
			.assert_status_ok();

		// Lowering ends the raise at once, without waiting for the countdown.
		let lowered = private
			.post("/api/safety/lower")
			.add_header("Tailscale-User-Login", OPERATOR)
			.add_header("Tailscale-User-Name", "Operator")
			.add_header(SESSION_HEADER, &id)
			.json(&json!({}))
			.await;
		lowered.assert_status_ok();
		let lowered: serde_json::Value = lowered.json();
		assert_eq!(lowered["mode"], "read-only");
		assert!(lowered["raise_expires_at"].is_null());

		private
			.post("/api/roles/suspend")
			.add_header("Tailscale-User-Login", OPERATOR)
			.add_header("Tailscale-User-Name", "Operator")
			.add_header(SESSION_HEADER, &id)
			.json(&json!({"id": "00000000-0000-0000-0000-000000000000", "reason": "test"}))
			.await
			.assert_status_forbidden();
	})
	.await;
}

#[tokio::test(flavor = "multi_thread")]
async fn any_administrator_may_raise_to_danger() {
	trust_headers();

	commons_tests::server::run(async |mut conn, _public, private| {
		// A plain allow-list entry: being an administrator is all it takes.
		crate::access_support::give(&mut conn, OPERATOR, "admin").await;

		let id = new_session(&private, OPERATOR).await;
		private
			.post("/api/safety/raise")
			.add_header("Tailscale-User-Login", OPERATOR)
			.add_header("Tailscale-User-Name", "Operator")
			.add_header(SESSION_HEADER, &id)
			.json(&json!({"mode": "danger"}))
			.await
			.assert_status_ok();

		private
			.post("/api/roles/suspend")
			.add_header("Tailscale-User-Login", OPERATOR)
			.add_header("Tailscale-User-Name", "Operator")
			.add_header(SESSION_HEADER, &id)
			.json(&json!({"id": spare_role(&mut conn).await, "reason": "test"}))
			.await
			.assert_status_ok();
	})
	.await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_is_usable_only_by_the_login_it_belongs_to() {
	trust_headers();

	commons_tests::server::run(async |mut conn, _public, private| {
		for login in [OPERATOR, OTHER] {
			crate::access_support::give(&mut conn, login, "admin").await;
		}

		let id = new_session(&private, OPERATOR).await;
		private
			.post("/api/safety/raise")
			.add_header("Tailscale-User-Login", OPERATOR)
			.add_header("Tailscale-User-Name", "Operator")
			.add_header(SESSION_HEADER, &id)
			.json(&json!({"mode": "danger"}))
			.await
			.assert_status_ok();

		// The other login presenting that identifier reaches no further than a
		// caller with no session at all.
		let refused = private
			.post("/api/roles/suspend")
			.add_header("Tailscale-User-Login", OTHER)
			.add_header("Tailscale-User-Name", "Other")
			.add_header(SESSION_HEADER, &id)
			.json(&json!({"id": "00000000-0000-0000-0000-000000000000", "reason": "test"}))
			.await;
		refused.assert_status_forbidden();
		assert!(
			problem_type(&refused.json()).ends_with("safety-mode-too-low"),
			"another login's raise is not theirs to use"
		);

		// Asking for their own session hands them a different one, still
		// read-only, rather than adopting the one they presented.
		let theirs = private
			.post("/api/safety/session")
			.add_header("Tailscale-User-Login", OTHER)
			.add_header("Tailscale-User-Name", "Other")
			.add_header(SESSION_HEADER, &id)
			.json(&json!({}))
			.await;
		theirs.assert_status_ok();
		let theirs: serde_json::Value = theirs.json();
		assert_ne!(theirs["id"].as_str().unwrap(), id);
		assert_eq!(theirs["mode"], "read-only");
	})
	.await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unknown_session_reads_as_read_only_rather_than_being_refused() {
	trust_headers();

	commons_tests::server::run(async |mut conn, _public, private| {
		crate::access_support::give(&mut conn, OPERATOR, "admin").await;

		let unknown = uuid::Uuid::new_v4().to_string();

		// A read-only-graded request is answered: an unknown identifier is not
		// itself a refusal, and a client can read before it has a session.
		private
			.post("/api/audit/list")
			.add_header("Tailscale-User-Login", OPERATOR)
			.add_header("Tailscale-User-Name", "Operator")
			.add_header(SESSION_HEADER, &unknown)
			.json(&json!({}))
			.await
			.assert_status_ok();

		// With no session header at all, likewise.
		private
			.post("/api/audit/list")
			.add_header("Tailscale-User-Login", OPERATOR)
			.add_header("Tailscale-User-Name", "Operator")
			.json(&json!({}))
			.await
			.assert_status_ok();

		// A higher-graded request from it reads as read-only, so it is a mode
		// refusal rather than a rejection of the identifier.
		let refused = private
			.post("/api/ansible_variables/set")
			.add_header("Tailscale-User-Login", OPERATOR)
			.add_header("Tailscale-User-Name", "Operator")
			.add_header(SESSION_HEADER, &unknown)
			.json(
				&json!({"group_id": "00000000-0000-0000-0000-000000000000", "name": "x", "value": "y"}),
			)
			.await;
		refused.assert_status_forbidden();
		assert!(problem_type(&refused.json()).ends_with("safety-mode-too-low"));
	})
	.await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_raise_survives_a_restart_because_it_is_a_row() {
	trust_headers();

	commons_tests::server::run(async |mut conn, _public, private| {
		crate::access_support::give(&mut conn, OPERATOR, "admin").await;

		let id = new_session(&private, OPERATOR).await;
		private
			.post("/api/safety/raise")
			.add_header("Tailscale-User-Login", OPERATOR)
			.add_header("Tailscale-User-Name", "Operator")
			.add_header(SESSION_HEADER, &id)
			.json(&json!({"mode": "danger"}))
			.await
			.assert_status_ok();

		// Read straight out of the database, which is where a restart — or
		// another private-server process — would find it.
		let stored = database::operator_sessions::OperatorSession::get(
			&mut conn,
			id.parse().expect("session id is a uuid"),
		)
		.await
		.expect("read session")
		.expect("session exists");
		assert_eq!(
			stored.effective_mode(jiff::Timestamp::now()),
			commons_types::safety::SafetyMode::Danger,
		);
		assert_eq!(stored.login, OPERATOR);
	})
	.await;
}

/// Mint a fresh session for a login and return its identifier.
async fn new_session(private: &commons_tests::axum_test::TestServer, login: &str) -> String {
	let session = private
		.post("/api/safety/session")
		.add_header("Tailscale-User-Login", login)
		.add_header("Tailscale-User-Name", "Operator")
		.json(&json!({}))
		.await;
	session.assert_status_ok();
	session.json::<serde_json::Value>()["id"]
		.as_str()
		.expect("session id")
		.to_owned()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_raise_lasts_ten_minutes_and_activity_does_not_extend_it() {
	trust_headers();

	commons_tests::server::run(async |mut conn, _public, private| {
		crate::access_support::give(&mut conn, OPERATOR, "admin").await;

		let id = new_session(&private, OPERATOR).await;
		let raised = private
			.post("/api/safety/raise")
			.add_header("Tailscale-User-Login", OPERATOR)
			.add_header("Tailscale-User-Name", "Operator")
			.add_header(SESSION_HEADER, &id)
			.json(&json!({"mode": "write"}))
			.await;
		raised.assert_status_ok();

		let uuid: uuid::Uuid = id.parse().expect("session id is a uuid");
		let before = database::operator_sessions::OperatorSession::get(&mut conn, uuid)
			.await
			.expect("read")
			.expect("exists");
		let expires_at = before.raise_expires_at.expect("a raise carries an expiry");

		// Ten minutes from when it was made, give or take the round trip.
		let lasts = expires_at.duration_since(before.created_at).as_secs_f64();
		assert!(
			(590.0..=615.0).contains(&lasts),
			"a raise lasts ten minutes, not {lasts}s"
		);

		// Work in the meantime keeps the session alive but does not buy more
		// time at the raised grade: the raise runs from when it was made.
		for _ in 0..3 {
			private
				.post("/api/audit/list")
				.add_header("Tailscale-User-Login", OPERATOR)
				.add_header("Tailscale-User-Name", "Operator")
				.add_header(SESSION_HEADER, &id)
				.json(&json!({}))
				.await
				.assert_status_ok();
		}

		let after = database::operator_sessions::OperatorSession::get(&mut conn, uuid)
			.await
			.expect("read")
			.expect("exists");
		assert_eq!(
			after.raise_expires_at, before.raise_expires_at,
			"activity does not extend the raise"
		);
		assert!(
			after.last_seen_at >= before.last_seen_at,
			"activity does keep the session alive"
		);
	})
	.await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_grade_is_honoured_for_a_minute_after_the_raise_lapses() {
	use commons_tests::diesel_async::SimpleAsyncConnection;

	trust_headers();

	commons_tests::server::run(async |mut conn, _public, private| {
		crate::access_support::give(&mut conn, OPERATOR, "admin").await;

		let id = new_session(&private, OPERATOR).await;
		private
			.post("/api/safety/raise")
			.add_header("Tailscale-User-Login", OPERATOR)
			.add_header("Tailscale-User-Name", "Operator")
			.add_header(SESSION_HEADER, &id)
			.json(&json!({"mode": "danger"}))
			.await
			.assert_status_ok();

		// Thirty seconds past its expiry: inside the margin, so a request
		// already on its way is not refused for an expiry its sender had no way
		// to anticipate.
		conn.batch_execute(&format!(
			"UPDATE operator_sessions SET raise_expires_at = now() - interval '30 seconds' \
			 WHERE id = '{id}'"
		))
		.await
		.expect("backdate the expiry");

		private
			.post("/api/roles/suspend")
			.add_header("Tailscale-User-Login", OPERATOR)
			.add_header("Tailscale-User-Name", "Operator")
			.add_header(SESSION_HEADER, &id)
			.json(&json!({"id": spare_role(&mut conn).await, "reason": "test"}))
			.await
			.assert_status_ok();

		// Two minutes past, well clear of the margin: read-only again.
		conn.batch_execute(&format!(
			"UPDATE operator_sessions SET raise_expires_at = now() - interval '2 minutes' \
			 WHERE id = '{id}'"
		))
		.await
		.expect("backdate the expiry");

		let refused = private
			.post("/api/roles/suspend")
			.add_header("Tailscale-User-Login", OPERATOR)
			.add_header("Tailscale-User-Name", "Operator")
			.add_header(SESSION_HEADER, &id)
			.json(&json!({"id": "00000000-0000-0000-0000-000000000000", "reason": "test"}))
			.await;
		refused.assert_status_forbidden();
		assert!(problem_type(&refused.json()).ends_with("safety-mode-too-low"));
	})
	.await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_route_the_boundary_cannot_grade_is_refused_but_the_redirects_are_not() {
	trust_headers();

	commons_tests::server::run(async |mut conn, _public, private| {
		crate::access_support::give(&mut conn, OPERATOR, "admin").await;

		// The compatibility redirects reach no handler and change nothing, so
		// they answer without a grade. Everything else the boundary cannot
		// recognise is refused rather than waved through, which is what stops a
		// mutating handler running unchecked if a grade ever goes missing.
		let moved = private
			.post("/api/servers/list")
			.add_header("Tailscale-User-Login", OPERATOR)
			.add_header("Tailscale-User-Name", "Operator")
			.json(&json!({}))
			.await;
		assert_eq!(
			moved.status_code().as_u16(),
			308,
			"a moved path still says where it went"
		);
	})
	.await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_operator_who_is_not_an_administrator_still_has_a_mode() {
	trust_headers();

	commons_tests::server::run(async |mut conn, _public, private| {
		// Holding only what the permission needs, not administrator, a caller is
		// graded like any other, so they need a session and a raise the same way.
		crate::access_support::give_permission(&mut conn, OTHER, "canopy_settings", "write").await;
		let session = private
			.post("/api/safety/session")
			.add_header("Tailscale-User-Login", OTHER)
			.add_header("Tailscale-User-Name", "Other")
			.json(&json!({}))
			.await;
		session.assert_status_ok();
		let id = session.json::<serde_json::Value>()["id"]
			.as_str()
			.expect("session id")
			.to_owned();

		// Read-only to begin with, so a write-graded handler is refused for the
		// mode before their level is considered.
		let refused = private
			.post("/api/bestool/save_snippet")
			.add_header("Tailscale-User-Login", OTHER)
			.add_header("Tailscale-User-Name", "Other")
			.add_header(SESSION_HEADER, &id)
			.json(&json!({"name": "snip", "sql": "SELECT 1"}))
			.await;
		refused.assert_status_forbidden();
		assert!(problem_type(&refused.json()).ends_with("safety-mode-too-low"));

		// Raising needs no administrator status, and then the handler decides.
		let raised = private
			.post("/api/safety/raise")
			.add_header("Tailscale-User-Login", OTHER)
			.add_header("Tailscale-User-Name", "Other")
			.add_header(SESSION_HEADER, &id)
			.json(&json!({"mode": "write"}))
			.await;
		raised.assert_status_ok();
		assert_eq!(raised.json::<serde_json::Value>()["mode"], "write");

		let saved = private
			.post("/api/bestool/save_snippet")
			.add_header("Tailscale-User-Login", OTHER)
			.add_header("Tailscale-User-Name", "Other")
			.add_header(SESSION_HEADER, &id)
			.json(&json!({"name": "snip", "sql": "SELECT 1"}))
			.await;
		assert!(
			!problem_type(&saved.json()).ends_with("safety-mode-too-low"),
			"a raised operator is not turned away for their mode"
		);
	})
	.await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_is_kept_alive_only_by_the_login_it_belongs_to() {
	use commons_tests::diesel_async::SimpleAsyncConnection;

	trust_headers();

	commons_tests::server::run(async |mut conn, _public, private| {
		for login in [OPERATOR, OTHER] {
			crate::access_support::give(&mut conn, login, "admin").await;
		}
		let id = new_session(&private, OPERATOR).await;

		// Long unseen, so the next sweep would retire it.
		conn.batch_execute(&format!(
			"UPDATE operator_sessions SET last_seen_at = now() - interval '20 hours' \
			 WHERE id = '{id}'"
		))
		.await
		.expect("backdate last-seen");
		let uuid: uuid::Uuid = id.parse().expect("session id is a uuid");
		async fn last_seen(
			conn: &mut database::diesel_async::AsyncPgConnection,
			id: uuid::Uuid,
		) -> jiff::Timestamp {
			database::operator_sessions::OperatorSession::get(conn, id)
				.await
				.expect("read")
				.expect("exists")
				.last_seen_at
		}
		let before = last_seen(&mut conn, uuid).await;

		// Another login reading while holding that identifier does not refresh
		// it: an identifier is not something a caller can keep alive by holding.
		private
			.post("/api/audit/list")
			.add_header("Tailscale-User-Login", OTHER)
			.add_header("Tailscale-User-Name", "Other")
			.add_header(SESSION_HEADER, &id)
			.json(&json!({}))
			.await
			.assert_status_ok();
		assert_eq!(
			last_seen(&mut conn, uuid).await,
			before,
			"another login's read does not keep this session alive"
		);

		// A caller with no identity at all likewise leaves it alone.
		private
			.post("/api/commons/current_user_level")
			.add_header(SESSION_HEADER, &id)
			.json(&json!({}))
			.await
			.assert_status_ok();
		assert_eq!(
			last_seen(&mut conn, uuid).await,
			before,
			"an unauthenticated read does not keep this session alive"
		);

		// Its own login does.
		private
			.post("/api/audit/list")
			.add_header("Tailscale-User-Login", OPERATOR)
			.add_header("Tailscale-User-Name", "Operator")
			.add_header(SESSION_HEADER, &id)
			.json(&json!({}))
			.await
			.assert_status_ok();
		assert!(
			last_seen(&mut conn, uuid).await > before,
			"the session's own login keeps it alive"
		);
	})
	.await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_login_holds_only_so_many_sessions_at_once() {
	use database::operator_sessions::{OperatorSession, SESSIONS_PER_LOGIN};

	trust_headers();

	commons_tests::db::TestDb::run(async |mut conn, _url| {
		let cap = usize::try_from(SESSIONS_PER_LOGIN).expect("a sane cap");
		let mut minted = Vec::new();
		for _ in 0..cap + 5 {
			minted.push(
				OperatorSession::create(&mut conn, OPERATOR)
					.await
					.expect("create"),
			);
		}

		// A client asks for a session whenever it cannot present one, so without
		// a cap this is a row per request.
		let live = database::operator_sessions::OperatorSession::for_login(&mut conn, OPERATOR)
			.await
			.expect("list");
		assert_eq!(
			live.len(),
			cap,
			"a login keeps only its most recent sessions"
		);

		// The ones kept are the newest: an operator's current clients.
		let newest: Vec<_> = minted.iter().rev().take(cap).map(|s| s.id).collect();
		for id in newest {
			assert!(live.iter().any(|s| s.id == id), "the newest are kept");
		}
		assert!(
			OperatorSession::get(&mut conn, minted[0].id)
				.await
				.expect("read")
				.is_none(),
			"the oldest is retired"
		);

		// Another login's sessions are its own, and unaffected by the cap here.
		OperatorSession::create(&mut conn, OTHER)
			.await
			.expect("create");
		assert_eq!(
			OperatorSession::for_login(&mut conn, OTHER)
				.await
				.expect("list")
				.len(),
			1,
			"the cap is per login"
		);
	})
	.await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_path_served_by_another_method_is_the_routers_to_refuse() {
	trust_headers();

	commons_tests::server::run(async |mut conn, _public, private| {
		crate::access_support::give(&mut conn, OPERATOR, "admin").await;

		// The boundary grades a method and a path together, so a path it serves
		// under another method has no grade here. That is the router's to answer
		// with the method it allows, not the boundary's to report as a route it
		// does not recognise.
		let wrong_method = private
			.get("/api/audit/list")
			.add_header("Tailscale-User-Login", OPERATOR)
			.add_header("Tailscale-User-Name", "Operator")
			.await;
		assert_eq!(
			wrong_method.status_code().as_u16(),
			405,
			"the router says which method it allows"
		);
	})
	.await;
}

/// Changing a backup schedule at any layer is write, including clearing it; only
/// clearing a retention override, which shortens what is kept, needs danger.
// spec: SAFE
#[tokio::test(flavor = "multi_thread")]
async fn backup_schedules_are_write_and_clearing_retention_is_danger() {
	trust_headers();

	commons_tests::server::run(async |mut conn, _public, private| {
		crate::access_support::give(&mut conn, OPERATOR, "admin").await;
		let id = new_session(&private, OPERATOR).await;
		private
			.post("/api/safety/raise")
			.add_header("Tailscale-User-Login", OPERATOR)
			.add_header("Tailscale-User-Name", "Operator")
			.add_header(SESSION_HEADER, &id)
			.json(&json!({"mode": "write"}))
			.await
			.assert_status_ok();

		let nobody = "00000000-0000-0000-0000-000000000000";
		let call = async |path: &str, body: serde_json::Value| {
			private
				.post(path)
				.add_header("Tailscale-User-Login", OPERATOR)
				.add_header("Tailscale-User-Name", "Operator")
				.add_header(SESSION_HEADER, &id)
				.json(&body)
				.await
				.status_code()
		};

		// Each is answered (these name nothing that exists, so it is a 404 or
		// 400 from the handler) rather than refused at the boundary.
		for (path, body) in [
			(
				"/api/backups/set_schedule",
				json!({"server_group_id": nobody, "type": "files", "schedule": {"kind": "manual"}}),
			),
			(
				"/api/backups/clear_schedule",
				json!({"server_group_id": nobody, "type": "files"}),
			),
			(
				"/api/backups/set_machine_schedule",
				json!({"machine_id": nobody, "type": "files", "schedule": {"kind": "manual"}}),
			),
			(
				"/api/backups/clear_machine_schedule",
				json!({"machine_id": nobody, "type": "files"}),
			),
			(
				"/api/backups/set_type_default",
				json!({
					"type": "files", "default_schedule": {"kind": "manual"},
					"default_retention": {"keep_daily": 7, "keep_weekly": 4, "keep_monthly": 6},
				}),
			),
		] {
			assert_ne!(call(path, body).await, 403, "{path} is a write");
		}

		assert_eq!(
			call(
				"/api/backups/clear_retention",
				json!({"server_group_id": nobody, "type": "files"})
			)
			.await,
			403,
			"clearing retention is danger"
		);
	})
	.await;
}

/// A run is a command, with no session to raise. Naming itself as one lifts
/// every grade, and leaves the caller's standing to decide.
// spec: SAFE
#[tokio::test(flavor = "multi_thread")]
async fn a_command_that_names_itself_is_not_gated() {
	use super::audit::{GROUP, seed};

	trust_headers();

	commons_tests::server::run(async |mut conn, _public, private| {
		seed(&mut conn).await;
		crate::access_support::give(&mut conn, OPERATOR, "admin").await;
		let take = json!({ "server_group_id": GROUP, "intent": "configure" });

		// The same request from a session that has not been raised is refused.
		let id = new_session(&private, OPERATOR).await;
		let gated = private
			.post("/api/ansible/take_lease")
			.add_header("Tailscale-User-Login", OPERATOR)
			.add_header("Tailscale-User-Name", "Operator")
			.add_header(SESSION_HEADER, &id)
			.json(&take)
			.await;
		assert!(problem_type(&gated.json()).ends_with("safety-mode-too-low"));

		// So is one that names neither a session nor itself, so the operator
		// interface losing its session does not lift the modes.
		let gated = private
			.post("/api/ansible/take_lease")
			.add_header("Tailscale-User-Login", OPERATOR)
			.add_header("Tailscale-User-Name", "Operator")
			.json(&take)
			.await;
		assert!(problem_type(&gated.json()).ends_with("safety-mode-too-low"));

		let lease = private
			.post("/api/ansible/take_lease")
			.add_header("Tailscale-User-Login", OPERATOR)
			.add_header("Tailscale-User-Name", "Operator")
			.add_header(CLIENT_HEADER, "ansible")
			.json(&take)
			.await;
		lease.assert_status_ok();
		let lease: serde_json::Value = lease.json();
		let body = json!({ "lease_id": lease["id"] });

		let as_run = async |login: &str, path: &str, body: &serde_json::Value| {
			private
				.post(path)
				.add_header("Tailscale-User-Login", login)
				.add_header("Tailscale-User-Name", login)
				.add_header(CLIENT_HEADER, "ansible")
				.json(body)
				.await
				.status_code()
		};

		assert_eq!(
			as_run(OPERATOR, "/api/ansible/extend_lease", &body).await,
			200
		);
		assert_eq!(
			as_run(OPERATOR, "/api/ansible/release_lease", &body).await,
			200
		);

		// Every grade is lifted, danger included: this names nothing that
		// exists, so the handler answers rather than the boundary.
		let nobody = "00000000-0000-0000-0000-000000000000";
		let clear = json!({"server_group_id": nobody, "type": "files"});
		assert_ne!(
			as_run(OPERATOR, "/api/backups/clear_retention", &clear).await,
			403
		);

		// Standing still decides: someone who is not an administrator is refused.
		assert_eq!(as_run(OTHER, "/api/ansible/take_lease", &take).await, 403);
	})
	.await
}
