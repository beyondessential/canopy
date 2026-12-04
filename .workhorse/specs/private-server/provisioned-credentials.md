---
id: DPK
---

# Operator-provisioned device credentials

These requirements apply to the enrolled key credentials Canopy mints at an administrator's request for a principal the administrator chooses: the principal a credential is provisioned for, the single delivery of its private key, and the key material Canopy keeps.

## Borrowed terms

| term | meaning |
| --- | --- |
| age | the file encryption format defined by the [age specification](https://age-encryption.org/v1), here with its scrypt recipient, which encrypts to a passphrase |
| PKCS#8 | the private key syntax defined by [RFC 5958](https://www.rfc-editor.org/rfc/rfc5958), here in the PEM encoding of [RFC 7468](https://www.rfc-editor.org/rfc/rfc7468) |
| subject public key info | the public key and its algorithm as an X.509 certificate carries them, defined by [RFC 5280](https://www.rfc-editor.org/rfc/rfc5280) |

## Provisioning

Canopy MUST NOT provision a credential other than at an administrator's request.
Canopy MUST offer to provision a credential for a [principal](access/overview.md#principal) of the service or CI workflow kind, and for a machine principal.

On provisioning, Canopy MUST generate a new elliptic-curve P-384 keypair and MUST record its public key as an [active key](device-trust.md#active-key) of the principal.
Canopy MUST hold the public key as the subject public key info that mutual TLS authentication matches (see [DTR](device-trust.md#authentication)).
Canopy MUST accept the credential for authentication from the moment it is provisioned, with no further step.

Provisioning a credential MUST NOT deactivate any key the principal already holds.
Canopy MUST offer an administrator the naming and the deactivation of each key of a principal.

## Delivery of the private key

Canopy MUST return the private key once, in the response to the provisioning request, and MUST NOT offer it again.

Canopy MUST deliver the private key as PKCS#8 in PEM form, encrypted to a passphrase as an age file.
Canopy MUST generate a new passphrase for each provisioning, and MUST return it with the encrypted file.
The passphrase MUST be four words drawn at random from a word list of at least 7,000 words, joined by hyphens.
The word list MUST NOT hold a word containing a hyphen.

> [!NOTE]
> The encrypted file can be attacked offline for as long as anyone keeps it, so its strength is the passphrase's alone: four words from a list that size carry about 51 bits.
> A word containing a hyphen would make the boundaries between words ambiguous to the operator typing the passphrase in.

The response MUST also carry the principal's identifier and a fingerprint of the public key.

## Non-retention of the private key

Canopy MUST NOT persist the private key to storage.
Canopy MUST NOT write the private key to a log.
Canopy MUST NOT hold the private key beyond the provisioning request that generated it.
