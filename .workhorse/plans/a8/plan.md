# A8: default elliptic-curve keys to P-384

Canopy never generates the key behind a Let's Encrypt certificate: applications send a CSR and Canopy already certifies any elliptic curve.
bestool and seedling are moving their own defaults to P-384 separately. Canopy's part is to mint P-384 where it mints keys, sign identity tokens with ES384, and accept P-384 wherever device keys arrive.

## Notes

- Identity signing switches outright to ES384, with no ES256 overlap: the identity provider has no real relying parties yet. Instances with P-256 key-service keys configured need new P-384 keys (a key service cannot change a key's curve).
- Existing P-256 device keys stay active; nothing forces rotation. Device-key paths (JWE recipient, enrolment) take both curves; signing keys take P-384 only.
- Relying parties (machine agent, Tamanu) must verify ES384 and decrypt P-384 ECDH-ES; that work sits in their repos.
- A configured signing key on the wrong curve is a distinct keyring state, not "unread": it is never published or signed with, never falls back to a kid recorded from an earlier read, and the self-alert names it as such.

## oidc crate

- [x] `jwk.rs`: a `Curve` enum (P-256, P-384) carried by `PublicJwk`. `from_point` picks the curve from the uncompressed point's length (65 or 97 bytes); `from_spki_der` matches the `prime256v1` and `secp384r1` SPKI prefixes. `crv`, `alg` (ES256/ES384) and the RFC 7638 thumbprint's canonical `crv` follow the curve. Expose `curve()` for callers.
- [x] `lib.rs`: replace `Error::NotP256` with `UnsupportedKey(String)` (neither curve) and `NotP384(String)` (a signing key on another curve); update messages.
- [x] `der.rs`: `ecdsa_der_to_jose` produces the P-384 JOSE form (two 48-byte scalars, `[u8; 96]`); fix the doc comments. Short-form lengths still suffice (a P-384 signature body is under 128 bytes).
- [x] `keyring.rs`: local keys use `ECDSA_P384_SHA384_FIXED_SIGNING`; `local_from_pkcs8` refuses a non-P-384 key; key service reads require `KeySpec::EccNistP384` (else `NotP384`) and sign with `SigningAlgorithmSpec::EcdsaSha384` over a SHA-384 digest; `sign` returns `[u8; 96]`.
- [x] `keyring.rs`: `Keyring::keys()` returns a per-key status (`Read(SigningKey)`, `Unread`, `WrongCurve`) in place of `Option<SigningKey>`. A wrong-curve key is retried on the same `RETRY` cadence, since a key reference such as an alias can be repointed.
- [x] `jwt.rs`: header `alg` ES384; tests verify with `ECDSA_P384_SHA384_FIXED`.
- [x] `discovery.rs`: `id_token_signing_alg_values_supported` is `["ES384"]`.
- [x] `jwe.rs`: `encrypt` agrees with `ECDH_P256` or `ECDH_P384` by the recipient's curve, and the `epk` header's `crv` matches. The Concat KDF stays one SHA-256 round (A256GCM's 256 bits). `point()` decodes per curve.
- [x] `jwe.rs` `decrypt`: open with a P-256 or P-384 PKCS#8 key, picking the curve from the key. Add `p384` (via `cargo add`, same features as `p256`) as an optional dependency under `decrypt` and as a dev-dependency.
- [x] Unit tests: JWK round trip and thumbprint for P-384; other curves refused; DER-to-JOSE at 48-byte width (sign byte, short integers, over-long refused); JWE round trip to a P-256 and a P-384 key, a P-521 key refused; local key and `local_from_pkcs8` refuse P-256.

## Identity provider consumers

- [x] Regenerate `crates/commons-tests/src/fixtures/identity-key.p8` as a P-384 PKCS#8 key ring can read (with the public key embedded).
- [x] `identity-discovery/src/lib.rs`: `jwks` publishes `Read` keys only; test expects ES384.
- [x] `commons-servers/src/identity_signing.rs`: treat `WrongCurve` as unable to sign with that key.
- [x] `jobs/src/identity.rs`: map key statuses; a wrong-curve key goes into a new `KeysConfigured.wrong_curve` list and never takes its kid from `IdentityKey::by_ref`.
- [x] `database/src/identity.rs`: `ConfiguredKey.not_p384` and `CannotSign::NotP384`, so a wrong-curve key that would sign is reported as not P-384 rather than unreadable. Signing still places a key that signed before it moved off P-384 by reference, so a newer P-384 key takes over once matured instead of signing being stuck as unconfigured.
- [x] `database/src/self_alerts.rs`: `identity_discovery_finding` warns naming each wrong-curve key ("configured but not a P-384 key: …"), carried in the detail as `keys_not_p384`. Unit test beside the existing finding tests.
- [x] `private-web/src/routes/SelfAlerts.tsx` `NamedKeys`: a chip per `keys_not_p384` entry ("not P-384"); extend `e2e/self-alerts.spec.ts` to seed and show it.
- [x] `public-server/tests/it/identity.rs` and `private-server/tests/it/tamanu_sign_in.rs`: verify ES384 with the P-384 fixture key.

## Device keys

- [x] `commons-servers/src/device_auth/keygen.rs`: mint with `PKCS_ECDSA_P384_SHA384`; doc comments. Assert the minted SPKI is P-384 in `private-server/tests/it/provision_credential.rs`, where the provisioned key is read back.
- [x] `commons-servers/src/device_auth/pop.rs`: read the SPKI's named curve and verify with `ECDSA_P256_SHA256_ASN1` or `ECDSA_P384_SHA384_ASN1`; any other curve or key kind is `EnrollmentFailed`. Module doc updated. Unit tests: P-384/SHA-384 verifies, P-384 signed with SHA-256 refused, P-521 refused.
- [x] `public-server/src/enrollment.rs`: the `signature` field's doc no longer names P-256; run `just gen-openapi && just gen-api` and commit the document and client.
- [x] `public-server/tests/it/machine_enrollment.rs`: enrol a machine with a P-384 key on both the internet-facing and tailnet paths, keeping the existing P-256 cases.
- [x] `private-server/tests/it/tamanu_sign_in.rs`: sign in to a Tamanu whose device last authenticated with a P-384 key, and open the token with it, beside the P-256 case.

## Certificate key replacement (CRT#key-replacement)

- [x] Migration (`just migration certificate-key-retirement`): `application_certificates.retired_at`, backfilled for every row whose name has a row created later with a certificate issued, so existing multi-key names retire their older keys on deploy.
- [x] `database/src/application_certificates.rs`: a `KeyStrength` reading of the stored CSR's SPKI (EC curve bits, RSA modulus bits); `should_replace_key(now)` true for a weak key from `min(issued_at + lifetime/2, renew_after)`.
- [x] `record_issued`: in the same transaction, set `retired_at` on every other row for the name created before this one, clear their pending state, leave `revoked_at` alone.
- [x] `start_renewals` and `claim_due`: skip retired rows. `request`: after the compromised-key check, refuse a retired (name, key) with a new `AppError::CertificateKeyRetired` (409, `certificate-key-retired`), never restarting its order. Add the `ERRORS.md` entry ("Certificate key retired").
- [x] Ordering: when opening a new order for a name whose other key's certificate is current, pass that certificate as `replaces` (`acme.rs` already does this for renewals; extend the order call so a new key's first order can carry it).
- [x] `certificate_alerts.rs` (and the held-certificates query feeding `certificate-expiry`): leave out retired rows.
- [x] `public-server/src/names.rs` certificate response: add `key_should_be_replaced`.
- [ ] `just gen-openapi && just gen-api` for the public response and the private `CertificateView.retired_at`, commit both (`just typecheck` fails until then).
- [x] Operator UI: wherever an application's certificates are listed, show a retired certificate as retired rather than as expiring; check `private-web` and the private API's certificate listing, with e2e coverage.
- [x] Tests: weak-key thresholds (P-256 and RSA 2048 weak; P-384, P-521, RSA 3072 not); the flag false before half-life, true from half-life, true from an early renewal point; a new key's issuance retires the older key, not a key first seen later; a retired key's request is a 409 with the problem type and opens no order; retired certificates neither renew nor count in `certificate-expiry`; the new key's order carries `replaces`.

## Dev tool, fake authority and fixtures

- [x] `commons-servers/src/bin/identity.rs`: P-384.
- [x] `commons-servers/src/acme.rs` `self_signed`: P-384.
- [x] `commons-tests/src/server.rs` (`make_certificate`, `make_signing_certificate`), `relay/src/config.rs` tests, `relay-protocol/tests/handshake.rs`: P-384. The `make_signing_certificate` signer moves to `ECDSA_P384_SHA384_ASN1_SIGNING`, so the enrolment tests that sign with it exercise P-384 by default.
- [x] `private-web/e2e/device-keys.spec.ts`: keep the P-256 add-from-key fixture (an outside key on the older curve is still accepted), fix its comment if needed.

## Finish

- [ ] `just check`, `cargo fmt`, `just typecheck`; targeted `just test -p oidc`, `-p commons-servers`, `-p database <identity>`, `-p jobs identity`, `-p public-server enrollment identity`, `-p private-server tamanu_sign_in device_keys`; targeted e2e for self-alerts.
- [ ] `grep -rn "P256\|P-256\|ES256"` over `crates`, `private-web/src` and `private-web/e2e`: what remains is deliberate (device-key acceptance of P-256 and its tests).
- [ ] Set the PR title.
