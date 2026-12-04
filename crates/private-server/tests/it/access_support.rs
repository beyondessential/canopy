//! Helpers for tests that act as different logins through the real identity
//! path.
//!
//! With `CANOPY_TRUST_TAILSCALE_HEADERS` set, the access layer authenticates from
//! the `Tailscale-User-*` request headers instead of acting as the fixed debug
//! administrator, so a single stack can act as different logins per request and
//! a login's permissions resolve through the real holdings, grants and tailnet
//! policy.

use std::future::Future;

use axum_client_ip::ClientIpSource;
use commons_servers::{router, tailnet_directory::TailnetDirectory};
use commons_tests::{axum_test::TestServer, db::TestDb};
use database::{
	audit::{self, Entry, Filter},
	diesel_async::{AsyncPgConnection, SimpleAsyncConnection as _},
};
use serde_json::{Value, json};

const TRUST_HEADERS: &str = "CANOPY_TRUST_TAILSCALE_HEADERS";
const SESSION_HEADER: &str = "x-canopy-session";

/// Opt out of the debug identity for this test process.
pub fn trust_headers() {
	// SAFETY: single-threaded test process (nextest), env read only by auth.
	unsafe { std::env::set_var(TRUST_HEADERS, "1") };
}

/// Run a test against a private server reading the given tailnet policy, as if
/// it had been read successfully, or against one with no tailnet API
/// configured where there is none. The directory is handed to the test so it
/// can make a later read fail.
pub async fn run_with_policy<F, Fut>(policy: Option<Value>, test: F)
where
	F: FnOnce(AsyncPgConnection, TestServer, Option<TailnetDirectory>) -> Fut,
	Fut: Future<Output = ()>,
{
	run_with_directory(
		policy.map(|policy| TailnetDirectory::for_test_with_policy([], policy)),
		test,
	)
	.await
}

/// Run a test against a private server reading the given tailnet directory, or
/// against one with no tailnet API configured where there is none.
pub async fn run_with_directory<F, Fut>(directory: Option<TailnetDirectory>, test: F)
where
	F: FnOnce(AsyncPgConnection, TestServer, Option<TailnetDirectory>) -> Fut,
	Fut: Future<Output = ()>,
{
	TestDb::run(async |conn, url| {
		let private = router(
			private_server::routes(private_server::state::AppState {
				tailnet_directory: directory.clone(),
				..private_server::state::AppState::from_db_url(&url)
					.await
					.unwrap()
			})
			.unwrap(),
			ClientIpSource::RightmostForwarded,
		);
		let mut private = TestServer::new(private);
		// An operator's laptop, not a tagged tailnet device.
		private.add_header("Forwarded", "for=192.0.2.60");
		test(conn, private, directory).await
	})
	.await
}

/// The principal and permissions the probe reports for a login, or for no
/// identity at all.
pub async fn principal_of(private: &TestServer, login: Option<&str>) -> Value {
	let mut request = private.post("/api/commons/current_principal");
	if let Some(login) = login {
		request = request
			.add_header("Tailscale-User-Login", login)
			.add_header("Tailscale-User-Name", "Someone");
	}
	let response = request.json(&json!({})).await;
	response.assert_status_ok();
	response.json()
}

/// Whether the permission `"<verb> <noun label>"` is among those a login holds.
pub async fn holds(private: &TestServer, login: &str, permission: &str) -> bool {
	let answer = principal_of(private, Some(login)).await;
	answer["effective"]["roles"]
		.as_array()
		.into_iter()
		.flatten()
		.flat_map(|role| role["permissions"].as_array().into_iter().flatten())
		.any(|held| {
			format!(
				"{} {}",
				held["verb"].as_str().unwrap_or_default(),
				held["noun"].as_str().unwrap_or_default()
			) == permission
		})
}

/// Give a login a role directly, making its person principal as the first
/// request bearing the login would.
pub async fn give(conn: &mut AsyncPgConnection, login: &str, role: &str) {
	conn.batch_execute(&format!(
		"INSERT INTO principals (kind, name) VALUES ('person', '{login}') ON CONFLICT DO NOTHING; \
		 INSERT INTO credentials (principal_id, kind, login) \
		   SELECT id, 'tailnet_login', name FROM principals WHERE name = '{login}' \
		   AND NOT EXISTS (SELECT 1 FROM credentials c WHERE c.principal_id = principals.id); \
		 INSERT INTO holdings (principal_id, role_id, reason) \
		   SELECT p.id, r.id, 'test' FROM principals p, roles r \
		   WHERE p.name = '{login}' AND r.name = '{role}' ON CONFLICT DO NOTHING"
	))
	.await
	.expect("give a role");
}

/// End the direct holding of a role a login has.
pub async fn take(conn: &mut AsyncPgConnection, login: &str, role: &str) {
	conn.batch_execute(&format!(
		"DELETE FROM holdings h USING principals p, roles r \
		 WHERE h.principal_id = p.id AND h.role_id = r.id \
		   AND p.name = '{login}' AND r.name = '{role}'"
	))
	.await
	.expect("end a holding");
}

/// Give a login a role that holds `verb` on `noun`, made for it.
pub async fn give_permission(conn: &mut AsyncPgConnection, login: &str, noun: &str, verb: &str) {
	conn.batch_execute(&format!(
		"INSERT INTO roles (name) VALUES ('test {noun} {verb}') ON CONFLICT DO NOTHING; \
		 INSERT INTO role_permissions (role_id, noun, verb) \
		   SELECT id, '{noun}', '{verb}' FROM roles WHERE name = 'test {noun} {verb}' \
		   ON CONFLICT DO NOTHING"
	))
	.await
	.expect("make a role");
	give(conn, login, &format!("test {noun} {verb}")).await;
}

pub async fn post(private: &TestServer, path: &str, login: Option<&str>, body: Value) -> Value {
	post_in(private, path, login, None, body).await
}

/// Post as a login, in a session where one is given, returning the status and
/// body as one value so a refusal can be checked by both.
pub async fn post_in(
	private: &TestServer,
	path: &str,
	login: Option<&str>,
	session: Option<&str>,
	body: Value,
) -> Value {
	let mut request = private.post(path);
	if let Some(login) = login {
		request = request
			.add_header("Tailscale-User-Login", login)
			.add_header("Tailscale-User-Name", "Someone");
	}
	if let Some(session) = session {
		request = request.add_header(SESSION_HEADER, session);
	}
	let response = request.json(&body).await;
	json!({
		"status": response.status_code().as_u16(),
		"body": response.text().parse::<Value>().unwrap_or(Value::Null),
	})
}

/// A session for the login, raised to the mode.
pub async fn raised(private: &TestServer, login: &str, mode: &str) -> String {
	let raised = post(
		private,
		"/api/safety/raise",
		Some(login),
		json!({ "mode": mode }),
	)
	.await;
	assert_eq!(raised["status"], 200, "{raised}");
	raised["body"]["id"]
		.as_str()
		.expect("session id")
		.to_owned()
}

pub fn problem(response: &Value) -> &str {
	response["body"]["type"].as_str().unwrap_or_default()
}

pub async fn log(conn: &mut AsyncPgConnection, action: &str) -> Vec<Entry> {
	audit::find(
		conn,
		&Filter {
			action: Some(action.to_owned()),
			limit: 100,
			..Default::default()
		},
	)
	.await
	.unwrap()
}
