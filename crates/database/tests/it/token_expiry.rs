//! The rotation alert for fleet query bearer tokens: it covers a token inside
//! the lead of its expiry, already-lapsed ones included, and not a revoked one.
//!
//! spec: MCP#access-tokens

use database::access::{
	credentials::Credential,
	principals::{Principal, PrincipalKind},
	token_expiry::{expiring_soon, sweep_token_expiry},
};
use diesel_async::SimpleAsyncConnection as _;

#[tokio::test(flavor = "multi_thread")]
async fn a_token_inside_the_lead_alerts_until_it_is_revoked() {
	commons_tests::db::TestDb::run(async |mut conn, _url| {
		let agent = Principal::create(&mut conn, PrincipalKind::FleetQueryAgent, "claude")
			.await
			.expect("agent");
		let (fresh, _) = Credential::mint_token(&mut conn, &agent, Some("fresh"), "admin")
			.await
			.expect("mint");
		assert!(expiring_soon(&mut conn).await.expect("sweep").is_empty());
		assert_eq!(sweep_token_expiry(&mut conn).await.expect("sweep"), 0);

		let (old, _) = Credential::mint_token(&mut conn, &agent, Some("old"), "admin")
			.await
			.expect("mint");
		conn.batch_execute(&format!(
			"UPDATE credentials SET expires_at = now() + interval '3 days' WHERE id = '{}'",
			old.id
		))
		.await
		.expect("age the token");

		let expiring = expiring_soon(&mut conn).await.expect("expiring");
		assert_eq!(expiring.len(), 1);
		assert_eq!(expiring[0].principal, "claude");
		assert_eq!(expiring[0].name.as_deref(), Some("old"));
		assert_eq!(sweep_token_expiry(&mut conn).await.expect("raise"), 1);

		conn.batch_execute(&format!(
			"UPDATE credentials SET expires_at = now() - interval '1 day' WHERE id = '{}'",
			old.id
		))
		.await
		.expect("lapse the token");
		assert_eq!(
			expiring_soon(&mut conn).await.expect("expiring").len(),
			1,
			"a lapsed token keeps alerting"
		);

		Credential::revoke(&mut conn, old.id, "admin")
			.await
			.expect("revoke");
		assert!(expiring_soon(&mut conn).await.expect("expiring").is_empty());
		assert_eq!(sweep_token_expiry(&mut conn).await.expect("recover"), 1);
		let _ = fresh;
	})
	.await
}
