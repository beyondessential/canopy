//! Shared `age` helper for the recovery secret vault.
//!
//! Canopy owns every repo passphrase with no human copy, so it backs up its
//! recovery-critical state to an object-locked S3 bucket — but encrypted with **`age`
//! asymmetric** crypto to one or more recipient public keys whose private keys
//! Canopy never holds. Canopy can *write* the vault but cannot *read* it back, so
//! a full Canopy compromise can't disclose the historical secrets.
//!
//! This module is the recipient/encryption half, shared by the jobs writer
//! ([`crate::backup_secrets`]-adjacent) and the private-server verification
//! ceremony. The S3 write + the operator-facing challenge/verify live in their
//! respective crates.
//!
//! Recipients come from `CANOPY_RECOVERY_VAULT_KEYS` (whitespace/comma-separated
//! public keys). The "fingerprint" of a recipient is simply its public key
//! string — it's public and uniquely identifying, and lets the ceremony detect
//! when the recipient set has changed.
//!
//! ## Recipient kinds
//!
//! A set is either all post-quantum (`age1pq1…`, age's hybrid ML-KEM-768 +
//! X25519 type) or all classic (`age1…`, X25519). age refuses to encrypt one
//! file to both, so a mixed set is refused at parse time and is not
//! representable here. A set moves from classic to post-quantum by being
//! replaced whole, which the ceremony then proves afresh.
//!
//! ## bestool compatibility
//!
//! Output is **standard `age` v1**, the same format BES's `algae-cli` reads and
//! writes. So a vault object is decryptable by **`bestool crypto decrypt`**
//! (algae) and by plain `age`/`rage`, and post-quantum recipient keys are
//! whatever `bestool crypto keygen` emits. Recovery uses one of the recipients'
//! (offline) private keys with `bestool crypto decrypt`. We don't depend on
//! `algae-cli` directly: it's CLI/async-stream shaped and single-recipient,
//! whereas this is a small sync multi-recipient helper — but the on-the-wire
//! format is identical (asserted in the tests).
// spec: ESC#the-mechanism

use std::str::FromStr;

use commons_errors::{AppError, Result};

/// Env var holding the whitespace/comma-separated recipient public keys.
pub const RECIPIENTS_ENV: &str = "CANOPY_RECOVERY_VAULT_KEYS";

/// One or more `age` recipients Canopy encrypts the recovery vault to, all of one
/// kind. Holds the parsed keys plus their canonical strings (used as stable
/// fingerprints).
#[derive(Clone)]
pub struct Recipients {
	keys: Keys,
	fingerprints: Vec<String>,
}

#[derive(Clone)]
enum Keys {
	PostQuantum(Vec<age::pq::Recipient>),
	// Existing classic sets stay supported until they are rotated; nothing here
	// generates classic keys.
	#[allow(deprecated)]
	Classic(Vec<age::x25519::Recipient>),
}

impl Keys {
	fn recipients(&self) -> Vec<&dyn age::Recipient> {
		match self {
			Self::PostQuantum(ks) => ks.iter().map(|r| r as &dyn age::Recipient).collect(),
			Self::Classic(ks) => ks.iter().map(|r| r as &dyn age::Recipient).collect(),
		}
	}
}

enum Key {
	PostQuantum(age::pq::Recipient),
	#[allow(deprecated)]
	Classic(age::x25519::Recipient),
}

