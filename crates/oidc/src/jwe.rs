//! Compact JSON Web Encryption to a device's P-256 or P-384 key, with
//! `ECDH-ES` key agreement on the key's curve and `A256GCM` content encryption
//! (RFC 7516, RFC 7518).
//!
//! Only what a sign-in token needs: direct key agreement, so the encrypted key
//! is empty, no `apu` or `apv`, and a key derived in one round of the Concat
//! KDF, which yields A256GCM's 256 bits whatever the curve.
// spec: TSI#encryption

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use ring::{
	aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey},
	agreement::{ECDH_P256, ECDH_P384, EphemeralPrivateKey, UnparsedPublicKey, agree_ephemeral},
	digest::{SHA256, digest},
	rand::{SecureRandom, SystemRandom},
};

use crate::{
	Error, Result,
	jwk::{Curve, PublicJwk},
};

const ALG: &str = "ECDH-ES";
const ENC: &str = "A256GCM";
const KEY_BITS: u32 = 256;

/// The JWK thumbprint of a P-256 or P-384 public key held as a DER
/// `SubjectPublicKeyInfo`, which names it in a JWE's `kid`.
pub fn thumbprint(spki: &[u8]) -> Result<String> {
	Ok(PublicJwk::from_spki_der(spki, "device key")?.kid)
}

/// Encrypt `plaintext` to the P-256 or P-384 public key held as a DER
/// `SubjectPublicKeyInfo`, as a compact JWE whose header names the key by its
/// thumbprint and carries `cty`. The ephemeral key is on the recipient's
/// curve.
pub fn encrypt(spki: &[u8], cty: &str, plaintext: &[u8]) -> Result<String> {
	let recipient = PublicJwk::from_spki_der(spki, "device key")?;
	let point = point(&recipient)?;
	let agreement = match recipient.curve() {
		Curve::P256 => &ECDH_P256,
		Curve::P384 => &ECDH_P384,
	};

	let rng = SystemRandom::new();
	let ephemeral = EphemeralPrivateKey::generate(agreement, &rng)
		.map_err(|_| Error::Encryption("generating an ephemeral key"))?;
	let epk = PublicJwk::from_point(
		ephemeral
			.compute_public_key()
			.map_err(|_| Error::Encryption("computing the ephemeral public key"))?
			.as_ref(),
	)?;
	let cek = agree_ephemeral(ephemeral, &UnparsedPublicKey::new(agreement, point), |z| {
		concat_kdf(z, ENC.as_bytes(), b"", b"", KEY_BITS)
	})
	.map_err(|_| Error::Encryption("agreeing a key with the device key"))?;

	let header = serde_json::json!({
		"alg": ALG,
		"enc": ENC,
		"cty": cty,
		"kid": recipient.kid,
		"epk": { "kty": "EC", "crv": epk.crv, "x": epk.x, "y": epk.y },
	});
	let header = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&header).expect("a header serialises"));

	let mut iv = [0u8; NONCE_LEN];
	rng.fill(&mut iv)
		.map_err(|_| Error::Encryption("drawing an initialisation vector"))?;
	let key = LessSafeKey::new(
		UnboundKey::new(&AES_256_GCM, &cek).expect("a 256-bit key is an AES-256 key"),
	);
	let mut ciphertext = plaintext.to_vec();
	let tag = key
		.seal_in_place_separate_tag(
			Nonce::assume_unique_for_key(iv),
			Aad::from(header.as_bytes()),
			&mut ciphertext,
		)
		.map_err(|_| Error::Encryption("sealing the content"))?;

	Ok(format!(
		"{header}..{}.{}.{}",
		URL_SAFE_NO_PAD.encode(iv),
		URL_SAFE_NO_PAD.encode(ciphertext),
		URL_SAFE_NO_PAD.encode(tag.as_ref()),
	))
}

/// The uncompressed point of a public key, each coordinate held to its
/// curve's length.
fn point(jwk: &PublicJwk) -> Result<Vec<u8>> {
	let mut point = vec![0x04];
	for coordinate in [&jwk.x, &jwk.y] {
		let coordinate = URL_SAFE_NO_PAD
			.decode(coordinate)
			.ok()
			.filter(|c| c.len() == jwk.curve().coordinate_len())
			.ok_or_else(|| Error::UnsupportedKey(jwk.kid.clone()))?;
		point.extend(coordinate);
	}
	Ok(point)
}

/// The Concat KDF of RFC 7518 §4.6.2, for a key of at most one SHA-256 round.
fn concat_kdf(z: &[u8], algorithm: &[u8], apu: &[u8], apv: &[u8], key_bits: u32) -> Vec<u8> {
	assert!(key_bits <= 256, "one round derives at most 256 bits");
	let mut input = Vec::with_capacity(4 + z.len() + 24 + algorithm.len() + apu.len() + apv.len());
	input.extend(1u32.to_be_bytes());
	input.extend(z);
	for field in [algorithm, apu, apv] {
		input.extend(
			u32::try_from(field.len())
				.expect("a KDF field fits a length prefix")
				.to_be_bytes(),
		);
		input.extend(field);
	}
	input.extend(key_bits.to_be_bytes());
	digest(&SHA256, &input).as_ref()[..(key_bits / 8) as usize].to_vec()
}

