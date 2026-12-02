//! A GitHub Actions run authenticates as the principal whose GitHub Actions claim
//! credential names its repository, workflow file and environment.
//!
//! Spec: `ACC#github-actions-claim`.

use axum_client_ip::ClientIpSource;
use base64::{
	Engine,
	engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use commons_servers::{access::GithubVerifier, router};
use commons_tests::{axum_test::TestServer, db::TestDb};
use diesel_async::SimpleAsyncConnection as _;
use oidc::github::{ISSUER, Keys};
use ring::{
	rand::SystemRandom,
	rsa::KeyPair,
	signature::{KeyPair as _, RSA_PKCS1_SHA256},
};
use serde_json::{Value, json};

/// A throwaway key, only for these tests.
const KEY: &str = "MIIEvAIBADANBgkqhkiG9w0BAQEFAASCBKYwggSiAgEAAoIBAQCmDiUvdKKqU3V7E2vsJ9FZWO4E5cIJpSedkHjQC2853vgTCqztKeML8KtgBrvj3qyQSjSlTOpt+Of8lNqztctr+HdAdDYnvaiAfQn0+MQEmN3k+eTbxIDECH2XwndHfLZsKM+veh6+w3N2FIKSgeYcPL9QMiw7U7x5+pxnr5za/e1v5o3AIa8YRGAfo/6/nZT79ZsZ5KXJOL7H0m75xt3rR61HArgNHkdXhcmucgkQq9b5zhWoWkcszlgV5gr2gN6O1EKxV01DBgHBR4rWbZSt9kOA0ApBsCN7leuUnyRQ2I/N7KoapNI4I7GoWKSKtE8xY2uRcsaixX6gw1evqKnvAgMBAAECggEAOMlllhEA/9aCupAtvBjx0uhCnZIlBT9hiNS7PAptAxFpLLnd4U0NxCuNr80dvBOOV9nIny7qjKkuTIZrNEHbSxUxUu1rB7QoR6h7GzdncVsFpyR+S1mr31439Qof2Gahy+M5Av10PjCA78Sb0pZxpv5vPnGqBq/gKKa3jg3USl82csUoOwyTa5ypCvtXjk7zj47c4rvONThLeU7Ktj7pUcFusvp2OANCjzbzjy7wAdbdBri4FfPVBpoHj0J1JLDvTS4cXykdXrINWTDclXB+N9bCfJlyf+db+UTbDEZM07V6iq6PYp9A2pM0ASijwt4fZfWcKau2qgjC0sRUijYngQKBgQDkFEpo+GMFMSX385WlmQoVlvxj+BQfdiVJZU6BafrhcwFg8jReh7Wbirv6kpJV/k/ff6XrYe12rknjtcg6Vr5AwwZr2hT0kLNJ0sfZTvUxWygzMnCUn+FVo8TMD/XgeyJ2zbP3IERqB9SAbmbP1/r4m4w9pcFeT8xsWMsyKBocsQKBgQC6Yho2mM/n/jylZojb/Ml7TKOKueh0lczcH3ZnUC2VqP6DqC071xXaDjLo2oJF6O52EMa47xEsHsMpeaJPj2Eo/SIHHtaO4wj5gVITJFtVSvsWWDJrbYR32P7PLr+7Vh55IWEzz06AqFX4ebhjZJ5a+Hkr08DBZjcEWeOve9RYnwKBgEVJWLV8x2/7V0J00AAndqXKYU/pPAu2s2sRiIDN9jXo3wFZcslIxsXCpopfXm8bO550w6226RGFrtKrFXGLim5YEKpQ7M7C6oRBsQ516wycWaD78LFlxGlkv9MSAiq4nWaj5MjtF3tyd36wizEWtpoxfq/3m7+P1FURwGCzSANxAoGAPvksgCvreygEV6IoNaPYc4d2bkXYC6QdfnZG7CtD66AYtmUZO3G1mWJYwyIpB/Pmtg9/BTcJJ04RhK7rL1RzcITufVdnCQoemyadk4giL9RQt8D+8BsludSga2IRN/ul+ilUDUxK6t91hKmjqjlx46y2TB+UrgOaLSct7bm6CmMCgYBDvR/eFy+VOj40Ubgn4yxRqdhrVc/DEBOsKJA/iz01lQHB2IEw8QWmIHQd5nuXqHL2vTVjpiZZelHeIV8do1GBuXiMpHTyqHm++wYAHQJfQ0GaQX4GdKWaJcpi2QxoqMQZrBeXPaTzXUDMf6xepwO+oSrd06qrHM+kn1fTlhxQ2A==";
const AUDIENCE: &str = "https://canopy.example";

fn key() -> KeyPair {
	KeyPair::from_pkcs8(&STANDARD.decode(KEY).unwrap()).unwrap()
}

/// The two integers of a DER `RSAPublicKey`, without their leading zero byte.
fn integers(der: &[u8]) -> (Vec<u8>, Vec<u8>) {
	fn length(der: &[u8]) -> (usize, &[u8]) {
		match der[0] {
			short if short < 0x80 => (short as usize, &der[1..]),
			long => {
				let n = (long & 0x7f) as usize;
				let len = der[1..=n].iter().fold(0, |acc, b| acc << 8 | *b as usize);
				(len, &der[1 + n..])
			}
		}
	}
	let (_, body) = length(&der[1..]);
	let (n_len, rest) = length(&body[1..]);
	let (n, rest) = rest.split_at(n_len);
	let (e_len, rest) = length(&rest[1..]);
	let strip = |bytes: &[u8]| bytes.iter().skip_while(|b| **b == 0).copied().collect();
	(strip(n), strip(&rest[..e_len]))
}

fn published() -> Keys {
	let (n, e) = integers(key().public().as_ref());
	let b64 = |bytes| URL_SAFE_NO_PAD.encode(bytes);
	Keys::parse(
		json!({ "keys": [{ "kty": "RSA", "kid": "k1", "n": b64(n), "e": b64(e) }] })
			.to_string()
			.as_bytes(),
	)
	.unwrap()
}

fn token(environment: Option<&str>) -> String {
	let signed = format!(
		"{}.{}",
		URL_SAFE_NO_PAD.encode(json!({ "alg": "RS256", "kid": "k1" }).to_string()),
		URL_SAFE_NO_PAD.encode(
			json!({
				"iss": ISSUER,
				"aud": AUDIENCE,
				"exp": jiff::Timestamp::now().as_second() + 300,
				"repository": "example/infra",
				"workflow_ref": "example/infra/.github/workflows/release.yml@refs/heads/main",
				"environment": environment,
			})
			.to_string()
		)
	);
	let mut signature = vec![0; key().public().modulus_len()];
	key()
		.sign(
			&RSA_PKCS1_SHA256,
			&SystemRandom::new(),
			signed.as_bytes(),
			&mut signature,
		)
		.unwrap();
	format!("{signed}.{}", URL_SAFE_NO_PAD.encode(signature))
}

fn server(url: &str) -> TestServer {
	let db = database::init_to(url);
	let state = public_server::state::AppState {
		client_cert_header: commons_servers::device_auth::mtls::ClientCertHeader::Xfcc,
		db: db.clone(),
		db_read: db,
		tera: public_server::state::AppState::init_tera().unwrap(),
		server_versions_secret: None,
		tailnet_directory: None,
		github_actions: Some(GithubVerifier::for_test(AUDIENCE, published())),
		rate_limiter: Default::default(),
		sts: None,
		kube: None,
		artifacts: None,
		dns_zones: Vec::new(),
		identity: None,
	};
	let app = router(
		public_server::audited(public_server::routes(), &state)
			.0
			.with_state(state),
		ClientIpSource::RightmostForwarded,
	);
	let mut server = TestServer::new(app);
	server.add_header("Forwarded", "for=192.0.2.60");
	server
}

async fn publish(server: &TestServer, token: &str) -> (u16, Value) {
	let response = server
		.post("/versions/1.0.1")
		.add_header("authorization", format!("Bearer {token}"))
		.json(&json!({ "changelog": "x" }))
		.await;
	(
		response.status_code().as_u16(),
		response.text().parse().unwrap_or(Value::Null),
	)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_is_the_principal_naming_its_workflow_and_only_where_the_claims_all_match() {
	TestDb::run(async |mut conn, url| {
		conn.batch_execute(
			"INSERT INTO principals (id, kind, name) \
			 VALUES ('11111111-1111-1111-1111-111111111111', 'ci_workflow', 'release-workflow'); \
			 INSERT INTO credentials (principal_id, kind, repository, workflow_file, environment) \
			 VALUES ('11111111-1111-1111-1111-111111111111', 'github_actions', \
			         'example/infra', '.github/workflows/release.yml', 'production'); \
			 INSERT INTO holdings (principal_id, role_id) \
			 SELECT '11111111-1111-1111-1111-111111111111', id FROM roles WHERE name = 'releaser'",
		)
		.await
		.unwrap();
		let server = server(&url);

		let (status, body) = publish(&server, &token(Some("production"))).await;
		assert!(
			status != 401 && status != 403,
			"the run is admitted: {status} {body}"
		);

		let (status, body) = publish(&server, &token(Some("staging"))).await;
		assert_eq!(status, 401, "{body}");
		assert_eq!(body["type"], "/errors/auth-github-token-refused");

		let (status, _) = publish(&server, &token(None)).await;
		assert_eq!(
			status, 401,
			"a credential naming an environment is not met by a run in none"
		);

		let (status, body) = publish(&server, "not.a.token").await;
		assert_eq!(status, 401, "{body}");

		// Revoked, the credential matches nothing.
		conn.batch_execute(
			"UPDATE credentials SET revoked_at = now() WHERE kind = 'github_actions'",
		)
		.await
		.unwrap();
		let (status, body) = publish(&server, &token(Some("production"))).await;
		assert_eq!(status, 401, "{body}");
	})
	.await;
}
