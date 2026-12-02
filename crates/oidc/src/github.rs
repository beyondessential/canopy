//! Verifying the identity token a GitHub Actions run presents.
//!
//! Spec: `ACC#github-actions-claim`.
//!
//! A run asks GitHub for a token naming the repository, workflow file and
//! deployment environment it runs in, signed with a key GitHub publishes. This
//! checks one against those keys and names what it claims; matching the claims
//! to a credential is the caller's.

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use jiff::Timestamp;
use ring::signature::{RSA_PKCS1_2048_8192_SHA256, RsaPublicKeyComponents};
use serde::Deserialize;

/// The issuer GitHub Actions tokens name.
pub const ISSUER: &str = "https://token.actions.githubusercontent.com";

/// Where GitHub publishes the keys its tokens are signed with.
pub const JWKS_URL: &str = "https://token.actions.githubusercontent.com/.well-known/jwks";

/// What is wrong with a presented token.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
	#[error("not a JSON web token")]
	Malformed,
	#[error("signed with an algorithm other than RS256")]
	Algorithm,
	#[error("signed by a key GitHub does not publish")]
	UnknownKey,
	#[error("the signature does not verify")]
	Signature,
	#[error("issued by someone other than GitHub Actions")]
	Issuer,
	#[error("issued for another audience")]
	Audience,
	#[error("expired")]
	Expired,
	#[error("not yet valid")]
	NotYetValid,
	#[error("carries no {0} claim")]
	MissingClaim(&'static str),
}

/// The keys GitHub publishes, as its JWKS document carries them.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Keys {
	keys: Vec<Key>,
}

#[derive(Debug, Clone, Deserialize)]
struct Key {
	kid: Option<String>,
	kty: String,
	n: Option<String>,
	e: Option<String>,
}

impl Keys {
	/// Read a JWKS document.
	pub fn parse(document: &[u8]) -> Result<Self, serde_json::Error> {
		serde_json::from_slice(document)
	}

	/// Whether a key named `kid` is published.
	pub fn has(&self, kid: &str) -> bool {
		self.keys.iter().any(|key| key.kid.as_deref() == Some(kid))
	}

	fn find(&self, kid: &str) -> Option<RsaPublicKeyComponents<Vec<u8>>> {
		let key = self
			.keys
			.iter()
			.find(|key| key.kid.as_deref() == Some(kid) && key.kty == "RSA")?;
		Some(RsaPublicKeyComponents {
			n: URL_SAFE_NO_PAD.decode(key.n.as_deref()?).ok()?,
			e: URL_SAFE_NO_PAD.decode(key.e.as_deref()?).ok()?,
		})
	}
}

/// What a verified token claims about the run that holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Claims {
	/// The repository, as `owner/name`.
	pub repository: String,
	/// The path of the workflow file in the repository, such as
	/// `.github/workflows/release.yml`.
	pub workflow_file: String,
	/// The deployment environment the job runs in, if it names one.
	pub environment: Option<String>,
}

#[derive(Deserialize)]
struct Header {
	alg: String,
	kid: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Audience {
	One(String),
	Many(Vec<String>),
}

#[derive(Deserialize)]
struct Payload {
	iss: Option<String>,
	aud: Option<Audience>,
	exp: Option<i64>,
	nbf: Option<i64>,
	repository: Option<String>,
	workflow_ref: Option<String>,
	environment: Option<String>,
}

/// The `kid` a token is signed by, so the caller can refetch the keys when it is
/// one it has not seen. `None` for a token that is not a JWT.
pub fn key_id(token: &str) -> Option<String> {
	let header = token.split('.').next()?;
	let header: Header = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(header).ok()?).ok()?;
	header.kid
}

