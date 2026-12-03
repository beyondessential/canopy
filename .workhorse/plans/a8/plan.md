# A8: default elliptic-curve keys to P-384

Canopy never generates the key behind a Let's Encrypt certificate: applications send a CSR and Canopy already certifies any elliptic curve.
bestool and seedling are moving their own defaults to P-384 separately; Canopy's part is to mint P-384 where it mints keys and to accept P-384 wherever their keys arrive.

## Sites

- [ ] Provisioned device keys (`device_auth/keygen.rs`): mint P-384 (DPK).
- [ ] Enrolment proof of possession (`device_auth/pop.rs`): verify P-256/SHA-256 and P-384/SHA-384, refuse anything else (DTR).
- [ ] Enrolment request doc (`public-server/src/enrollment.rs` signature field): drop "P-256"; then `just gen-openapi && just gen-api` (description only, not a semver break).
- [ ] Identity signing (`oidc` keyring, `jwt.rs`, `jwk.rs`, `der.rs`, discovery): ES384 with key-service `ECC_NIST_P384` keys; local keys P-384; JWK `crv` P-384; DER-to-JOSE for 48-byte coordinates; refuse and self-alert on a non-P-384 configured key (IDP, IDT, TSI).
- [ ] Sign-in encryption (`oidc/jwe.rs`, `jwk.rs` thumbprint): ECDH-ES on the recipient key's curve, P-256 or P-384 (TSI#encryption). Concat KDF stays one SHA-256 round for A256GCM.
- [ ] Dev tool `bin/identity.rs`, test fixtures (`commons-tests`, `relay`, `relay-protocol`, private/public-server tests, `identity-discovery` tests, e2e `device-keys.spec.ts`), fake CA in `acme.rs`: P-384.

## Notes

- Identity signing switches outright to ES384, with no ES256 overlap: the identity provider has no real relying parties yet. Instances with P-256 key-service keys configured need new P-384 keys (a key service cannot change a key's curve).
- Existing P-256 device keys stay active; nothing forces rotation.
- Relying parties (machine agent, Tamanu) must verify ES384 and decrypt P-384 ECDH-ES; that work sits in their repos.
