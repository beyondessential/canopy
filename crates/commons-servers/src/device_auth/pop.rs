//! Proof-of-possession verification for enrollment. The device signs a
//! server-issued challenge transcript with the private key behind the
//! certificate it presents; we verify that signature against the public key in
//! the presented `SubjectPublicKeyInfo`. This gives the application layer
//! cryptographic proof the caller holds the private key, independent of the
//! terminating proxy.
//!
//! An ECDSA signature (ASN.1 DER) by a P-256 key with SHA-256, or by a P-384 key
//! with SHA-384, is accepted; a key on any other curve, or of any other kind, is
//! refused. Every failure collapses to the opaque `EnrollmentFailed` so the
//! endpoint reveals nothing.
// spec: DTR#enrolment

use commons_errors::{AppError, Result};
use ring::signature;
use x509_parser::oid_registry::{OID_EC_P256, OID_KEY_TYPE_EC_PUBLIC_KEY, OID_NIST_EC_P384};
use x509_parser::prelude::*;

/// Verify an ECDSA signature (ASN.1 DER) over `message` against the public key
/// contained in `spki_der` (a DER-encoded SubjectPublicKeyInfo), with the hash
/// its curve pairs with: SHA-256 for P-256, SHA-384 for P-384.
pub fn verify_pop(spki_der: &[u8], message: &[u8], signature_bytes: &[u8]) -> Result<()> {
	let (_, spki) =
		SubjectPublicKeyInfo::from_der(spki_der).map_err(|_| AppError::EnrollmentFailed)?;

	if spki.algorithm.algorithm != OID_KEY_TYPE_EC_PUBLIC_KEY {
		return Err(AppError::EnrollmentFailed);
	}
	let curve = spki
		.algorithm
		.parameters
		.as_ref()
		.and_then(|params| params.as_oid().ok())
		.ok_or(AppError::EnrollmentFailed)?;
	let algorithm = if curve == OID_EC_P256 {
		&signature::ECDSA_P256_SHA256_ASN1
	} else if curve == OID_NIST_EC_P384 {
		&signature::ECDSA_P384_SHA384_ASN1
	} else {
		return Err(AppError::EnrollmentFailed);
	};

	signature::UnparsedPublicKey::new(algorithm, &*spki.subject_public_key.data)
		.verify(message, signature_bytes)
		.map_err(|_| AppError::EnrollmentFailed)
}

#[cfg(test)]
mod tests {
	use rcgen::{KeyPair, PKCS_ECDSA_P256_SHA256, PKCS_ECDSA_P384_SHA384, PublicKeyData};
	use ring::{
		rand::SystemRandom,
		signature::{
			ECDSA_P256_SHA256_ASN1_SIGNING, ECDSA_P384_SHA256_ASN1, ECDSA_P384_SHA384_ASN1_SIGNING,
			EcdsaKeyPair, EcdsaSigningAlgorithm,
		},
	};

	use super::*;

	const MESSAGE: &[u8] = b"transcript";

	/// A key on `curve`, its SPKI, and its signature over [`MESSAGE`] with
	/// `signing`.
	fn signed(
		curve: &'static rcgen::SignatureAlgorithm,
		signing: &'static EcdsaSigningAlgorithm,
	) -> (Vec<u8>, Vec<u8>) {
		let key = KeyPair::generate_for(curve).unwrap();
		let rng = SystemRandom::new();
		let pair = EcdsaKeyPair::from_pkcs8(signing, &key.serialize_der(), &rng).unwrap();
		let signature = pair.sign(&rng, MESSAGE).unwrap().as_ref().to_vec();
		(key.subject_public_key_info(), signature)
	}

	#[test]
	fn p256_with_sha256_verifies() {
		let (spki, signature) = signed(&PKCS_ECDSA_P256_SHA256, &ECDSA_P256_SHA256_ASN1_SIGNING);
		verify_pop(&spki, MESSAGE, &signature).unwrap();
	}

	#[test]
	fn p384_with_sha384_verifies() {
		let (spki, signature) = signed(&PKCS_ECDSA_P384_SHA384, &ECDSA_P384_SHA384_ASN1_SIGNING);
		verify_pop(&spki, MESSAGE, &signature).unwrap();
	}

	#[test]
	fn p384_with_sha256_is_refused() {
		use p384::{
			ecdsa::{Signature, SigningKey, signature::hazmat::PrehashSigner},
			pkcs8::DecodePrivateKey,
		};

		let key = KeyPair::generate_for(&PKCS_ECDSA_P384_SHA384).unwrap();
		let spki = key.subject_public_key_info();
		let prehash = ring::digest::digest(&ring::digest::SHA256, MESSAGE);
		let signature: Signature = SigningKey::from_pkcs8_der(&key.serialize_der())
			.unwrap()
			.sign_prehash(prehash.as_ref())
			.unwrap();
		let signature = signature.to_der();
		signature::UnparsedPublicKey::new(
			&ECDSA_P384_SHA256_ASN1,
			&spki[spki.len() - 97..],
		)
		.verify(MESSAGE, signature.as_bytes())
		.expect("the signature is a valid P-384 signature over SHA-256");
		assert!(verify_pop(&spki, MESSAGE, signature.as_bytes()).is_err());
	}

	#[test]
	fn another_message_is_refused() {
		let (spki, signature) = signed(&PKCS_ECDSA_P384_SHA384, &ECDSA_P384_SHA384_ASN1_SIGNING);
		assert!(verify_pop(&spki, b"other", &signature).is_err());
	}

	/// The P-521 header ahead of a point of the right length: refused for its
	/// curve, whatever is signed.
	#[test]
	fn p521_is_refused() {
		let mut spki = vec![
			0x30, 0x81, 0x9b, 0x30, 0x10, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01,
			0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x23, 0x03, 0x81, 0x86, 0x00, 0x04,
		];
		spki.extend([0x01; 132]);
		assert!(SubjectPublicKeyInfo::from_der(&spki).is_ok());
		let (_, signature) = signed(&PKCS_ECDSA_P384_SHA384, &ECDSA_P384_SHA384_ASN1_SIGNING);
		assert!(verify_pop(&spki, MESSAGE, &signature).is_err());
	}

	#[test]
	fn another_kind_of_key_is_refused() {
		let key = KeyPair::generate_for(&rcgen::PKCS_ED25519).unwrap();
		let (_, signature) = signed(&PKCS_ECDSA_P384_SHA384, &ECDSA_P384_SHA384_ASN1_SIGNING);
		assert!(verify_pop(&key.subject_public_key_info(), MESSAGE, &signature).is_err());
	}
}