/// Verify `token` against `keys`, for `audience`, at `now`.
///
/// Checks the signature, that GitHub Actions issued it, that it is for
/// `audience`, and that it has not expired, then reads the repository and the
/// workflow file's path from `workflow_ref`, and the environment where the token
/// names one. Nothing the token says is believed until its signature verifies.
// spec: ACC#github-actions-claim
pub fn verify(token: &str, keys: &Keys, audience: &str, now: Timestamp) -> Result<Claims, Refusal> {
	let mut parts = token.split('.');
	let (Some(header), Some(payload), Some(signature), None) =
		(parts.next(), parts.next(), parts.next(), parts.next())
	else {
		return Err(Refusal::Malformed);
	};
	let decode = |part: &str| URL_SAFE_NO_PAD.decode(part).map_err(|_| Refusal::Malformed);

	let head: Header = serde_json::from_slice(&decode(header)?).map_err(|_| Refusal::Malformed)?;
	if head.alg != "RS256" {
		return Err(Refusal::Algorithm);
	}
	let key = head
		.kid
		.as_deref()
		.and_then(|kid| keys.find(kid))
		.ok_or(Refusal::UnknownKey)?;
	let signed = &token[..header.len() + 1 + payload.len()];
	key.verify(
		&RSA_PKCS1_2048_8192_SHA256,
		signed.as_bytes(),
		&decode(signature)?,
	)
	.map_err(|_| Refusal::Signature)?;

	let claims: Payload =
		serde_json::from_slice(&decode(payload)?).map_err(|_| Refusal::Malformed)?;
	if claims.iss.as_deref() != Some(ISSUER) {
		return Err(Refusal::Issuer);
	}
	let for_audience = match &claims.aud {
		Some(Audience::One(one)) => one == audience,
		Some(Audience::Many(many)) => many.iter().any(|one| one == audience),
		None => false,
	};
	if !for_audience {
		return Err(Refusal::Audience);
	}
	let now = now.as_second();
	if claims.exp.ok_or(Refusal::MissingClaim("exp"))? <= now {
		return Err(Refusal::Expired);
	}
	if claims.nbf.is_some_and(|nbf| nbf > now) {
		return Err(Refusal::NotYetValid);
	}

	let repository = claims
		.repository
		.ok_or(Refusal::MissingClaim("repository"))?;
	let workflow_ref = claims
		.workflow_ref
		.ok_or(Refusal::MissingClaim("workflow_ref"))?;
	let workflow_file = workflow_ref
		.split_once('@')
		.map_or(workflow_ref.as_str(), |(path, _)| path)
		.strip_prefix(&format!("{repository}/"))
		.ok_or(Refusal::MissingClaim("workflow_ref"))?
		.to_string();

	Ok(Claims {
		repository,
		workflow_file,
		environment: claims
			.environment
			.filter(|environment| !environment.is_empty()),
	})
}

#[cfg(test)]
mod tests {
	use ring::{rand::SystemRandom, rsa::KeyPair, signature::RSA_PKCS1_SHA256};
	use serde_json::{Value, json};

	use super::*;

