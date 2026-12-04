---
id: ART
---

# Version artifacts

These requirements apply to the files Canopy records or holds for a version, the callers each is offered to, and their registration and integrity.

## Terminology

### Artifact

A file published for a version, such as an installer, a package, a set of migrations or a manifest.

### Range artifact

An artifact belonging to every version a version range matches.

### Unscoped artifact

An artifact belonging to no group.

### Group-scoped artifact

An artifact belonging to one group, and optionally to one of that group's environments.

### Held artifact

An artifact whose bytes Canopy holds.

## Borrowed terms

| term | meaning |
| --- | --- |
| version | a version as defined by [Semantic Versioning 2.0.0](https://semver.org/spec/v2.0.0.html) |
| version range | a range of versions in the syntax of [npm's semver](https://github.com/npm/node-semver#ranges), such as `2.10.x` or `^2.10.0` |
| digest | a digest in the format of [Subresource Integrity](https://www.w3.org/TR/SRI/) |
| SHA-256 | the hash function of [FIPS 180-4](https://csrc.nist.gov/pubs/fips/180-4/upd1/final) |

## Versions and scopes

An artifact MUST belong either to one exact version or to one version range, and never to both.
An artifact MUST carry a type and a platform.
A version's artifacts are those belonging to it exactly and every range artifact whose range matches it.
Canopy MUST treat a version range it cannot parse as matching no version.

An unscoped artifact is for every group.
A group-scoped artifact is for its group alone.
A group-scoped artifact MAY name one of its group's environments, and one that does is for that environment alone (see [GRP](../servers/groups.md#environments)).
An unscoped artifact MUST NOT name an environment.

## Artifact storage

An unscoped artifact MUST rest at a location Canopy records and does not hold, which the caller it is offered to reads for itself.
Canopy MUST refuse an unscoped registration whose location is blank, and MUST record a location without surrounding space.

A group-scoped artifact MUST be a held artifact, its bytes carried to Canopy by the registration that publishes it.
Canopy MUST NOT issue a publisher a credential to any store.
Canopy MUST refuse to hold an artifact larger than 32 MiB, and MUST refuse a group-scoped registration carrying no bytes.

Canopy MUST hold artifacts' bytes in storage of its own, apart from any group's backup repository (see [BAK](../public-server/backup.md)).
Canopy MUST NOT expose to any caller where it stores an artifact's bytes.

> [!NOTE]
> A held artifact is kept under the retention, access and cost basis of an artifact, which a group's backup repository does not have.

Canopy MUST hold a held artifact's bytes for as long as the artifact is registered.
Canopy MUST drop a held artifact's bytes when the artifact is deregistered.
Canopy MUST drop bytes that no registered artifact reaches, such as those a failed registration or deregistration leaves.
Canopy MUST NOT drop the bytes of a registered artifact on account of their age.

Canopy MUST offer a held artifact and an unscoped artifact to a caller in the same shape, each with one URL to fetch it from.
The URL of a held artifact MUST be Canopy's download address, `GET /versions/{version}/artifacts/{artifact_id}/download`.
Canopy MUST serve a held artifact's bytes only to a caller within the artifact's scope (see [Caller scope](#caller-scope)), whether or not specificity passes it over for that caller.
Canopy MUST answer for a held artifact whose bytes it cannot produce exactly as it answers for an artifact that does not exist, or that the caller is not within the scope of.
Canopy MUST serve a held artifact's bytes as an attachment with the media type its registration carried, or `application/octet-stream` where it carried none, and MUST forbid the reader to sniff another media type.

## Offered artifacts

Canopy MUST offer a version's artifacts at `GET /versions/{version}/artifacts`, where `{version}` is an exact version or a version range.
Canopy MUST answer an exact version for itself, where that version is published.
Canopy MUST answer a version range for the latest published version it matches that no known issue covers.

Canopy MUST offer a caller one artifact per type and platform, chosen from the artifacts within the caller's scope: the unscoped artifacts, the artifacts of the caller's group that name no environment, and the artifacts of the caller's environment.
Where several are within the caller's scope, Canopy MUST offer the most specific, judged in this order:

1. an artifact of the caller's environment over one of its group, and one of its group over an unscoped artifact;
2. within one scope, an artifact of the exact version over a range artifact;
3. between two range artifacts, the one whose range matches a subset of the other's versions;
4. between two range artifacts neither of whose ranges contains the other's, a range beginning `^`, then one beginning `~`, then one ending `.x`, then any other.

The answer is an array of artifacts, each a JSON object of these fields:

| field | type | meaning |
| --- | --- | --- |
| `id` | UUID | the artifact's identifier |
| `version_id` | UUID or null | the exact version it belongs to, null for a range artifact |
| `version_range_pattern` | string or null | the version range it belongs to, null for an artifact of an exact version |
| `artifact_type` | string | its type |
| `platform` | string | its platform |
| `download_url` | string | the URL to fetch it from |
| `digest` | string or null | its digest, null where none is recorded |
| `device_id` | UUID or null | the device that registered it, null where an administrator registered it |

Canopy MUST offer any operator, through the operator interface, every artifact of a version, whatever its group and environment, including the artifacts specificity passes over.

## Caller scope

A caller authenticated as a device that belongs to a machine is within the scope of that machine's group, where the machine has one, and of that machine's environment, where the machine is ranked.
Canopy MUST NOT take a caller's group or environment from the request.
A caller whose machine is in a group and is not ranked MUST be offered the group's artifacts that name no environment, and none that name one.
A read authenticated as no device, or as a device that belongs to no machine in a group, MUST be answered with the unscoped artifacts alone.

Canopy MUST answer a caller that names a group-scoped artifact it is not within the scope of exactly as it answers for an artifact that does not exist.

Canopy MUST NOT offer an artifact of type `reports` to any caller of the device API.
Canopy MUST serve the bytes of an artifact of type `reports` to an administrator alone (see [RPT](../public-server/reporting-schemas.md)).

## Registration

Canopy MUST offer the registration of an unscoped artifact and of a group-scoped artifact as separate operations of the device API.

An unscoped registration is `POST /artifacts/{version}/{artifact_type}/{platform}`, where `{version}` is an exact version or a version range.
Its body is the artifact's location as plain text, and it takes these query parameters:

| parameter | type | required | meaning |
| --- | --- | --- | --- |
| `digest` | string | no | the digest of the bytes at the location |
| `group` | UUID | no | a group, which Canopy refuses |

Canopy MUST refuse an unscoped registration that names a group.
Canopy MUST refuse an unscoped registration whose `{version}` is neither a version nor a version range.
Where an unscoped registration names an exact version Canopy does not hold, Canopy MUST create that version as an unpublished draft.

A group-scoped registration is `POST /artifacts/groups/{group}/{rank}/{version}/{artifact_type}/{platform}`, where `{rank}` names the environment and `{version}` an exact version Canopy holds.
Its body is the artifact's bytes, and it takes this query parameter:

| parameter | type | required | meaning |
| --- | --- | --- | --- |
| `run` | UUID | no | the run that produced the artifact |

Canopy MUST refuse a group-scoped registration through the device API that names a version range, or a version Canopy does not hold.
Canopy MUST refuse a group-scoped registration that names an environment its group does not have.
Canopy MUST refuse a registration naming a run that is recorded for another restore consumer or another group.
Canopy MUST answer a registration with the artifact, in the shape [Offered artifacts](#offered-artifacts) gives.

> [!NOTE]
> An artifact derived from one environment's data and registered without naming the environment would be offered to every environment of its group.

Canopy MUST offer an administrator, through the operator interface, the registration of an unscoped artifact of an exact version and of a group-scoped artifact.
An administrator's group-scoped registration MAY leave out the environment, and an artifact registered so is for every environment of its group.

A principal holding Write on artifacts (see [ACCROL](../private-server/access/roles.md#the-catalogue)) MUST be authorised for unscoped registrations.
A component that produces a group-scoped artifact MUST be authorised to register it for that group under an authorisation defined with that artifact (see [RPT](../public-server/reporting-schemas.md#the-build-contract)), and for no other group.
A principal holding Write on artifacts and Write on reporting schemas MUST be authorised for both registrations, for every group.
Canopy MUST refuse a registration naming a group the caller is not authorised for, in the same way whether or not the group exists.

A registration MUST replace any artifact already registered for the same version or version range, type, platform, group and environment.
Canopy MUST record which device registered an artifact and, where the registration names one, the run that produced it.

## Digests

An artifact MUST carry a digest where its registration records one, and a held artifact MUST always carry one.
A digest MUST be in Subresource Integrity format using SHA-256: `sha256-` followed by the base64 encoding of the 32-byte hash.
Canopy MUST refuse a registration naming a digest in any other form, and MUST treat a blank digest as none.

Canopy MUST record as a held artifact's digest the digest of the bytes it took in.
Canopy MUST refuse an administrator's registration of a held artifact that names no digest.
Where a registration of a held artifact names a digest, Canopy MUST verify the bytes against it as they arrive, and MUST refuse the registration on a mismatch.
Canopy MUST verify a held artifact's bytes against its digest as it serves them, and MUST refuse to serve them on a mismatch.
The caller an unscoped artifact is offered to fetches it from its location, and SHOULD check the bytes it fetched against the artifact's digest where it carries one.