/// Open a compact JWE made by [`encrypt`] with the recipient's private key,
/// given as PKCS#8 DER, on P-256 or P-384. Returns the content type and the
/// plaintext.
#[cfg(any(test, feature = "decrypt"))]
pub fn decrypt(pkcs8: &[u8], jwe: &str) -> Result<(String, Vec<u8>)> {
	let malformed = |what| Error::Decryption(what);
	let mut parts = jwe.split('.');
	let (Some(header_b64), Some(""), Some(iv), Some(ciphertext), Some(tag), None) = (
		parts.next(),
		parts.next(),
		parts.next(),
		parts.next(),
		parts.next(),
		parts.next(),
	) else {
		return Err(malformed("not a compact JWE with an empty encrypted key"));
	};
	let decode = |part: &str| {
		URL_SAFE_NO_PAD
			.decode(part)
			.map_err(|_| malformed("a part is not base64url"))
	};
	let header: serde_json::Value = serde_json::from_slice(&decode(header_b64)?)
		.map_err(|_| malformed("the header is not JSON"))?;
	if header["alg"] != ALG || header["enc"] != ENC {
		return Err(malformed("not ECDH-ES with A256GCM"));
	}

	let secret = Secret::from_pkcs8(pkcs8)?;
	let own = PublicJwk::from_point(&secret.public_point())?;
	if header["kid"] != own.kid {
		return Err(malformed("encrypted to another key"));
	}
	if header["epk"]["crv"] != own.crv.name() {
		return Err(malformed("the ephemeral key is not on the key's curve"));
	}
	let epk = PublicJwk {
		x: header["epk"]["x"].as_str().unwrap_or_default().into(),
		y: header["epk"]["y"].as_str().unwrap_or_default().into(),
		..own
	};
	let z = secret.agree(&point(&epk)?)?;
	let cek = concat_kdf(&z, ENC.as_bytes(), b"", b"", KEY_BITS);

	let iv: [u8; NONCE_LEN] = decode(iv)?
		.try_into()
		.map_err(|_| malformed("the initialisation vector is not 96 bits"))?;
	let mut sealed = decode(ciphertext)?;
	sealed.extend(decode(tag)?);
	let key = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, &cek).expect("a 256-bit key"));
	let plaintext = key
		.open_in_place(
			Nonce::assume_unique_for_key(iv),
			Aad::from(header_b64.as_bytes()),
			&mut sealed,
		)
		.map_err(|_| malformed("the content does not authenticate"))?;
	Ok((
		header["cty"].as_str().unwrap_or_default().to_owned(),
		plaintext.to_vec(),
	))
}

/// A recipient's private key, on the curve its PKCS#8 encoding names.
#[cfg(any(test, feature = "decrypt"))]
enum Secret {
	P256(p256::SecretKey),
	P384(p384::SecretKey),
}

#[cfg(any(test, feature = "decrypt"))]
impl Secret {
	fn from_pkcs8(pkcs8: &[u8]) -> Result<Self> {
		use p256::pkcs8::DecodePrivateKey;
		p256::SecretKey::from_pkcs8_der(pkcs8)
			.map(Self::P256)
			.or_else(|_| p384::SecretKey::from_pkcs8_der(pkcs8).map(Self::P384))
			.map_err(|_| Error::Decryption("not a P-256 or P-384 key"))
	}

	/// The uncompressed point of the key's public half.
	fn public_point(&self) -> Vec<u8> {
		use p256::elliptic_curve::sec1::ToEncodedPoint;
		match self {
			Self::P256(secret) => secret
				.public_key()
				.to_encoded_point(false)
				.as_bytes()
				.to_vec(),
			Self::P384(secret) => secret
				.public_key()
				.to_encoded_point(false)
				.as_bytes()
				.to_vec(),
		}
	}

	/// The shared secret agreed with the uncompressed point `epk`.
	fn agree(&self, epk: &[u8]) -> Result<Vec<u8>> {
		let off_curve = || Error::Decryption("the ephemeral key is not on the key's curve");
		Ok(match self {
			Self::P256(secret) => {
				let epk = p256::PublicKey::from_sec1_bytes(epk).map_err(|_| off_curve())?;
				p256::ecdh::diffie_hellman(secret.to_nonzero_scalar(), epk.as_affine())
					.raw_secret_bytes()
					.to_vec()
			}
			Self::P384(secret) => {
				let epk = p384::PublicKey::from_sec1_bytes(epk).map_err(|_| off_curve())?;
				p384::ecdh::diffie_hellman(secret.to_nonzero_scalar(), epk.as_affine())
					.raw_secret_bytes()
					.to_vec()
			}
		})
	}
}

