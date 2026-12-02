---
id: APP
---

# Application types

These requirements apply to an application's type: its form and origin, the capabilities a type confers, the presentation and derivation of versions by type, public listing, and billing attribution.

## Terminology

### Type

The slug naming the software an application is an instance of, together with the role the application plays within that software.

### Known type

A type Canopy holds built-in handling for.

### Tracked release train

The releases of a type's software that Canopy tracks, and against which it grades a reported version.

## Type form

A type names the software and the role together, so `tamanu-central` and `tamanu-facility` are two types.
Software whose instances hold no role relative to each other has one type, named for the software alone.

A type MUST be a slug: lowercase letters and digits in hyphen-separated segments, beginning with a letter.
Canopy MUST lower-case a reported type before reading it.
Canopy MUST refuse a reported type that is not a slug, and MUST NOT adopt it as a new type.

The set of types is open.
Canopy MUST accept a reported type that is not a known type.
Canopy MUST monitor the reachability and health of every application, whatever its type (see [CHK](../monitoring/checks.md)).
Canopy MUST present the reported figures of every application, whatever its type (see [FIG](../private-server/figures.md)).

Types carry no ordering among them.
Wherever Canopy lists or sorts types, it SHOULD sort them alphabetically.

## Type origin

An application's type is the type carried by the report that creates the application (see [FLT](overview.md#application-creation)).
Canopy MUST NOT change an application's type.
A report carrying another type under a key already in use names another application (see [STA](../public-server/statuses.md#identifying-an-application)).

Canopy MUST return these reserved tags among the effective tags of every application (see [STA](../public-server/statuses.md#response)):

| tag | value |
| --- | --- |
| `canopy:type` | the application's type |
| `canopy:product` | the software the type is an instance of |
| `canopy:kind` | the role the type plays within that software |

Canopy MUST derive the software and the role from the type, and MUST NOT store either apart from it:

| type | software | role |
| --- | --- | --- |
| `tamanu-central` | `tamanu` | `central` |
| `tamanu-facility` | `tamanu` | `facility` |
| any other type | the type itself | `standalone` |

Canopy MUST NOT return any of the three tags among a machine's effective tags.
Each of the three keys is held to the compatibility rule of [API](../platform/api-compatibility.md#surfaces-the-definition-does-not-reach).

The operator interface MUST present an application's type wherever it presents the application.
An interface that filters a listing of applications by rank MUST filter by type on the same footing (see [MCP](../private-server/mcp.md#discovery)).

## Capabilities

A type confers these capabilities:

| type | version tracking | public listing | masking manifest |
| --- | --- | --- | --- |
| `tamanu-central` | tracked | eligible | published |
| `tamanu-facility` | tracked | not eligible | published |
| `canopy` | reported | not eligible | none |
| `senaite` | absent | not eligible | none |
| any other type | reported | not eligible | none |

The known types are `tamanu-central`, `tamanu-facility`, `canopy` and `senaite`.

Version tracking is one of:

| value | meaning |
| --- | --- |
| tracked | the type has a [tracked release train](#tracked-release-train), and Canopy grades the application's version against it |
| reported | the application's version stands as reported, and Canopy grades it against nothing |
| absent | the type has no application version |

Canopy MUST withhold a redacting replica of an application whose type publishes no masking manifest, and MUST NOT serve that replica unmasked (see [RST](../public-server/restore-replicas.md#the-masking-manifest)).

Where a capability selects the applications a query covers, Canopy MUST select among the known types only.

Canopy MUST NOT restrict backups by application type.
A machine backs up the backup types its machine agent advertises (see [BAK](../public-server/backup.md#capabilities)).
Canopy MUST NOT restrict a managed restore replica by application type (see [RST](../public-server/restore-replicas.md#declared-replicas)).

## Versions

Canopy MUST record the version a check source reports for an application, whatever the application's type.

The operator interface MUST present an application's version according to the version tracking of its type:

| version tracking | presentation |
| --- | --- |
| tracked | the version, its distance behind the latest release, the updates available from it, and the known issues affecting it (see [FIG](../private-server/figures.md#application-figures)) |
| reported | the version alone, with no distance, available update or known-issue list |
| absent | no version |

Where an application whose type has a version has reported none, the operator interface MUST present its version as unknown.
The operator interface MUST NOT present a version, or an unknown version, for an application whose type has no version.

A group's headline version is the version reported by its highest-ranked live `tamanu-central`, or by a pending one where none is ranked.
Where several live `tamanu-central` share that rank, Canopy MUST take the one with the lowest identifier.
A group with no live `tamanu-central` has no headline version, and Canopy MUST NOT derive one from any other application.
The operator interface MUST present a group's headline version as the group's version.

An environment's version is the version reported by the `tamanu-central` among the group's live applications at that environment's rank (see [GRP](groups.md#environments)).
Where several live `tamanu-central` hold that rank, Canopy MUST take the one with the lowest identifier.
An environment with no live `tamanu-central` has no version.
An upgrade plan measures an environment's current version from the environment's version (see [UPG](../private-server/upgrade-plans.md)).

## Public listing

Canopy MUST offer an application to end-user-facing clients only when all of these hold:

- its type is eligible for public listing;
- it has a public name;
- it has a URL;
- it is live.

The operator interface MUST offer an administrator the public name only for an application whose type is eligible for public listing.
Canopy MUST keep a public name held by an application whose type is not eligible, and that name MUST take effect once the type is eligible.

The device API MUST serve the listing at `GET /servers` without authentication.
The device API MUST NOT serve any other unauthenticated listing of applications.

The response is an array, each element describing one listed application:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `name` | string | yes | the application's public name |
| `host` | string, a URI | yes | the application's URL, without a trailing slash |
| `rank` | string or null | no | the application's rank, as [GRP](groups.md#environments) spells it |

The listing SHOULD be ordered by rank, highest first with unranked applications last, and then by name.

> [!NOTE]
> The Tamanu mobile app reads this path to offer a user the servers they can connect to, which is why the path is named `/servers`.

## Billing attribution

Canopy attributes cost through three billing labels:

| label | derived value |
| --- | --- |
| `billing.product` | the software cost is attributed to |
| `billing.deployment` | the group's name in lower case, with each run of characters other than ASCII letters and digits replaced by one hyphen, and leading and trailing hyphens removed |
| `billing.stage` | `prod` for the `production` rank, and the rank's own name for every other rank |

Canopy MUST derive each record's billing labels as follows, and MUST omit a label the table omits:

| record | `billing.product` | `billing.deployment` | `billing.stage` |
| --- | --- | --- | --- |
| application | the software its type is an instance of | from its group's name | from its own rank, omitted while it is pending |
| machine | omitted | from its group's name | from the rank of the environment it serves, omitted while it serves none |
| group | the software its live applications run, omitted unless they all run one software | from its own name | from its [headline rank](groups.md#a-groups-headline-rank), omitted where it has none |

A machine or application that belongs to no group MUST carry no derived billing label.

Where a record carries a stored tag under a billing label's key, Canopy MUST use the stored value, as given, in place of the derived value.
A machine's or application's own stored tag MUST take precedence over its group's.

Canopy MUST label a group's backup storage with `billing.product` set to `backups`, whatever labels the group carries.

Canopy MUST return an application's billing labels among the effective tags of that application (see [STA](../public-server/statuses.md#response)).
Canopy MUST NOT combine the billing labels of a machine with those of the applications on it.
The machine agent's billing-tags check derives the tags of the underlying instance from the labels of the machine and of every application on it.

> [!NOTE]
> `billing.deployment` names a group and keeps the spelling of its key, because cloud cost allocation and every machine agent read the label by that key.
