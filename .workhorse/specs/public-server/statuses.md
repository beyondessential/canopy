---
id: STA
---

# Status reporting

These requirements apply to the status push of the device API: its request and response, the correlation of the applications a push describes, and the formats Canopy accepts.

## Terminology

### Status

One [check source](../monitoring/checks.md#check-source)'s complete current picture of a machine and the applications on it: their health checks, the result of each, and the detail each carries.

### Target report

The part of a status that describes one machine or one application.

### Unified push

A status in which the material of a machine and of its application is not separated.

### Application push

A status that carries no health checks at all.

## Push

A check source pushes a status with `POST /status/{server_id}`, where `server_id` is the identifier of the machine the status describes.
Canopy MUST accept a status for a machine only from a principal holding Write on status reports (see [ACCROL](../private-server/access/roles.md#the-catalogue)) that is the [device](../overview.md#device) belonging to that machine or is bound to no machine.

The request body is a JSON object:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `source` | string | no | the name of the check source pushing the status |
| `healthy` | boolean | no | the check source's own overall verdict on the machine |
| `machine` | object | no | the [target report](#health-and-detail) of the machine |
| `applications` | object | no | the applications the check source found, keyed as [Identifying an application](#identifying-an-application) defines |
| `health` | array | no | the health checks of a [unified push](#unified-pushes) |
| `wal_archives` | array of object | no | the postgres clusters on the machine able to archive WAL, as [BAK](backup.md#archivable-clusters) defines |
| any other member | any | no | a detail field of a unified push or of a [application push](#application-pushes) |

Canopy MUST refuse a `source` that is not a non-empty string, and a `source` that is a reserved name (see [CHK](../monitoring/checks.md#check-sources)).
Canopy MUST attribute a push that carries no `source` to `alertd`.
A check source other than `alertd` MUST send `source`.

Canopy MUST refuse a `healthy` that is not a boolean, and MUST take an absent `healthy` as `true`.
Canopy MUST record `healthy` with the status, and MUST NOT read it in grading a check or in any decision about an incident.

Canopy MUST read `applications` only in a push that carries `machine`.
Canopy MUST read `wal_archives` only from `alertd`, and MUST NOT record it from any other check source.
In a push that carries `machine`, Canopy MUST NOT read `health` or any member outside the table.

A status is its check source's complete set of checks for each target it describes, as [CHK](../monitoring/checks.md#reporting-semantics) defines.

Canopy MUST treat a push by the ingest mode of its check source (see [CHK](../monitoring/checks.md#check-source-policy)):

| ingest mode | treatment of the push |
| --- | --- |
| `allow` | ingested |
| `ignore` | accepted, and none of it recorded: not its checks, not its detail, and not an application it names |
| `deny` | rejected, with status 403 |

Canopy MUST answer an ignored push with the [response](#response) it gives any push.
The gate applies per check source, and MUST NOT affect another check source's pushes for the same machine.

Canopy MUST record every ingested push in full as status history, held as [HST](../platform/history-storage.md) defines.
Canopy MUST record a push once per target it describes, each record carrying that target's own checks and detail.

## Health and detail

A target report describes a machine or an application:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `health` | array of health checks | no | the check source's checks for this target |
| `detail` | object | no | every field the check source reports about this target beyond its checks |

An absent `health` and an empty one both say that the check source has no checks for the target, and both recover every check it previously reported for that target.
A check source MUST carry every field it reports about a target inside `detail`.
Canopy MUST NOT read a member of a target report other than those this specification defines.

A health check is an object:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `check` | string | yes | the check's name |
| `result` | string | one of `result`, `healthy` and `instances` | `passed`, `warning`, `failed`, `broken` or `skipped` |
| `healthy` | boolean | one of `result`, `healthy` and `instances` | `true` for `passed`, `false` for `failed` |
| `instances` | object | one of `result`, `healthy` and `instances` | the check's [instances](#instances), keyed by instance key |
| `detail` | object | no | the check's own fields |
| any other member | any | no | one of the check's own fields, beside a single result |

Canopy MUST refuse a health check whose `check` is absent or empty.
A health check MUST carry exactly one of `result`, `healthy` and `instances`, and Canopy MUST refuse one that carries none or more than one.
Canopy MUST refuse a `result` that is not one of the five results.

A check source MUST report a check's name bare.
Canopy qualifies an application's checks with that application's type when cataloguing them (see [CHK](../monitoring/checks.md#names)).

A check with a single result MAY carry its fields beside `check` and its result, outside any `detail` object, and Canopy MUST read them as that check's detail.
Canopy MUST refuse a check that carries fields both beside its result and in a `detail` object.
A check with instances MUST carry its fields in its `detail` object only, and Canopy MUST refuse one that carries fields beside its instances.
Only an object is a check's `detail` or its set of instances.
Beside a single result, a member named `detail` or `instances` that holds anything other than an object MUST be read as one of that check's fields.

> [!NOTE]
> Check sources in service send fields named `detail` and `instances` that are not objects.

Canopy MUST record detail verbatim against the check or the target it was attached to.
A policy rule and the fleet spread read a check's fields as `check.<field>` (see [CHK](../monitoring/checks.md#policy) and [FIG](../private-server/figures.md#fleet-spread)).

### Instances

A check reporting several instances of its condition MUST carry them in `instances`, an object keyed by each instance's key, in place of a result (see [CHK](../monitoring/checks.md#checks-with-instances)).
The check source chooses each key.
A key MUST NOT be empty, and MUST identify the same instance across that check source's pushes.

Each instance is an object:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `result` | string | yes | `passed`, `warning`, `failed` or `skipped` |
| `label` | string | no | the name of the instance to an operator |
| `detail` | object | no | the instance's own fields |

Canopy MUST refuse a check that carries more than 1000 instances.
Canopy MUST refuse an instance whose key or `label` is longer than 256 characters.
Canopy MUST refuse an instance that carries no `result`, one that carries `healthy`, and one whose `detail` is not an object.

A check that could not run MUST report `broken` as its own result, without instances.
Canopy MUST refuse an instance whose result is `broken`.
The instances a broken check keeps are defined by [CHK](../monitoring/checks.md#checks-with-instances).

A check's instances are the check source's complete set for it, so a check source MUST send the check's passing instances as well as its degraded ones.
An empty `instances` says the check has no instances, and recovers every instance it previously reported.
The check's own `detail` holds the fields its instances share (see [CHK](../monitoring/checks.md#checks-with-instances)).
A check source MAY report a check with instances in one push and without them in another, and Canopy MUST hold it as one check either way.

## Capabilities

An application in a push MAY carry `capabilities`, an array of names, each declaring something the application and its check source accept from Canopy.
Canopy MUST refuse a `capabilities` that is not an array of non-empty strings.

The array is that check source's whole declaration for the application.
A push that carries no `capabilities` for an application declares none, and a name left out of a later push is withdrawn.
Canopy MUST hold each check source's latest declaration for each application.
An application has a capability while any of its check sources declares it.
Canopy MUST hold a name it does not recognise, and MUST NOT give it any meaning.

Canopy recognises these names:

| name | declares |
| --- | --- |
| `tamanu-sign-in` | the Tamanu accepts sign-in tokens, and the machine agent on its machine opens and checks them (see [TSI](../private-server/tamanu-sign-in.md)) |

> [!NOTE]
> Only the machine knows the abilities of its machine agent and of its Tamanu.
> Support for a capability depends on both, and on the version of neither alone.

## Identifying an application

`applications` is an object keyed by a key the check source chooses for each application:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `type` | string | yes | the application's type (see [APP](../servers/application-types.md#type-form)) |
| `health` | array of health checks | no | as in a [target report](#health-and-detail) |
| `detail` | object | no | as in a target report |
| `capabilities` | array of string | no | the [capabilities](#capabilities) the check source declares for the application |

A key MUST NOT be empty.
A key MUST be unique among the applications on the machine, and MUST identify the same application across that check source's pushes.
A check source MAY derive its keys from anything.

Canopy MUST correlate a reported application to its own record by the machine, the key and the type together.
Canopy MUST NOT disclose its own identifier for an application to a check source.

Where a push reports a type under a key Canopy holds for an application of another type, Canopy MUST treat the push as reporting another application.
The application that held the key MUST remain as it is, without the key.

A key Canopy does not hold MUST claim an application of that type on the machine that no key names yet.
Where there is no such application, Canopy MUST create one (see [FLT](../servers/overview.md#application-creation)).

> [!NOTE]
> An application created from a unified push has no key.
> The first push to name it by its type under a key takes it over, where creating an application would stand a duplicate beside it.

## Unified pushes

Canopy MUST accept a unified push: one set of health checks and one flat body of detail fields, describing a machine taken to run a single application.

Canopy MUST tell the formats apart by these members of the request body:

| request body | format |
| --- | --- |
| carries `machine` | a push with target reports |
| carries `health` and no `machine` | a unified push |
| carries neither | a [application push](#application-pushes) |

Canopy MUST take a push with target reports as given.
A push whose `health` is an empty array is a unified push.
Canopy MUST ingest it as any other, and it recovers every check its check source previously reported.

Canopy MUST separate a unified push into machine-subject and application-subject material before ingesting it.
Canopy holds the list of the check names and detail fields that are machine-subject.
Canopy MUST take every check and every field not on that list as application-subject.
The list MUST apply to unified pushes only: a check a push with target reports carries under an application is that application's, whatever its name.

A unified push describes at most one application, and Canopy MUST work out which one from the push itself.
A unified push names its application only by the role its Tamanu application plays, in its `tamanuServerKind` detail field.
Where the push carries that field, Canopy MUST correlate on the Tamanu type of that role: `tamanu-facility` for `facility`, and `tamanu-central` for any other value.
Canopy MUST create an application of that type where the machine holds none.
Where the push does not carry that field, Canopy MUST take the push to describe the machine's one application, where the machine holds exactly one.

Where the machine holds no application, the push is the machine's in full.
Canopy MUST file every check in it against the machine, in the machine's namespace whatever the check's name, and MUST record all of its detail as machine detail.

Canopy MUST refuse, with status 409, a unified push that names no application Canopy holds, for a machine that holds several.

## Application pushes

Canopy MUST accept a application push, and an empty request body is a application push with no detail.
Canopy MUST record a application push with its detail as it records any status.
Canopy MUST treat a application push as the check source `tamanu` reporting the single check `tasks` as passed.
The check source `tamanu` counts towards reachability as any check source does (see [CHK](../monitoring/checks.md#reachability)).

## Response

Canopy answers an accepted push with status 200 and a JSON object:

| member | type | present | meaning |
| --- | --- | --- | --- |
| `backup_now` | array of string | always | the backup types the machine is to back up now (see [BAK](backup.md)) |
| `wal_archive` | array of string | always | the system identifiers of the machine's postgres clusters that are to archive WAL (see [BAK](backup.md#enabling-archiving)) |
| `check_severities` | object | always | the treatment of each check, keyed by bare check name |
| `tags` | object | always | the effective tags of the target the push describes, each value a string |
| `names` | object | always | the DNS names each application on the machine is entitled to act on (see [DNS](dns-names.md#entitlements)) |
| `machine` | object | for a push that carries `machine` | the answer about the machine |
| `applications` | object | for a push that carries `machine` | the answer about each application the push described, keyed by the key the push named it by |

`machine`, and each value of `applications`, is an object:

| member | type | meaning |
| --- | --- | --- |
| `tags` | object | the effective tags of that target |
| `check_severities` | object | the treatment of each check the check source can file against that target |

Canopy MUST NOT send a check source anything meant for another check source.
A check source MUST NOT depend on the response carrying anything beyond its own concerns.

Canopy MUST return a non-empty `backup_now` or `wal_archive` only to the check source that runs backups, `alertd`.
Canopy MUST return `tags` and `names` to every check source.

A `check_severities` object MUST hold every check the catalogue holds for the check source in the target's namespace, each with one of:

| value | treatment |
| --- | --- |
| `fail` | the check's ceiling is `failed` |
| `warn` | the check's ceiling is `warning` or `broken` |
| `skip` | the check's ceiling is `passed` or `skipped`, or the check is silenced for the target |

A check silenced for the target is `skip` whatever its ceiling.
`check_severities` MUST NOT reflect a policy rule (see [CHK](../monitoring/checks.md#policy)).
A check absent from the object is new to the catalogue, where it registers at a ceiling of `warning`.
Canopy MUST answer a check with instances once, with the check's own treatment.
A check source MAY stop running a check answered `skip`.

For a push that carries `machine`, the top-level `tags` and `check_severities` MUST be the machine's.
For a unified push, the top-level `tags` MUST be the effective tags of the application the push describes, or the machine's where it describes none.
For a unified push, the top-level `check_severities` MUST answer each machine-subject check name from the machine and every other name from the application, or every name from the machine where the push describes no application.

Canopy MUST leave out of `applications` a key it holds no application for.

### Check severities on request

`GET /status/{server_id}/check-severities` returns the `check_severities` object of a unified push for the check source `alertd`, without a push.
Canopy MUST authorise it as it authorises a push.
Canopy MUST refuse it, with status 409, for a machine that holds several applications.