	/// A throwaway key, only for these tests.
	const KEY: &str = "MIIEvAIBADANBgkqhkiG9w0BAQEFAASCBKYwggSiAgEAAoIBAQCmDiUvdKKqU3V7E2vsJ9FZWO4E5cIJpSedkHjQC2853vgTCqztKeML8KtgBrvj3qyQSjSlTOpt+Of8lNqztctr+HdAdDYnvaiAfQn0+MQEmN3k+eTbxIDECH2XwndHfLZsKM+veh6+w3N2FIKSgeYcPL9QMiw7U7x5+pxnr5za/e1v5o3AIa8YRGAfo/6/nZT79ZsZ5KXJOL7H0m75xt3rR61HArgNHkdXhcmucgkQq9b5zhWoWkcszlgV5gr2gN6O1EKxV01DBgHBR4rWbZSt9kOA0ApBsCN7leuUnyRQ2I/N7KoapNI4I7GoWKSKtE8xY2uRcsaixX6gw1evqKnvAgMBAAECggEAOMlllhEA/9aCupAtvBjx0uhCnZIlBT9hiNS7PAptAxFpLLnd4U0NxCuNr80dvBOOV9nIny7qjKkuTIZrNEHbSxUxUu1rB7QoR6h7GzdncVsFpyR+S1mr31439Qof2Gahy+M5Av10PjCA78Sb0pZxpv5vPnGqBq/gKKa3jg3USl82csUoOwyTa5ypCvtXjk7zj47c4rvONThLeU7Ktj7pUcFusvp2OANCjzbzjy7wAdbdBri4FfPVBpoHj0J1JLDvTS4cXykdXrINWTDclXB+N9bCfJlyf+db+UTbDEZM07V6iq6PYp9A2pM0ASijwt4fZfWcKau2qgjC0sRUijYngQKBgQDkFEpo+GMFMSX385WlmQoVlvxj+BQfdiVJZU6BafrhcwFg8jReh7Wbirv6kpJV/k/ff6XrYe12rknjtcg6Vr5AwwZr2hT0kLNJ0sfZTvUxWygzMnCUn+FVo8TMD/XgeyJ2zbP3IERqB9SAbmbP1/r4m4w9pcFeT8xsWMsyKBocsQKBgQC6Yho2mM/n/jylZojb/Ml7TKOKueh0lczcH3ZnUC2VqP6DqC071xXaDjLo2oJF6O52EMa47xEsHsMpeaJPj2Eo/SIHHtaO4wj5gVITJFtVSvsWWDJrbYR32P7PLr+7Vh55IWEzz06AqFX4ebhjZJ5a+Hkr08DBZjcEWeOve9RYnwKBgEVJWLV8x2/7V0J00AAndqXKYU/pPAu2s2sRiIDN9jXo3wFZcslIxsXCpopfXm8bO550w6226RGFrtKrFXGLim5YEKpQ7M7C6oRBsQ516wycWaD78LFlxGlkv9MSAiq4nWaj5MjtF3tyd36wizEWtpoxfq/3m7+P1FURwGCzSANxAoGAPvksgCvreygEV6IoNaPYc4d2bkXYC6QdfnZG7CtD66AYtmUZO3G1mWJYwyIpB/Pmtg9/BTcJJ04RhK7rL1RzcITufVdnCQoemyadk4giL9RQt8D+8BsludSga2IRN/ul+ilUDUxK6t91hKmjqjlx46y2TB+UrgOaLSct7bm6CmMCgYBDvR/eFy+VOj40Ubgn4yxRqdhrVc/DEBOsKJA/iz01lQHB2IEw8QWmIHQd5nuXqHL2vTVjpiZZelHeIV8do1GBuXiMpHTyqHm++wYAHQJfQ0GaQX4GdKWaJcpi2QxoqMQZrBeXPaTzXUDMf6xepwO+oSrd06qrHM+kn1fTlhxQ2A==";

	const AUDIENCE: &str = "https://canopy.example";

	fn key() -> KeyPair {
		KeyPair::from_pkcs8(
			&base64::engine::general_purpose::STANDARD
				.decode(KEY)
				.unwrap(),
		)
		.unwrap()
	}

	/// The two integers of a DER `RSAPublicKey`, modulus then exponent, without
	/// their leading zero byte.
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

	fn published(kid: &str) -> Keys {
		let (n, e) = integers(key().public().as_ref());
		let b64 = |bytes| URL_SAFE_NO_PAD.encode(bytes);
		Keys::parse(
			json!({ "keys": [{
				"kty": "RSA", "kid": kid, "alg": "RS256", "use": "sig",
				"n": b64(n), "e": b64(e),
			}] })
			.to_string()
			.as_bytes(),
		)
		.unwrap()
	}

