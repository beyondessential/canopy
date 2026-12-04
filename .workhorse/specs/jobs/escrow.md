---
id: ESC
---

# Recovery escrow

These requirements apply to the recovery escrow: the keys it is encrypted to, the storage it is written to, the content a recovery needs of it, and the proof that a recovery remains possible.

## Terminology

### Escrow

The copy Canopy writes of the state only Canopy holds, from which that state can be recovered without Canopy.

### Recipient

A public key the escrow is encrypted to.

## Borrowed terms

| term | meaning |
| --- | --- |
| age | the file encryption format defined by the [age specification](https://age-encryption.org/v1) |
| post-quantum recipient | age's hybrid ML-KEM-768 and X25519 recipient type, whose public keys begin `age1pq1` |
| classic recipient | age's X25519 recipient type, whose public keys begin `age1` and are not post-quantum |

## The mechanism

Canopy MUST encrypt the escrow to a set of recipients, in the age format.
Canopy MUST NOT hold the private half of any recipient.
Canopy MUST refuse to run without a recipient set.
A recipient set is identified by its public keys.

Canopy MUST accept post-quantum recipients and classic recipients.
Canopy MUST refuse to run with a recipient set that holds both kinds.

> [!NOTE]
> age refuses to encrypt one file to both kinds, as a classic recipient beside post-quantum ones would leave the file no safer than a classic one.
> A set moves from classic to post-quantum by being replaced whole, which the [verification ceremony](#the-verification-ceremony) then proves afresh.

> [!NOTE]
> Canopy can write the escrow and cannot read it back, so a full compromise of Canopy discloses nothing that is held only in the escrow.

Canopy MUST write the escrow to versioned, object-locked storage.
Canopy MUST write the current state on a cadence, to the one object `canopy-recovery/state.age`, each write a new version of that object.
The storage's versioning is the escrow's history.

The state each area escrows is defined by that area's spec.

## Recovery requirements

The private key of any one recipient MUST suffice to decrypt the escrow.

The escrow MUST carry the version of its own shape.
The escrow MUST record the time it was taken.

Where Canopy cannot read a value at the time an escrow is taken, Canopy MUST leave that value out, log it, and write the rest of the escrow.
The escrow MUST name each value it left out.
A group's passphrase keyset that can be read and holds no current passphrase MUST count as left out.
Where one key of a secret cannot be read, the escrow MUST still carry the keys beside it.
The passphrase of a group whose backup configuration is still provisioning (see [BKO](../private-server/backup.md#lifecycle-and-provisioning)) MUST NOT count as left out until the configuration is ten minutes old.

> [!NOTE]
> A reader of the escrow tells a value Canopy could not read from one that never existed by the escrow naming it, and looks for it in an earlier version.

## Keeping the escrow whole

An escrow is whole when it was written with no value left out.

Where an escrow could not be written, or was written with values left out, Canopy MUST raise a [self-alert](../private-server/self-alerts.md) naming the values that are missing.
Canopy MUST register that self-alert's check with a ceiling of warning.
That self-alert MUST recover on the next escrow written whole.

While the escrow is not whole, Canopy MUST retry it hourly, without waiting out its cadence.
Once an escrow has been rewritten three times running with the same values left out, Canopy MUST return to its cadence until the values left out change.
Canopy MUST keep retrying hourly an escrow that could not be written.

> [!NOTE]
> Each write is a new version that stays until its retention expires, so retrying an escrow that keeps leaving out the same values only accumulates versions.
> An escrow that could not be written adds no version.
> An earlier version still holds a value a later one left out, but only until that version's retention expires, so a value that stays unreadable is one whose last escrowed copy is running out.

## The verification ceremony

Canopy MUST offer an administrator a ceremony that proves a recipient's private key is still held.
In the ceremony Canopy MUST issue a challenge, which the administrator answers using a recipient's private key.
Canopy MUST record a proof for each challenge answered correctly.
The ceremony MUST NOT bring any part of a private key to Canopy.

A proof MUST name the recipient set it was made against.
A proof made against one recipient set MUST NOT count as a proof of another.
The operator interface MUST present the time since the last successful proof.
The operator interface MUST present whether the current recipient set is post-quantum.
Where a recipient set is configured but cannot be read, the operator interface MUST present why.
Canopy MUST NOT raise an alert for a recipient set of classic recipients.
