---
id: DTR
---

# Device trust model

These requirements apply to the devices Canopy records: how a device comes to exist, how it authenticates, and how its access is revoked.

## Terminology

### Device

A [principal](access/overview.md#principal) that authenticates to the device API.

### Identity

The enrolled keys, tailnet node and tailnet tags a device authenticates by, each a [credential](access/overview.md#credential) of the device.

### Active key

An enrolled key credential that is not revoked.

## Borrowed terms

| term | meaning |
| --- | --- |
| age | the file encryption format defined by the [age specification](https://age-encryption.org/v1), here with its scrypt recipient, which encrypts to a passphrase |
| subject public key info | the public key and its algorithm as an X.509 certificate carries them, defined by [RFC 5280](https://www.rfc-editor.org/rfc/rfc5280), here in its DER encoding |
| TLS exporter | the keying material exported from a TLS connection for channel binding, defined by [RFC 9266](https://www.rfc-editor.org/rfc/rfc9266) |

## Permissions

A device's access is decided by its effective permissions, as for any principal (see [ACC](access/overview.md#requests)).
Each endpoint of the device API names the permission it requires.

The machine a device belongs to is governed by [FLT](../servers/overview.md#cardinality), and the resolution of that machine for a request by [FLT](../servers/overview.md#machine-resolution).
A device bound to a machine is that machine's principal, a principal of the machine kind (see [ACC](access/overview.md#bound-principal)).

## Device creation

Canopy MUST NOT create a machine principal other than by [enrolment](#enrolment) or by [tailnet attachment](#tailnet-attachment).
A principal of another kind comes to authenticate to the device API by an administrator adding a credential to it (see [ACC](access/overview.md#credentials) and [DPK](provisioned-credentials.md)).
Canopy MUST NOT create a device in authenticating a request.

## Enrolment

Enrolment binds a device to a machine at the request of the [machine agent](../overview.md#machine-agent) on that machine.

Canopy MUST NOT enrol a machine unless the machine agent presents the machine's current enrolment ticket (see [FLT](../servers/overview.md#machine-creation)) and proves possession of the private key whose public key it enrols.
Canopy MUST NOT accept an enrolment ticket for more than one enrolment.
Canopy MUST refuse to enrol an archived machine.
Canopy MUST refuse to enrol a key that is an active key of a device belonging to another live machine.

An enrolment MUST leave the machine with a machine principal bound to it that holds the enrolled key as an active key.
Where the machine's device holds no active key, the enrolment MUST add the enrolled key to that device.
Where the machine's device holds a different active key, the enrolment MUST revoke that device and MUST bind another device to the machine in its place.

Canopy MUST audit each enrolment (see [AUD](../platform/audit-log.md#actors)).

### Enrolment ticket

Canopy MUST refuse to issue an enrolment ticket for an archived machine.
An enrolment ticket MUST carry the machine's identifier, the address of the device API and a secret, encrypted to a passphrase as an age file.
Canopy MUST generate a new passphrase for each ticket, and MUST return it with the ticket.
The passphrase MUST be four words drawn at random from a word list of at least 7,000 words, joined by hyphens.
The word list MUST NOT hold a word containing a hyphen.
An enrolment ticket MUST expire seven days after it is issued.

> [!NOTE]
> A ticket's secret can be attacked offline until the ticket expires, so its strength is the passphrase's alone: four words from a list that size carry about 51 bits.
> A word containing a hyphen would make the boundaries between words ambiguous to the operator typing the passphrase in.

Canopy MUST offer an administrator the revocation of a machine's outstanding enrolment ticket.
The operator interface MUST present when a machine enrolled and, while a ticket for it is outstanding, when that ticket was issued and when it expires.
Canopy MUST NOT present the ticket's secret other than in the response that issues it.

### Enrolment exchange

A machine agent enrols in two requests to the device API: it obtains a challenge with `POST /register/begin`, and completes the enrolment with `POST /register/complete`.

`POST /register/begin` takes a JSON object:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `server_id` | string (UUID) | yes | the identifier of the machine to enrol |
| `token` | string | yes | the secret the enrolment ticket carries |
| `spki` | string | on the tailnet path | the subject public key info of the key to enrol, in standard base64 |

Canopy answers it with a JSON object:

| member | type | meaning |
| --- | --- | --- |
| `nonce` | string | a 32-byte challenge, in standard base64 |
| `channel_binding_required` | boolean | whether the signed transcript carries the TLS exporter of the connection |

`POST /register/complete` takes a JSON object:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `server_id` | string (UUID) | yes | the identifier of the machine being enrolled, as sent to begin |
| `nonce` | string | yes | the challenge begin returned |
| `signature` | string | yes | an ECDSA signature over the transcript by the key being enrolled, DER-encoded, in standard base64 |
| `spki` | string | on the tailnet path | the subject public key info sent to begin |

Canopy answers a completed enrolment with a JSON object carrying `server_id`, the machine enrolled, and `device_id`, the device the machine agent authenticates as from then on.

Canopy MUST accept a signature by a P-256 key with SHA-256, and by a P-384 key with SHA-384.
Canopy MUST refuse to enrol a key on any other curve, or of any other kind.

On the internet-facing path, Canopy MUST take the key to enrol from the client certificate presented over mutual TLS, and MUST ignore `spki`.
On the tailnet path, Canopy MUST take the key to enrol from `spki`.
Canopy MUST check the ticket's secret at begin, and MUST spend it only on a completed enrolment.
Canopy MUST bind the challenge to the machine, the ticket and the key, and MUST refuse a completion that names another machine or key.
A challenge MUST expire five minutes after it is issued, and MUST be spent by the first completion that presents it, whether or not that completion succeeds.
The transcript is the challenge, the sixteen bytes of the machine's identifier and the subject public key info, followed by the connection's TLS exporter where `channel_binding_required` is true.
Canopy MUST require channel binding on the internet-facing path where it is configured with the header carrying the TLS exporter, and MUST NOT require it on the tailnet path.

Canopy MUST refuse, with status 429, more than sixty enrolment requests a minute from one source address, and more than twenty a minute for one machine.
Canopy MUST refuse every other failed enrolment request with status 403, and MUST NOT say which check failed.

## Tailnet attachment

Tailnet attachment gives a device the tailnet identity of a tailnet node an administrator names.
A device's tailnet identity is its tailnet node credential (see [ACC](access/overview.md#credentials)).
A device holds at most one tailnet identity, which names one tailnet node.
A tailnet identity MUST be held by at most one device.

Canopy MUST NOT attach a tailnet identity other than at an administrator's request.
Canopy MUST refuse an attachment that names no node on the tailnet.
Canopy MUST refuse to attach to a device a tailnet identity that another device holds.

Attaching a tailnet node to a machine MUST bind to the machine the device that holds the node's tailnet identity.
Where no device holds it, Canopy MUST create a machine principal that holds it as a tailnet node credential, and MUST bind that principal to the machine.
Canopy MUST refuse to attach a tailnet node to a machine where the device holding the node's tailnet identity belongs to another live machine.
Where the machine already has another device, the attachment MUST revoke that device, as [enrolment](#enrolment) does.

## Device administration

Canopy MUST offer an administrator the addition of a public key to a device as an active key, given as subject public key info in PEM or in standard base64.
Canopy MUST refuse a key that does not read as subject public key info.
Canopy MUST offer an administrator the reactivation of a device's deactivated key, and a reactivated key MUST authenticate from that moment.

Canopy MUST offer an administrator the merging of one device into another.
A merge MUST move to the remaining device the merged device's keys, connections, tailnet identity and machine, and every record naming the merged device, and MUST then remove the merged device.
The remaining device MUST keep its holdings, and MUST NOT gain the merged device's.
Canopy MUST refuse to merge a device into itself.
Canopy MUST refuse a merge where both devices hold a tailnet identity, or where both belong to a machine.
Canopy MUST refuse a merge that would bind a principal of any kind other than machine to a machine.

> [!NOTE]
> A merge reconciles a device Canopy created on tailnet attachment with the device the same machine authenticates as by its own key.

## Authentication

Canopy MUST authenticate a request as a device by the device's [identity](#identity), by the means the path the request arrives on fixes.
On the internet-facing path, Canopy MUST authenticate a request that presents a client certificate over mutual TLS as the device that holds the certificate's public key as an active key.
On the internet-facing path, Canopy MUST authenticate a request that presents no client certificate, and presents a GitHub Actions identity token as a bearer token, as the principal whose GitHub Actions claim credential it meets (see [ACC](access/overview.md#github-actions-claim)).
On the tailnet path, Canopy MUST authenticate a request as the device whose tailnet node credential names the calling tailnet node, or whose tailnet tag credential names a tag the calling node carries.

Canopy MUST refuse a request that authenticates as no device, or as more than one (see [ACC](access/overview.md#requests)).
Canopy MUST refuse a request whose device's effective permissions do not hold the permission the endpoint requires.

## Revocation

A device is revoked once none of its keys is active and it holds no tailnet identity and no live tailnet tag credential.
Canopy MUST offer an administrator the deactivation of a device's keys and the detachment of its tailnet identity.
Canopy MUST keep a revoked device and its holdings.

Archiving a machine MUST revoke its device and MUST unbind that device from the machine.
Archiving an application MUST NOT revoke a device.
