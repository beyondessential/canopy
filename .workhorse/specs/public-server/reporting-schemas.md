---
id: RPT
---

# Reporting schemas

These requirements apply to reporting schemas: the pairs Canopy has one built for, the build and its report, the offering of a schema to Tamanu applications, and the alerting on a build that failed.

## Terminology

### Reporting schema

The set of database views a Tamanu application's reports read from, built for one Tamanu version against a database of one environment.

### Pair

One of a group's environments together with one Tamanu version.

### Schema builder

The [restore consumer](restore-replicas.md#restore-consumer) that builds a reporting schema from a replica and publishes the result.

### Publishing mark

An administrator's mark on a [declaration](restore-replicas.md#declaration), saying that it publishes its group's reporting schema.

### Reports

The report definitions of an environment, as a build compiled them against the database it built the schema from.

## Pairs

Canopy MUST hold at most one reporting schema per pair.
Every Tamanu application of an environment applies the same schema for the version it runs.

The pairs are, for each environment of a group that an enabled declaration carrying the publishing mark covers:

- each version a Tamanu application of that environment reports running;
- the version the environment's open upgrade plan moves it to (see [UPG](../private-server/upgrade-plans.md)).

Two environments of one group on one version are two pairs.
A pending application is in no pair (see [GRP](../servers/groups.md#environments)).
A version MUST be in a pair only if it is published (see [ART](../platform/artifacts.md)).

> [!NOTE]
> A reporting schema follows from the configuration of the database it is built from as well as from the version's schema, and a group's environments do not share that configuration.
> A version's migrations reach a schema builder as the version's published artifacts, and an unpublished version has none.

A group-wide declaration MUST cover every environment of its group.
A declaration on a machine MUST cover the environment whose central Tamanu application runs on that machine, and no other.
The declaration itself is defined by [RST](restore-replicas.md#declared-replicas).

Canopy MUST have a schema built for a pair that has none.
A pair that has a schema is settled, and a pair whose build failed is settled as well.
Canopy MUST have a settled pair built again when the version's own artifacts change, and when an administrator asks for it.
Canopy MUST offer an administrator to ask for the build of a pair, and MUST refuse the request for a pair the group does not have.
The schema of a rebuilt pair MUST replace the schema the pair held.

> [!NOTE]
> A build against a fixed version and configuration fails the same way every time, so a failed pair is not built again on its own.
> A schema built from a superseded release of a version is not the schema that version describes.
> Asking for a pair's build is the means of refreshing a schema after the environment's configuration changes.

## The build contract

A schema builder MUST advertise an intent carrying the `reporting-schema` [semantic](restore-replicas.md#semantics).
Canopy MUST dispatch a build to the schema builder as a replica, through the [worklist](restore-replicas.md#the-worklist) every replica is dispatched through.
Canopy MUST dispatch a build only for a declaration that carries the publishing mark.

The worklist entry of a build MUST name, beside the members every entry carries:

| member | names |
| --- | --- |
| `group_id` | the group |
| `rank` | the environment within the group |
| `target_version`, `target_version_id` | the Tamanu version the schema is for |
| `machine_id` | a machine of that environment that runs a central Tamanu application, whose snapshot the replica is restored from |

The machine MUST be the central of the pair's own environment, and MUST NOT be the central of another environment of the group.
The replica MUST be migrated to the named version before the build reads it.
The replica MUST NOT be de-identified.

> [!NOTE]
> The configuration a schema follows from is held centrally, and each environment's is its own.
> Masking alters that configuration.

The credentials of a schema builder are those of any restore consumer (see [RST](restore-replicas.md#credentials)).

In the run it reports, the schema builder MUST register the reporting schema as an artifact (see [ART](../platform/artifacts.md#registration)):

| property | value |
| --- | --- |
| version | the exact version being built for |
| scope | the group, and the environment within it |
| type | `reporting-schema` |
| platform | `any` |
| content | a digest and the bytes themselves, which Canopy holds and serves |

A schema builder MAY register the environment's reports beside it, in the same way, as one archive of type `reports` on platform `any`.
Canopy MUST refuse a schema builder's registration of an artifact of any other type.
Canopy MUST NOT offer the reports to any machine (see [ART](../platform/artifacts.md#who-is-offered-a-group-scoped-artifact)).

> [!NOTE]
> An imported report goes live over whatever an operator has edited in place, so importing the reports into an environment's central is done by hand.

A schema MUST be registered for the exact version, and MUST NOT be registered for a version range.

> [!NOTE]
> A schema follows from the migrations its version applies, so one built against a patch is not the schema another patch of the same minor describes.

Canopy MUST authorise a schema builder to register artifacts for an environment only while an enabled declaration covering that environment carries the publishing mark.
A schema builder is the one [device](../overview.md#device), other than a device holding the releaser role, that Canopy accepts an artifact registration from (see [ART](../platform/artifacts.md#registration)).
The publishing mark MUST be the whole of that authorisation.
The semantics a restore consumer advertises MUST NOT authorise it to register an artifact.

> [!NOTE]
> A restore consumer registers the set of semantics it advertises itself, and an artifact published for an environment is offered to every machine in it and applied.

The publishing mark MUST reach as far as the declaration that carries it: every environment of the group for a group-wide declaration, and one environment for a declaration on that environment's central.
Canopy MUST offer the publishing mark to an administrator only.
Canopy MUST refuse the publishing mark on a declaration that redacts, on a declaration whose intent does not carry `reporting-schema`, and on a declaration on a machine that no environment builds from.

## Build report

A build reports in its replica's restore report (see [RST](restore-replicas.md#restore-health-reporting)), which names the group, the machine, the snapshot restored, and when it was observed.
The build's part of the report is the `reporting_schema` object:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `target_version` | string | no | the version the schema was built for, as the worklist entry named it |
| `target_version_id` | UUID | no | the identifier of that version, as the worklist entry named it |
| `built` | boolean | yes | whether a schema came out of the build |
| `error` | string | no | a description of the failure, for a build that failed |
| `artifacts` | array of UUID | no | each artifact the build registered: the schema, and the reports where it registered them |

Canopy MUST refuse a build report that names no version.
Where a report carries both `target_version` and `target_version_id`, Canopy MUST read `target_version`.
Canopy MUST refuse a build report from a restore consumer that is not authorised to register artifacts for the restored environment.

Canopy MUST read the environment a build was for from the machine the replica restored, and MUST NOT take it from the report.
Where that machine is in no environment, or where the report names an artifact that is not registered for that group and environment, Canopy MUST record the restore report alone and MUST leave the pair unsettled.

A build that registered a schema and no reports is built, and its pair has a schema and no reports to download.

Canopy MUST hold the health of the restore and the outcome of the build as separate signals from the one report: a healthy replica whose build failed reports a healthy restore and a failed build.
Canopy MUST retain every build report indefinitely.

## The offering contract

Canopy MUST offer the device of a Tamanu application's machine the schema for the pair of that machine's environment and the version the application reports running, resolved as any group-scoped artifact is (see [ART](../platform/artifacts.md#who-is-offered-a-group-scoped-artifact)).
Canopy MUST resolve the offer from the machine the calling device belongs to, by that machine's group and rank (see [DID](machine-identity.md)).
Canopy MUST NOT serve a device the schema of an environment other than its machine's.

Canopy MUST offer a facility application the same schema as the central applications of its environment.
Canopy MUST NOT offer a pending machine a schema that names an environment.
Where a schema is registered for the group as a whole, Canopy MUST offer a pending machine that schema (see [ART](../platform/artifacts.md#who-is-offered-a-group-scoped-artifact)).

The machine agent MUST compare the schema its application runs with the schema it is offered, and MUST apply the offered schema where they differ.
The machine agent MUST report the result as a check on that application in its [status](statuses.md#status), where it is a check as any other (see [CHK](../monitoring/checks.md)).

## Alerting

Canopy MUST raise a failed build as the `reporting-schema` check on the group's central Tamanu application, carrying the description of the failure (see [CHK](../monitoring/checks.md)).
Canopy MUST hold one such check for the group, with each pair an instance of it, keyed by the environment and the version.

The check MUST ship with a ceiling of warning, and MUST NOT escalate by default.

> [!NOTE]
> The application is up and its reports return rows, so a schema that cannot be built is for whoever maintains the reports and not for whoever is on call.

A replica that failed to restore or to come up is the restore's own health, and MUST NOT be raised as a failed build.
Canopy MUST dispatch such a replica again as it does any unhealthy restore (see [RST](restore-replicas.md#restore-health-reporting)).

An instance MUST recover when its pair is built, and MUST NOT recover on anything else.
A request for the build MUST put the pair back on the worklist, and MUST NOT clear the warning.

The operator interface MUST present the pairs of a group to an administrator, showing which have a schema, which are being built, and which failed, and SHOULD group them by environment.
Canopy MUST offer an administrator the SQL a pair published.
Canopy MUST offer an administrator the download of the reports a pair published, and MUST NOT serve the reports by any other means.