impl Key {
	fn parse(tok: &str) -> Result<Self> {
		// Bech32 data never holds a `1`, so only a post-quantum key starts so.
		let parsed = if tok.starts_with("age1pq1") {
			age::pq::Recipient::from_str(tok).map(Self::PostQuantum)
		} else {
			#[allow(deprecated)]
			age::x25519::Recipient::from_str(tok).map(Self::Classic)
		};
		parsed.map_err(|e| {
			// Every age identity (`AGE-SECRET-KEY-…`, `AGE-SECRET-KEY-PQ-…`,
			// `AGE-PLUGIN-…`) starts so, and bech32 is case-insensitive. An identity
			// pasted in place of its public key is never echoed, as the message
			// reaches logs and the Recovery vault page.
			if tok.get(..4).is_some_and(|p| p.eq_ignore_ascii_case("age-")) {
				return AppError::custom(
					"a private age key is listed among the recipients; list public keys only",
				);
			}
			// A post-quantum key runs to about two thousand characters, so it is
			// named by its ends.
			let shown = match (tok.get(..20), tok.get(tok.len().saturating_sub(20)..)) {
				(Some(head), Some(tail)) if tok.len() > 48 => format!("{head}…{tail}"),
				_ => tok.to_string(),
			};
			AppError::custom(format!("invalid age recipient {shown:?}: {e}"))
		})
	}
}

impl std::fmt::Debug for Recipients {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.debug_struct("Recipients")
			.field("post_quantum", &self.is_post_quantum())
			.field("fingerprints", &self.fingerprints)
			.finish()
	}
}

impl Recipients {
	/// Parse from a whitespace/comma-separated list of public keys. Errors if any
	/// token fails to parse, the list is empty, or it holds both post-quantum and
	/// classic keys.
	pub fn parse(list: &str) -> Result<Self> {
		let mut keys: Option<Keys> = None;
		let mut fingerprints = Vec::new();
		for tok in list.split([',', ' ', '\t', '\n', '\r']) {
			let tok = tok.trim();
			if tok.is_empty() {
				continue;
			}
			match (Key::parse(tok)?, &mut keys) {
				(Key::PostQuantum(k), None) => keys = Some(Keys::PostQuantum(vec![k])),
				(Key::Classic(k), None) => keys = Some(Keys::Classic(vec![k])),
				(Key::PostQuantum(k), Some(Keys::PostQuantum(ks))) => ks.push(k),
				(Key::Classic(k), Some(Keys::Classic(ks))) => ks.push(k),
				(_, Some(_)) => {
					return Err(AppError::custom(
						"age recipients mix post-quantum and classic keys; use one kind",
					));
				}
			}
			fingerprints.push(tok.to_string());
		}
		let Some(keys) = keys else {
			return Err(AppError::custom("no age recipients configured"));
		};
		Ok(Self { keys, fingerprints })
	}

	/// Parse from `CANOPY_RECOVERY_VAULT_KEYS`. `Ok(None)` if unset/blank;
	/// `Err` if set but unparseable.
	pub fn from_env() -> Result<Option<Self>> {
		Self::from_setting(std::env::var(RECIPIENTS_ENV).ok().as_deref())
	}

	/// Parse a `CANOPY_RECOVERY_VAULT_KEYS` setting. `Ok(None)` if unset/blank;
	/// `Err` if set but unparseable.
	pub fn from_setting(setting: Option<&str>) -> Result<Option<Self>> {
		match setting {
			None => Ok(None),
			Some(v) if v.trim().is_empty() => Ok(None),
			Some(v) => Self::parse(v).map(Some),
		}
	}

	/// The recipients' public key strings — stable, public identifiers the
	/// ceremony compares to detect a changed recipient set.
	pub fn fingerprints(&self) -> &[String] {
		&self.fingerprints
	}

	/// Whether the set is post-quantum rather than classic.
	pub fn is_post_quantum(&self) -> bool {
		matches!(self.keys, Keys::PostQuantum(_))
	}

	pub fn len(&self) -> usize {
		self.fingerprints.len()
	}

	pub fn is_empty(&self) -> bool {
		self.fingerprints.is_empty()
	}

