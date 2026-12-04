//! Signing a token Canopy issues as its identity provider: choosing the key,
//! signing with it, and noting the key's first signature with the issuance.
// spec: IDP#signing-keys

use commons_errors::{AppError, Result};
use database::{
	diesel_async::AsyncPgConnection,
	identity::{self, CannotSign, ConfiguredKey, IdentityKey},
};
use jiff::Timestamp;
use oidc::KeyStatus;
use serde::Serialize;

/// A configured key as the signing choice weighs it, from the keyring's status
/// for it. A key that is not a P-384 key takes no `kid`, so it never signs.
pub fn configured<'a>(key_ref: &'a str, status: &'a KeyStatus) -> ConfiguredKey<'a> {
	ConfiguredKey {
		key_ref,
		kid: status.read().map(|key| key.kid()),
		not_p384: matches!(status, KeyStatus::WrongCurve),
	}
}

/// The key a token is signed with, chosen as the identity provider's settings
/// show which key signs.
#[derive(Debug)]
pub struct Signer {
	key: oidc::SigningKey,
	/// Whether nothing is recorded as signed with the key yet.
	first: bool,
	/// What is being issued, for the log.
	purpose: &'static str,
}

impl Signer {
	/// The key `issuer` signs with now. Reads the keyring and the keys
	/// observed so far; the connection is not needed after, so a caller can
	/// release it before the key service's round trip in [`sign`](Self::sign).
	pub async fn choose(
		issuer: &oidc::Issuer,
		conn: &mut AsyncPgConnection,
		purpose: &'static str,
	) -> Result<Self> {
		let keys = issuer.keyring.keys().await;
		let observed = IdentityKey::all(conn).await?;
		let configured: Vec<ConfiguredKey> = keys
			.iter()
			.map(|(key_ref, status)| configured(key_ref, status))
			.collect();
		let key = identity::signing(&configured, &observed, Timestamp::now())
			.and_then(|i| match &keys[i].1 {
				KeyStatus::Read(key) => Ok(key.clone()),
				KeyStatus::Unread => Err(CannotSign::Unreadable {
					key_ref: keys[i].0.clone(),
				}),
				KeyStatus::WrongCurve => Err(CannotSign::NotP384 {
					key_ref: keys[i].0.clone(),
				}),
			})
			.map_err(|cannot| cannot.describe())
			.map_err(|why| {
				tracing::error!(%why, purpose, "no signing key is available");
				AppError::Upstream("no signing key is available".into())
			})?;
		let first = observed
			.get(key.kid())
			.is_none_or(|row| row.first_signed_at.is_none());
		Ok(Self {
			key,
			first,
			purpose,
		})
	}

	/// The key's identifier, as the token's header carries it.
	pub fn kid(&self) -> &str {
		self.key.kid()
	}

	/// The token: `claims` signed under a header of type `typ`.
	pub async fn sign(&self, typ: &str, claims: &impl Serialize) -> Result<String> {
		oidc::encode(&self.key, typ, claims).await.map_err(|err| {
			tracing::error!(kid = self.kid(), %err, purpose = self.purpose, "signing failed");
			AppError::Upstream("the key service could not sign".into())
		})
	}

	/// Note the key's first signature, in the transaction that records the
	/// issuance, so a key's figures never count a token that was not handed
	/// out.
	// spec: IDP#signing-keys
	pub async fn record_signed(&self, tx: &mut AsyncPgConnection) -> Result<()> {
		if self.first {
			IdentityKey::mark_signed(tx, self.key.kid(), &self.key.key_ref).await?;
		}
		Ok(())
	}
}

/// The current time to whole seconds, as a token's `iat`, `nbf` and `exp`
/// carry it, so an expiry reported and recorded is the token's own.
pub fn issued_now() -> Timestamp {
	Timestamp::from_second(Timestamp::now().as_second()).expect("the current second is a timestamp")
}
