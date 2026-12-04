use std::{
	sync::{Arc, Mutex},
	time::{Duration, Instant},
};

use aws_sdk_kms::{
	primitives::Blob,
	types::{KeySpec, MessageType, SigningAlgorithmSpec},
};
use ring::{
	digest::{SHA384, digest},
	rand::SystemRandom,
	signature::{ECDSA_P384_SHA384_FIXED_SIGNING, EcdsaKeyPair, KeyPair},
};
use tokio::sync::OnceCell;

use crate::{Curve, Error, PublicJwk, Result, der::ecdsa_der_to_jose};

/// A key Canopy signs identity tokens with: always a P-384 key.
// spec: IDP#signing-keys
#[derive(Clone, Debug)]
pub struct SigningKey {
	/// The key's reference in the configuration.
	pub key_ref: String,
	/// Its public half, which carries its `kid`.
	pub jwk: PublicJwk,
	inner: Inner,
}

#[derive(Clone)]
enum Inner {
	/// Held by the key service, which signs and never releases the private key.
	// spec: IDP#signing-keys
	Kms(aws_sdk_kms::Client),
	/// Held in this process. For tests and local runs only: no configuration
	/// reaches it.
	Local(Arc<EcdsaKeyPair>),
}

impl std::fmt::Debug for Inner {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			Self::Kms(_) => f.write_str("Kms"),
			Self::Local(_) => f.write_str("Local"),
		}
	}
}

impl SigningKey {
	/// A fresh in-process key.
	pub fn generate_local(key_ref: impl Into<String>) -> Self {
		let rng = SystemRandom::new();
		let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P384_SHA384_FIXED_SIGNING, &rng)
			.expect("generating a P-384 key");
		let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P384_SHA384_FIXED_SIGNING, pkcs8.as_ref(), &rng)
			.expect("reading back a generated P-384 key");
		let jwk = PublicJwk::from_point(pair.public_key().as_ref())
			.expect("a generated P-384 key is a P-384 point");
		Self {
			key_ref: key_ref.into(),
			jwk,
			inner: Inner::Local(Arc::new(pair)),
		}
	}

	/// The key's identifier, as its tokens' headers and the key set name it.
	pub fn kid(&self) -> &str {
		&self.jwk.kid
	}

	/// Sign `message` with ES384, returning the signature in its JOSE form.
	pub async fn sign(&self, message: &[u8]) -> Result<[u8; 96]> {
		match &self.inner {
			Inner::Local(pair) => {
				let signature = pair
					.sign(&SystemRandom::new(), message)
					.map_err(|_| Error::KeyService("in-process signing failed".into()))?;
				signature
					.as_ref()
					.try_into()
					.map_err(|_| Error::MalformedSignature)
			}
			Inner::Kms(client) => {
				let signed = client
					.sign()
					.key_id(&self.key_ref)
					.message(Blob::new(digest(&SHA384, message).as_ref()))
					.message_type(MessageType::Digest)
					.signing_algorithm(SigningAlgorithmSpec::EcdsaSha384)
					.send()
					.await
					.map_err(|err| Error::KeyService(format!("{}", err.into_service_error())))?;
				let der = signed.signature.ok_or(Error::MalformedSignature)?;
				ecdsa_der_to_jose(der.as_ref())
			}
		}
	}
}

/// The configured signing keys, oldest first, each resolved to its public half
/// on first use and kept.
///
/// A key whose public half cannot be read yet, because the key service is
/// unreachable, is retried once [`RETRY`] has passed, so a key service that was
/// down at startup does not leave the keyring empty for good, and a key that
/// cannot be read does not cost every caller a round trip. A key found not to
/// be a P-384 key is retried on the same cadence, since a reference such as an
/// alias can be repointed at another key.
#[derive(Clone, Debug, Default)]
pub struct Keyring {
	entries: Arc<Vec<Entry>>,
}

/// How long a key whose public half could not be read, or that is not a P-384
/// key, waits before it is tried again.
pub const RETRY: Duration = Duration::from_secs(60);

/// A configured key as the keyring holds it.
#[derive(Clone, Debug)]
pub enum KeyStatus {
	/// Its public half has been read, and it is a P-384 key.
	Read(SigningKey),
	/// Its public half could not be read.
	Unread,
	/// It is not a P-384 key, so it is never published or signed with.
	// spec: IDP#signing-keys
	WrongCurve,
}