	/// Encrypt `plaintext` to all recipients (binary `age` format). Any one of the
	/// recipients' private keys can later decrypt it.
	pub fn encrypt(&self, plaintext: &[u8]) -> Result<Vec<u8>> {
		use std::io::Write;

		let encryptor = age::Encryptor::with_recipients(self.keys.recipients().into_iter())
			.map_err(|e| AppError::Upstream(format!("age encryptor: {e}")))?;
		let mut out = Vec::new();
		let mut writer = encryptor
			.wrap_output(&mut out)
			.map_err(|e| AppError::Upstream(format!("age wrap_output: {e}")))?;
		writer
			.write_all(plaintext)
			.map_err(|e| AppError::Upstream(format!("age write: {e}")))?;
		writer
			.finish()
			.map_err(|e| AppError::Upstream(format!("age finish: {e}")))?;
		Ok(out)
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::io::Read;

	/// The `age` crate's own classic test vector, so classic sets stay covered
	/// without the deprecated key generator.
	const CLASSIC_SK: &str =
		"AGE-SECRET-KEY-1GQ9778VQXMMJVE8SK7J6VT8UJ4HDQAJUVSFCWCM02D8GEWQ72PVQ2Y5J33";
	const CLASSIC_PK: &str = "age1t7rxyev2z3rw82stdlrrepyc39nvn86l5078zqkf5uasdy86jp6svpy7pa";

	fn decrypt(ciphertext: &[u8], identity: &dyn age::Identity) -> Vec<u8> {
		let decryptor = age::Decryptor::new_buffered(ciphertext).unwrap();
		let mut reader = decryptor.decrypt(std::iter::once(identity)).unwrap();
		let mut got = Vec::new();
		reader.read_to_end(&mut got).unwrap();
		got
	}

	#[test]
	fn parse_rejects_garbage_and_empty() {
		assert!(Recipients::parse("not-an-age-key").is_err());
		assert!(Recipients::parse("   ").is_err());
	}

	#[test]
	fn parse_never_echoes_a_private_key() {
		use age::secrecy::ExposeSecret;

		let pq = age::pq::Identity::generate().to_string();
		for secret in [CLASSIC_SK, &CLASSIC_SK.to_lowercase(), pq.expose_secret()] {
			let err = Recipients::parse(&format!("{CLASSIC_PK} {secret}"))
				.unwrap_err()
				.to_string();
			assert!(err.contains("private age key"), "{err}");
			assert!(!err.contains(&secret[15..35]), "{err}");
		}
	}

	#[test]
	fn parse_refuses_a_mixed_set() {
		let pq = age::pq::Identity::generate().to_public();
		assert!(Recipients::parse(&format!("{pq} {CLASSIC_PK}")).is_err());
		assert!(Recipients::parse(&format!("{CLASSIC_PK},{pq}")).is_err());
	}

	#[test]
	fn post_quantum_set_roundtrips_with_any_recipient_key() {
		let id_a = age::pq::Identity::generate();
		let id_b = age::pq::Identity::generate();
		let list = format!("{} {}", id_a.to_public(), id_b.to_public());

		let recipients = Recipients::parse(&list).unwrap();
		assert!(recipients.is_post_quantum());
		assert_eq!(recipients.len(), 2);

		let plaintext = br#"{"hello":"recovery-vault"}"#;
		let ciphertext = recipients.encrypt(plaintext).unwrap();
		// Standard age v1 framing → decryptable by `bestool crypto decrypt`
		// (algae-cli) and `age`/`rage`, not a bespoke envelope.
		assert!(ciphertext.starts_with(b"age-encryption.org/v1\n"));
		for id in [&id_a, &id_b] {
			assert_eq!(decrypt(&ciphertext, id), plaintext);
		}
	}

	#[test]
	fn classic_set_roundtrips() {
		let recipients = Recipients::parse(CLASSIC_PK).unwrap();
		assert!(!recipients.is_post_quantum());
		assert_eq!(recipients.fingerprints(), [CLASSIC_PK]);

		let plaintext = b"classic";
		let ciphertext = recipients.encrypt(plaintext).unwrap();
		let identity: age::x25519::Identity = CLASSIC_SK.parse().unwrap();
		assert_eq!(decrypt(&ciphertext, &identity), plaintext);
	}
}