	fn token(header: Value, claims: Value) -> String {
		let signed = format!(
			"{}.{}",
			URL_SAFE_NO_PAD.encode(header.to_string()),
			URL_SAFE_NO_PAD.encode(claims.to_string())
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

	fn claims() -> Value {
		json!({
			"iss": ISSUER,
			"aud": AUDIENCE,
			"exp": Timestamp::now().as_second() + 300,
			"repository": "example/infra",
			"workflow_ref": "example/infra/.github/workflows/release.yml@refs/heads/main",
			"environment": "production",
		})
	}

	fn header() -> Value {
		json!({ "alg": "RS256", "typ": "JWT", "kid": "k1" })
	}

	fn check(claims: Value) -> Result<Claims, Refusal> {
		verify(
			&token(header(), claims),
			&published("k1"),
			AUDIENCE,
			Timestamp::now(),
		)
	}

	// spec: ACC#github-actions-claim
	#[test]
	fn a_token_github_signed_for_this_audience_names_its_repository_workflow_and_environment() {
		assert_eq!(
			check(claims()),
			Ok(Claims {
				repository: "example/infra".into(),
				workflow_file: ".github/workflows/release.yml".into(),
				environment: Some("production".into()),
			})
		);
	}

	#[test]
	fn an_audience_list_and_an_absent_environment_are_read() {
		let mut claims = claims();
		claims["aud"] = json!(["other", AUDIENCE]);
		claims["environment"] = json!("");
		assert_eq!(check(claims).unwrap().environment, None);
	}

	#[test]
	fn each_way_a_token_can_be_wrong_is_refused() {
		let mutate = |key: &str, value: Value| {
			let mut claims = claims();
			claims[key] = value;
			check(claims)
		};
		let remove = |key: &str| {
			let mut claims = claims();
			claims.as_object_mut().unwrap().remove(key);
			check(claims)
		};

		assert_eq!(
			mutate("iss", json!("https://evil.example")),
			Err(Refusal::Issuer)
		);
		assert_eq!(
			mutate("aud", json!("https://other.example")),
			Err(Refusal::Audience)
		);
		assert_eq!(remove("aud"), Err(Refusal::Audience));
		assert_eq!(
			mutate("exp", json!(Timestamp::now().as_second() - 1)),
			Err(Refusal::Expired)
		);
		assert_eq!(remove("exp"), Err(Refusal::MissingClaim("exp")));
		assert_eq!(
			mutate("nbf", json!(Timestamp::now().as_second() + 60)),
			Err(Refusal::NotYetValid)
		);
		assert_eq!(
			remove("repository"),
			Err(Refusal::MissingClaim("repository"))
		);
		assert_eq!(
			remove("workflow_ref"),
			Err(Refusal::MissingClaim("workflow_ref"))
		);
		assert_eq!(
			mutate(
				"workflow_ref",
				json!("someone/else/.github/workflows/x.yml@refs/heads/main")
			),
			Err(Refusal::MissingClaim("workflow_ref")),
			"a workflow outside the repository is not one of its files"
		);
	}

	#[test]
	fn a_token_not_signed_by_a_published_key_is_refused() {
		let signed = token(header(), claims());
		assert_eq!(
			verify(&signed, &published("another"), AUDIENCE, Timestamp::now()),
			Err(Refusal::UnknownKey)
		);

		let forged = {
			let mut parts: Vec<&str> = signed.split('.').collect();
			let payload = URL_SAFE_NO_PAD.encode(
				json!({ "iss": ISSUER, "aud": AUDIENCE, "exp": i64::MAX,
				        "repository": "evil/repo", "workflow_ref": "evil/repo/x@y" })
				.to_string(),
			);
			parts[1] = &payload;
			parts.join(".")
		};
		assert_eq!(
			verify(&forged, &published("k1"), AUDIENCE, Timestamp::now()),
			Err(Refusal::Signature),
			"nothing the payload says is believed before the signature verifies"
		);
	}

	#[test]
	fn only_rs256_is_accepted() {
		for alg in ["none", "HS256", "ES256"] {
			let token = token(json!({ "alg": alg, "kid": "k1" }), claims());
			assert_eq!(
				verify(&token, &published("k1"), AUDIENCE, Timestamp::now()),
				Err(Refusal::Algorithm)
			);
		}
	}

	#[test]
	fn something_that_is_not_a_token_is_malformed() {
		for token in ["", "a.b", "a.b.c.d", "!!!.!!!.!!!"] {
			assert_eq!(
				verify(token, &published("k1"), AUDIENCE, Timestamp::now()),
				Err(Refusal::Malformed),
				"{token:?}"
			);
		}
	}

	#[test]
	fn the_key_a_token_names_is_readable_without_verifying_it() {
		assert_eq!(key_id(&token(header(), claims())).as_deref(), Some("k1"));
		assert_eq!(key_id("garbage"), None);
	}
}
