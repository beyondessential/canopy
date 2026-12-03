//! Principals for tests that authenticate as one.

use database::access::{
	credentials::Credential,
	holdings::Holding,
	principals::{Principal, PrincipalKind},
	roles::Role,
};
use diesel_async::AsyncPgConnection;

/// A fleet query agent with a bearer token, as an administrator would make one.
pub struct QueryAgent {
	pub principal: Principal,
	pub credential: Credential,
	/// The token's secret, which Canopy gives once.
	pub secret: String,
}

/// Make a fleet query agent called `name` holding `everyone` and each of
/// `roles`, and mint it a bearer token.
pub async fn fleet_query_agent(
	conn: &mut AsyncPgConnection,
	name: &str,
	roles: &[&str],
) -> QueryAgent {
	let principal = Principal::create(conn, PrincipalKind::FleetQueryAgent, name)
		.await
		.expect("create the agent");
	for role in std::iter::once(&"everyone").chain(roles) {
		let role = Role::find_by_name(conn, role)
			.await
			.expect("look up the role")
			.unwrap_or_else(|| panic!("no role called {role}"));
		Holding::give(conn, principal.id, role.id, None, None, "test")
			.await
			.expect("give the role");
	}
	let (credential, secret) = Credential::mint_token(conn, &principal, None, "test")
		.await
		.expect("mint the token");
	QueryAgent {
		principal,
		credential,
		secret,
	}
}