impl KeyStatus {
	/// The key, when it can be published and signed with.
	pub fn read(&self) -> Option<&SigningKey> {
		match self {
			Self::Read(key) => Some(key),
			Self::Unread | Self::WrongCurve => None,
		}
	}
}

#[derive(Debug)]
struct Entry {
	key_ref: String,
	source: Source,
	resolved: OnceCell<SigningKey>,
	/// When reading it last failed, and whether it failed for being on another
	/// curve.
	failed: Mutex<Option<Failure>>,
}

/// Where a key's public half is read from.
#[derive(Debug)]
enum Source {
	Kms(aws_sdk_kms::Client),
	/// Nowhere: the key is in hand already, or can never be read.
	Nowhere,
	/// A key service that holds it as a key other than P-384.
	NotP384,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Failure {
	at: Instant,
	wrong_curve: bool,
}

impl Failure {
	fn status(self) -> KeyStatus {
		if self.wrong_curve {
			KeyStatus::WrongCurve
		} else {
			KeyStatus::Unread
		}
	}
}

impl Entry {
	fn new(key_ref: String, source: Source, resolved: OnceCell<SigningKey>) -> Self {
		Self {
			key_ref,
			source,
			resolved,
			failed: Mutex::new(None),
		}
	}

	async fn status(&self) -> KeyStatus {
		if let Some(key) = self.resolved.get() {
			return KeyStatus::Read(key.clone());
		}
		let waiting = self
			.failed
			.lock()
			.expect("keyring mutex")
			.filter(|failure| failure.at.elapsed() < RETRY);
		if let Some(failure) = waiting {
			return failure.status();
		}
		match self.resolved.get_or_try_init(|| resolve(self)).await {
			Ok(key) => KeyStatus::Read(key.clone()),
			Err(err) => {
				tracing::warn!(key = %self.key_ref, %err, "identity signing key unavailable");
				let failure = Failure {
					at: Instant::now(),
					wrong_curve: matches!(err, Error::NotP384(_)),
				};
				*self.failed.lock().expect("keyring mutex") = Some(failure);
				failure.status()
			}
		}
	}
}

impl Keyring {
	/// Keys held by the key service, by their references, oldest first.
	pub fn kms(client: aws_sdk_kms::Client, refs: &[String]) -> Self {
		Self {
			entries: Arc::new(
				refs.iter()
					.map(|key_ref| {
						Entry::new(
							key_ref.clone(),
							Source::Kms(client.clone()),
							OnceCell::new(),
						)
					})
					.collect(),
			),
		}
	}

	/// Keys already in hand, oldest first.
	pub fn local(keys: Vec<SigningKey>) -> Self {
		Self {
			entries: Arc::new(
				keys.into_iter()
					.map(|key| {
						Entry::new(
							key.key_ref.clone(),
							Source::Nowhere,
							OnceCell::new_with(Some(key)),
						)
					})
					.collect(),
			),
		}
	}

	/// Keys referenced but held by no key service, so their public halves can
	/// never be read. For tests of a key service that cannot be reached.
	pub fn unreadable(refs: &[String]) -> Self {
		Self {
			entries: Arc::new(
				refs.iter()
					.map(|key_ref| Entry::new(key_ref.clone(), Source::Nowhere, OnceCell::new()))
					.collect(),
			),
		}
	}

	/// Keys referenced that the key service holds as keys other than P-384.
	/// For tests of a key service configured with keys on the wrong curve.
	pub fn not_p384(refs: &[String]) -> Self {
		Self {
			entries: Arc::new(
				refs.iter()
					.map(|key_ref| Entry::new(key_ref.clone(), Source::NotP384, OnceCell::new()))
					.collect(),
			),
		}
	}

	/// The configured references, oldest first.
	pub fn refs(&self) -> impl Iterator<Item = &str> {
		self.entries.iter().map(|entry| entry.key_ref.as_str())
	}

	pub fn is_empty(&self) -> bool {
		self.entries.is_empty()
	}

