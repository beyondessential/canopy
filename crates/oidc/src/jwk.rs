use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use ring::digest::{SHA256, digest};
use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// The `SubjectPublicKeyInfo` header every P-256 public key shares, ahead of its
/// uncompressed point: the `id-ecPublicKey` and `prime256v1` identifiers.
const P256_SPKI_PREFIX: [u8; 26] = [
	0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a,
	0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
];

/// The `SubjectPublicKeyInfo` header every P-384 public key shares, ahead of its
/// uncompressed point: the `id-ecPublicKey` and `secp384r1` identifiers.
const P384_SPKI_PREFIX: [u8; 23] = [
	0x30, 0x76, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x05, 0x2b,
	0x81, 0x04, 0x00, 0x22, 0x03, 0x62, 0x00,
];

/// The elliptic curves a public key here can be on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Curve {
	#[serde(rename = "P-256")]
	P256,
	#[serde(rename = "P-384")]
	P384,
}

impl Curve {
	/// The curve's name, as a JWK's `crv` carries it.
	pub fn name(self) -> &'static str {
		match self {
			Self::P256 => "P-256",
			Self::P384 => "P-384",
		}
	}

	/// The JWS algorithm a key on this curve signs with.
	pub fn alg(self) -> &'static str {
		match self {
			Self::P256 => "ES256",
			Self::P384 => "ES384",
		}
	}

	/// The length of one coordinate, in bytes.
	pub fn coordinate_len(self) -> usize {
		match self {
			Self::P256 => 32,
			Self::P384 => 48,
		}
	}

	fn spki_prefix(self) -> &'static [u8] {
		match self {
			Self::P256 => &P256_SPKI_PREFIX,
			Self::P384 => &P384_SPKI_PREFIX,
		}
	}
}

/// A P-256 or P-384 public key, as published in the key set.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicJwk {
	pub kty: String,
	pub crv: Curve,
	pub x: String,
	pub y: String,
	pub kid: String,
	pub alg: String,
	#[serde(rename = "use")]
	pub use_: String,
}

impl PublicJwk {
	/// From an uncompressed point, `0x04 || x || y`, its curve read from its
	/// length.
	pub fn from_point(point: &[u8]) -> Result<Self> {
		let not_a_point = || Error::UnsupportedKey("an uncompressed point".into());
		let [0x04, coords @ ..] = point else {
			return Err(not_a_point());
		};
		let crv = [Curve::P256, Curve::P384]
			.into_iter()
			.find(|crv| coords.len() == 2 * crv.coordinate_len())
			.ok_or_else(not_a_point)?;
		let (x, y) = coords.split_at(crv.coordinate_len());
		let x = URL_SAFE_NO_PAD.encode(x);
		let y = URL_SAFE_NO_PAD.encode(y);
		let kid = thumbprint(crv, &x, &y);
		Ok(Self {
			kty: "EC".into(),
			crv,
			x,
			y,
			kid,
			alg: crv.alg().into(),
			use_: "sig".into(),
		})
	}

	/// From a DER `SubjectPublicKeyInfo`, the form the key service returns.
	pub fn from_spki_der(spki: &[u8], key: &str) -> Result<Self> {
		[Curve::P256, Curve::P384]
			.into_iter()
			.find_map(|crv| {
				let jwk = Self::from_point(spki.strip_prefix(crv.spki_prefix())?).ok()?;
				(jwk.crv == crv).then_some(jwk)
			})
			.ok_or_else(|| Error::UnsupportedKey(key.to_owned()))
	}

	/// The curve the key is on.
	pub fn curve(&self) -> Curve {
		self.crv
	}
}

/// The RFC 7638 thumbprint, which is the key's `kid`: derived from the key
/// itself, so every component that publishes or signs with it names it the same
/// way without being told.
fn thumbprint(crv: Curve, x: &str, y: &str) -> String {
	let crv = crv.name();
	let canonical = format!(r#"{{"crv":"{crv}","kty":"EC","x":"{x}","y":"{y}"}}"#);
	URL_SAFE_NO_PAD.encode(digest(&SHA256, canonical.as_bytes()))
}

/// A key set, as served at the issuer.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Jwks {
	pub keys: Vec<PublicJwk>,
}

#[cfg(test)]
mod tests {
	use super::*;

	/// RFC 7638 does not give a P-256 example, so this is checked against an
	/// independent computation of the same canonical form.
	#[test]
	fn thumbprint_is_of_the_canonical_members() {
		let x = "f83OJ3D2xF1Bg8vub9tLe1gHMzV76e8Tus9uPHvRVEU";
		let y = "x_FEzRu9m36HLN_tue659LNpXW6pCyStikYjKIWI5a0";
		assert_eq!(
			thumbprint(Curve::P256, x, y),
			"oKIywvGUpTVTyxMQ3bwIIeQUudfr_CkLMjCE19ECD-U"
		);
	}

	/// Checked against an independent computation of the canonical form, as
	/// for P-256.
	#[test]
	fn a_p384_thumbprint_names_its_curve() {
		let x = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8gISIjJCUmJygpKissLS4v";
		let y = "MDEyMzQ1Njc4OTo7PD0-P0BBQkNERUZHSElKS0xNTk9QUVJTVFVWV1hZWltcXV5f";
		assert_eq!(
			thumbprint(Curve::P384, x, y),
			"sHQYQ_Tp-w37Ag46ll6wzG6YdwNIGiatWNjlVwDIuRQ"
		);
	}

	fn point(crv: Curve) -> Vec<u8> {
		let mut point = vec![0x04];
		point.extend((0u8..).take(2 * crv.coordinate_len()));
		point
	}

	#[test]
	fn spki_round_trips_to_the_same_point() {
		for crv in [Curve::P256, Curve::P384] {
			let mut spki = crv.spki_prefix().to_vec();
			spki.extend(point(crv));
			let jwk = PublicJwk::from_spki_der(&spki, "k").unwrap();
			assert_eq!(jwk, PublicJwk::from_point(&point(crv)).unwrap());
			assert_eq!(jwk.curve(), crv);
			assert_eq!(jwk.crv.name(), crv.name());
			assert_eq!(jwk.alg, crv.alg());
		}
	}

	#[test]
	fn a_p384_key_serialises_its_curve() {
		let jwk = PublicJwk::from_point(&point(Curve::P384)).unwrap();
		let json = serde_json::to_value(&jwk).unwrap();
		assert_eq!(json["crv"], "P-384");
		assert_eq!(json["alg"], "ES384");
		assert_eq!(serde_json::from_value::<PublicJwk>(json).unwrap(), jwk);
	}

	#[test]
	fn other_curves_are_refused() {
		let mut spki = P256_SPKI_PREFIX.to_vec();
		spki[22] = 0x22;
		spki.extend([0x04; 65]);
		assert!(PublicJwk::from_spki_der(&spki, "k").is_err());
		assert!(PublicJwk::from_point(&[0x02; 33]).is_err());

		let mut p521 = vec![
			0x30, 0x81, 0x9b, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01,
			0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x23, 0x03, 0x81, 0x86, 0x00, 0x04,
		];
		p521.extend([0x01; 132]);
		assert!(PublicJwk::from_spki_der(&p521, "k").is_err());
		assert!(PublicJwk::from_point(&p521[25..]).is_err());

		let mut mismatched = P256_SPKI_PREFIX.to_vec();
		mismatched.extend(point(Curve::P384));
		assert!(PublicJwk::from_spki_der(&mismatched, "k").is_err());
	}
}
