//! Base keys in the secret store: generating a base key's age identity and
//! holding it, one entry per run in the Secret named for the archive.
//!
//! The recipient and the run it was minted for are in the database (see
//! [`database::backup::wal_keys`]); the identity is only ever here.

use std::str::FromStr;

use age::secrecy::{ExposeSecret, SecretString};
use commons_errors::{AppError, Result};
use database::backup::wal_keys::BaseKey;

use crate::{backup_secrets::BackupSecrets, effect::EffectFailed};

/// A freshly generated base key: the recipient, which is public, and the
/// identity it answers to.
pub struct Generated {
	pub recipient: String,
	pub identity: SecretString,
}

/// Generate an age X25519 identity and its recipient.
// spec: BAK#base-keys
pub fn generate() -> Generated {
	let identity = age::x25519::Identity::generate();
	Generated {
		recipient: identity.to_public().to_string(),
		identity: identity.to_string(),
	}
}

/// Whether an identity is the one a recipient answers to.
pub fn answers_to(identity: &SecretString, recipient: &str) -> bool {
	let Ok(identity) = age::x25519::Identity::from_str(identity.expose_secret()) else {
		return false;
	};
	identity.to_public().to_string() == recipient
}

impl BackupSecrets {
	/// Hold a base key's identity under its run in the archive's Secret,
	/// creating the Secret where there is none.
	pub async fn put_base_key(
		&self,
		key: &BaseKey,
		identity: &SecretString,
	) -> std::result::Result<(), EffectFailed> {
		self.put_secret_key(&key.secret_ref, &key.run_id.to_string(), identity)
			.await
	}

	/// The identity of a base key. A key whose identity the store does not hold
	/// is an upstream failure: the key is Canopy's to read back.
	pub async fn read_base_key(&self, key: &BaseKey) -> Result<SecretString> {
		self.try_read_secret_keys(&key.secret_ref)
			.await?
			.and_then(|mut held| held.remove(&key.run_id.to_string()))
			.ok_or_else(|| AppError::Upstream("base key not held in the secret store".into()))
	}

	/// Forget one base key's identity. One already gone is not an error.
	pub async fn forget_base_key(&self, key: &BaseKey) -> std::result::Result<(), EffectFailed> {
		self.forget_secret_key(&key.secret_ref, &key.run_id.to_string())
			.await
	}

	/// Delete the Secret holding an archive's base keys, whole.
	pub async fn delete_base_keys(&self, archive_id: uuid::Uuid) -> Result<()> {
		self.delete_password(&BaseKey::secret_name(archive_id))
			.await
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_generated_identity_answers_to_its_recipient_and_no_other() {
		let a = generate();
		let b = generate();
		assert!(a.recipient.starts_with("age1"));
		assert!(answers_to(&a.identity, &a.recipient));
		assert!(!answers_to(&a.identity, &b.recipient));
	}
}