	/// Every configured key, oldest first, with its status.
	pub async fn keys(&self) -> Vec<(String, KeyStatus)> {
		let mut out = Vec::with_capacity(self.entries.len());
		for entry in self.entries.iter() {
			out.push((entry.key_ref.clone(), entry.status().await));
		}
		out
	}
}

async fn resolve(entry: &Entry) -> Result<SigningKey> {
	let client = match &entry.source {
		Source::Kms(client) => client,
		Source::Nowhere => {
			return Err(Error::KeyService("no key service for this key".into()));
		}
		Source::NotP384 => return Err(Error::NotP384(entry.key_ref.clone())),
	};
	let public = client
		.get_public_key()
		.key_id(&entry.key_ref)
		.send()
		.await
		.map_err(|err| Error::KeyService(format!("{}", err.into_service_error())))?;
	if public.key_spec() != Some(&KeySpec::EccNistP384) {
		return Err(Error::NotP384(entry.key_ref.clone()));
	}
	let spki = public.public_key().ok_or_else(|| {
		Error::KeyService(format!("no public key returned for {}", entry.key_ref))
	})?;
	let jwk = PublicJwk::from_spki_der(spki.as_ref(), &entry.key_ref)?;
	if jwk.curve() != Curve::P384 {
		return Err(Error::NotP384(entry.key_ref.clone()));
	}
	Ok(SigningKey {
		key_ref: entry.key_ref.clone(),
		jwk,
		inner: Inner::Kms(client.clone()),
	})
}

impl SigningKey {
	/// An in-process key from its PKCS#8 encoding, for tests that need to know
	/// the key they will be issued tokens by.
	pub fn local_from_pkcs8(key_ref: impl Into<String>, pkcs8: &[u8]) -> Result<Self> {
		let pair = EcdsaKeyPair::from_pkcs8(
			&ECDSA_P384_SHA384_FIXED_SIGNING,
			pkcs8,
			&SystemRandom::new(),
		)
		.map_err(|err| Error::Config(format!("not a P-384 PKCS#8 key: {err}")))?;
		let jwk = PublicJwk::from_point(pair.public_key().as_ref())?;
		Ok(Self {
			key_ref: key_ref.into(),
			jwk,
			inner: Inner::Local(Arc::new(pair)),
		})
	}
}

#[cfg(test)]
mod tests {
	use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};

	use super::*;

	use ring::signature::{
		ECDSA_P256_SHA256_FIXED_SIGNING, ECDSA_P384_SHA384_FIXED, UnparsedPublicKey,
	};

	#[tokio::test]
	async fn an_unreadable_key_waits_before_it_is_tried_again() {
		let keyring = Keyring::unreadable(&["k".into()]);
		assert!(matches!(keyring.keys().await[0].1, KeyStatus::Unread));
		let first = keyring.entries[0].failed.lock().unwrap().unwrap();
		assert!(matches!(keyring.keys().await[0].1, KeyStatus::Unread));
		assert_eq!(
			*keyring.entries[0].failed.lock().unwrap(),
			Some(first),
			"the second read waited rather than trying again"
		);
	}

	#[tokio::test]
	async fn a_wrong_curve_key_waits_before_it_is_tried_again() {
		let keyring = Keyring::not_p384(&["k".into()]);
		assert!(matches!(keyring.keys().await[0].1, KeyStatus::WrongCurve));
		let first = keyring.entries[0].failed.lock().unwrap().unwrap();
		assert!(first.wrong_curve);
		assert!(matches!(keyring.keys().await[0].1, KeyStatus::WrongCurve));
		assert_eq!(*keyring.entries[0].failed.lock().unwrap(), Some(first));
	}

	#[tokio::test]
	async fn a_local_key_is_p384_and_signs_verifiably() {
		let key = SigningKey::generate_local("k");
		assert_eq!(key.jwk.curve(), Curve::P384);
		let signature = key.sign(b"message").await.unwrap();
		let mut point = vec![0x04];
		point.extend(URL_SAFE_NO_PAD.decode(&key.jwk.x).unwrap());
		point.extend(URL_SAFE_NO_PAD.decode(&key.jwk.y).unwrap());
		UnparsedPublicKey::new(&ECDSA_P384_SHA384_FIXED, point)
			.verify(b"message", &signature)
			.unwrap();
	}

	#[test]
	fn a_p256_pkcs8_key_is_refused() {
		let pkcs8 =
			EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &SystemRandom::new())
				.unwrap();
		assert!(SigningKey::local_from_pkcs8("k", pkcs8.as_ref()).is_err());
	}
}