#[cfg(test)]
mod tests {
	use p256::pkcs8::{DecodePrivateKey, EncodePublicKey};
	use ring::signature::{
		ECDSA_P256_SHA256_FIXED_SIGNING, ECDSA_P384_SHA384_FIXED_SIGNING, EcdsaKeyPair,
		EcdsaSigningAlgorithm,
	};

	use super::*;

	/// RFC 7518 Appendix C.
	#[test]
	fn concat_kdf_matches_the_rfc_example() {
		let z = [
			158, 86, 217, 29, 129, 113, 53, 211, 114, 131, 66, 131, 191, 132, 38, 156, 251, 49,
			110, 163, 218, 128, 106, 72, 246, 218, 167, 121, 140, 254, 144, 196,
		];
		assert_eq!(
			URL_SAFE_NO_PAD.encode(concat_kdf(&z, b"A128GCM", b"Alice", b"Bob", 128)),
			"VqqN6vgjbSBcIijNcacQGg"
		);
	}

	const CURVES: [(Curve, &EcdsaSigningAlgorithm); 2] = [
		(Curve::P256, &ECDSA_P256_SHA256_FIXED_SIGNING),
		(Curve::P384, &ECDSA_P384_SHA384_FIXED_SIGNING),
	];

	fn device_key(alg: &'static EcdsaSigningAlgorithm) -> (Vec<u8>, Vec<u8>) {
		let pkcs8 = EcdsaKeyPair::generate_pkcs8(alg, &SystemRandom::new())
			.unwrap()
			.as_ref()
			.to_vec();
		let spki = match p256::SecretKey::from_pkcs8_der(&pkcs8) {
			Ok(secret) => secret.public_key().to_public_key_der(),
			Err(_) => p384::SecretKey::from_pkcs8_der(&pkcs8)
				.unwrap()
				.public_key()
				.to_public_key_der(),
		}
		.unwrap()
		.as_bytes()
		.to_vec();
		(spki, pkcs8)
	}

	fn header(jwe: &str) -> serde_json::Value {
		serde_json::from_slice(
			&URL_SAFE_NO_PAD
				.decode(jwe.split('.').next().unwrap())
				.unwrap(),
		)
		.unwrap()
	}

	#[test]
	fn round_trips_to_the_key_it_names() {
		for (crv, alg) in CURVES {
			let (spki, pkcs8) = device_key(alg);
			let jwe = encrypt(&spki, "JWT", b"a.signed.token").unwrap();

			let header = header(&jwe);
			assert_eq!(header["alg"], "ECDH-ES");
			assert_eq!(header["enc"], "A256GCM");
			assert_eq!(header["cty"], "JWT");
			assert_eq!(header["kid"], thumbprint(&spki).unwrap());
			assert_eq!(header["epk"]["crv"], crv.name(), "{crv:?}");
			assert_eq!(jwe.split('.').nth(1), Some(""));

			assert_eq!(
				decrypt(&pkcs8, &jwe).unwrap(),
				("JWT".to_owned(), b"a.signed.token".to_vec())
			);
		}
	}

	#[test]
	fn another_key_cannot_open_it() {
		for (_, alg) in CURVES {
			let (spki, _) = device_key(alg);
			for (_, other_alg) in CURVES {
				let (_, other) = device_key(other_alg);
				let jwe = encrypt(&spki, "JWT", b"x").unwrap();
				assert!(decrypt(&other, &jwe).is_err());
			}
		}
	}

	#[test]
	fn a_tampered_header_does_not_authenticate() {
		let (spki, pkcs8) = device_key(&ECDSA_P384_SHA384_FIXED_SIGNING);
		let jwe = encrypt(&spki, "JWT", b"x").unwrap();
		let (encoded, rest) = jwe.split_once('.').unwrap();
		let mut decoded = header(encoded);
		decoded["cty"] = "other".into();
		let tampered = format!(
			"{}.{rest}",
			URL_SAFE_NO_PAD.encode(serde_json::to_vec(&decoded).unwrap())
		);
		assert!(decrypt(&pkcs8, &tampered).is_err());
	}

	#[test]
	fn a_key_on_another_curve_is_refused() {
		let (mut spki, _) = device_key(&ECDSA_P256_SHA256_FIXED_SIGNING);
		spki[22] = 0x22;
		assert!(encrypt(&spki, "JWT", b"x").is_err());

		let mut p521 = vec![
			0x30, 0x81, 0x9b, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01,
			0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x23, 0x03, 0x81, 0x86, 0x00, 0x04,
		];
		p521.extend([0x01; 132]);
		assert!(encrypt(&p521, "JWT", b"x").is_err());
	}
}
