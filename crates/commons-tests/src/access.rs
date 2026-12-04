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
	let roles: Vec<&str> = std::iter::once("everyone")
		.chain(roles.iter().copied())
		.collect();
	fleet_query_agent_holding(conn, name, &roles).await
}

/// Make a fleet query agent called `name` holding exactly `roles`, and mint it
/// a bearer token. For a test of an agent an administrator scoped narrowly,
/// where [`fleet_query_agent`]'s `everyone` would hide what is being tested.
pub async fn fleet_query_agent_holding(
	conn: &mut AsyncPgConnection,
	name: &str,
	roles: &[&str],
) -> QueryAgent {
	let principal = Principal::create(conn, PrincipalKind::FleetQueryAgent, name)
		.await
		.expect("create the agent");
	for role in roles {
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

/// Make a device with one active enrolled key, named `key_name`. `role` is as for
/// [`crate::server::insert_device`]: `"machine"` for a machine principal, or the
/// name of the role a service principal holds.
pub async fn device_with_key(
	conn: &mut AsyncPgConnection,
	key: Vec<u8>,
	role: &str,
	key_name: Option<String>,
) -> database::Device {
	let id = crate::server::insert_device(conn, role).await;
	let principal = Principal::get(conn, id).await.expect("the device");
	database::devices::DeviceKey::create(conn, principal.id, key, key_name, "test")
		.await
		.expect("add the device's key");
	database::Device::get_with_info(conn, id)
		.await
		.expect("read the device back")
		.device
}
