---
id: INT
---

# Restore intents

These requirements apply to the [intents](../public-server/restore-replicas.md#intent) [PGRO](overview.md) advertises to Canopy, the parameters of each, and how PGRO sizes, migrates and builds from the replicas of each.

## The intents

PGRO MUST advertise these intents, each with these [semantics](../public-server/restore-replicas.md#semantics), and no other:

| intent | semantics | handling of a replica |
| --- | --- | --- |
| `verify` | `check`, `once` | restore the snapshot, prove it comes up healthy, discard the replica |
| `upgrade` | `check`, `once`, `migrate` | restore the snapshot, apply the target version's schema migrations to it, discard the replica |
| `analytics` | `check`, `url`, `redact` | keep a read-only query replica restored from the latest snapshot, following new snapshots as they arrive |
| `reporting-schema` | `check`, `once`, `migrate`, `reporting-schema` | restore the snapshot, migrate it to the version Canopy names, build a Tamanu reporting schema against it, register the result with Canopy, discard the replica |

PGRO MUST report the tailnet address of an exposed `analytics` replica as the `url` member of its health data.

## Parameters

`verify` takes no parameters.

`upgrade` takes:

| parameter | type | default | meaning |
| --- | --- | --- | --- |
| `pre_migrate_drop_schemas` | `text` | `reporting` | comma-separated schemas dropped from the restore before its migration |
| `pre_migrate_sql` | `text` | SQL that clears the server identity and deletes the values encrypted under a key the copy does not hold | SQL run against the restore after those drops and before its migration |

> [!NOTE]
> The defaults give a restore the starting state an upgrade of a Tamanu application gives its database before the migrations run.
> The views of the reporting schema block the migration, and a copy cannot read values encrypted under the key of the application it was copied from.

`reporting-schema` takes the two parameters of `upgrade`, with the same defaults, and:

| parameter | type | default | meaning |
| --- | --- | --- | --- |
| `builder_image` | `text` | none | the image that runs the build |

`analytics` takes:

| parameter | type | default | meaning |
| --- | --- | --- | --- |
| `minimum_ttl` | `duration` | 2 hours | the shortest time between one restore completing and the next starting |
| `switchover_grace` | `duration` | 2 minutes | the wait between a switchover and the deletion of the restore it replaced |
| `expose` | `boolean` | `false` | whether the replica is reachable on the tailnet |
| `storage_size_maximum` | `bytes` | none | the cap on the restore volume (see [Restore volume sizing](#restore-volume-sizing)) |
| `storage_headroom_percent` | `integer` | `10` | the headroom on the restore volume |
| `memory_request` | `bytes` | none | the Postgres memory request (see [Analytics resource sizing](#analytics-resource-sizing)) |
| `memory_limit` | `bytes` | none | the Postgres memory limit |
| `cpu_request` | `text` | none | the Postgres CPU request, as a Kubernetes quantity |
| `cpu_limit` | `text` | none | the Postgres CPU limit, as a Kubernetes quantity |
| `resources_maximum` | `bytes` | none | the cap on the memory derived from the snapshot |
| `deployment_ready_timeout` | `duration` | none | how long a restore's Postgres may take to become ready before the restore fails |
| `extra_users` | `text` | none | the extra users (see [USER](replica-users.md#extra-users)) |
| `persistent_schemas` | `text` | none | comma-separated schemas kept across restores |
| `migrate_to` | `text` | none | a Tamanu version each restore is migrated to (see [Migrated analytics replica](#migrated-analytics-replica)) |
| `pre_migrate_drop_schemas` | `text` | none | as for `upgrade` |
| `pre_migrate_sql` | `text` | none | as for `upgrade` |
| `redaction_manifest_url` | `text` | none | set by Canopy (see [RST](../public-server/restore-replicas.md#redaction)) |
| `redaction_version_query` | `text` | none | set by Canopy |
| `redaction_version_fallback_to_base` | `boolean` | `false` | set by Canopy |

PGRO MUST carry each persistent schema from the previous restore into each new restore.
PGRO MUST make an exposed replica reachable on the tailnet under the host name `infra-replica-<name>`, where `<name>` is the name of the replica's declaration.
PGRO MUST redact a replica whose `redaction_manifest_url` is set, and MUST NOT redact one whose `redaction_manifest_url` is unset.

## Analytics resource sizing

PGRO MUST derive an `analytics` replica's Postgres memory from the size of its snapshot, no lower than the intent's memory floor and no higher than `resources_maximum`.
PGRO MUST request and limit the derived memory at the same value.
PGRO MUST take the CPU request from the intent's floor, and MUST NOT set a CPU limit.

`cpu_request` and `cpu_limit` MUST set the Postgres CPU request and limit, and MUST leave memory derived from the snapshot.
`memory_request` and `memory_limit` MUST set Postgres memory in place of the derived value.
Where only one of `memory_request` and `memory_limit` is set, PGRO MUST set both the request and the limit to that value.

PGRO MUST apply a change of sizing to the replica's running Postgres pod as soon as the replica's configuration carries it, restarting the pod, and MUST NOT wait for the next restore.

## Restore volume sizing

PGRO MUST give each [restore](overview.md#restore) a volume of its own, sized when the restore is created.
The contents the volume is sized for are:

- the snapshot, for a restore nothing is written into;
- the snapshot and the persistent schemas as measured when they were last carried into a restore, for a restore that carries persistent schemas or runs a migration.

The volume's size MUST be those contents plus a headroom that is a percentage of them.
The headroom MUST be ten percent, or the `storage_headroom_percent` of an `analytics` replica that sets one.
A restore that is written into MUST get a further 5Gi.

A restore whose computed size is below the smallest volume of its intent MUST get that smallest volume:

| intent | smallest volume |
| --- | --- |
| `verify`, `upgrade`, `reporting-schema` | 20Gi |
| `analytics` | 50Gi |

The volume MUST NOT exceed its cap, which is `storage_size_maximum` where an `analytics` replica sets one and 2Ti otherwise.
PGRO MUST fail a restore whose contents do not fit under the cap at ten percent headroom.
Where headroom beyond ten percent would take the volume over the cap, the volume MUST be the cap.
Where the smallest volume exceeds the cap, the volume MUST be the cap.

> [!NOTE]
> A volume smaller than its contents fills partway through the restore.
> Headroom beyond the default is spare room, so trimming it loses no data.

## Migrating a restore to a target version

PGRO MUST apply a restore's target version's schema migrations once the restore's database is healthy and before any [switchover](overview.md#switchover).

The target of an `upgrade` or `reporting-schema` restore MUST be the version its worklist entry names.
The target of an `analytics` restore MUST be the replica's `migrate_to`.
An `analytics` restore whose replica has no `migrate_to` MUST NOT run a migration.

PGRO MUST report the outcome of an `upgrade` migration to Canopy against the version it targeted (see [RST](../public-server/restore-replicas.md#migration-test-report)).
PGRO MUST NOT report the outcome of an `analytics` migration to Canopy.

## Building a reporting schema

A `reporting-schema` restore MUST migrate to the version its worklist entry names, then run the build against the migrated database, before any switchover.
PGRO MUST run the build as a Job from the image the `builder_image` parameter names.
PGRO MUST give the build these environment variables:

| variable | value |
| --- | --- |
| `TAMANU_DL_DB_URL` | the host of the restored database |
| `TAMANU_DL_DB_USER` | the user to connect as |
| `TAMANU_DL_DB_PASSWORD` | that user's password |
| `TAMANU_DL_DB_DATABASE` | the database's name |
| `TAMANU_VERSION` | the version the restore migrated to |
| `SCHEMA_CALLBACK_URL` | the address the build sends the schema to |
| `REPORTS_CALLBACK_URL` | the address the build sends the reports to |

A build MUST return the schema as the body of a `POST` to `SCHEMA_CALLBACK_URL`.
A build MAY return the environment's reports, as one archive, as the body of a `POST` to `REPORTS_CALLBACK_URL`.
PGRO MUST NOT depend on how a build produces a schema.

PGRO MUST register the returned schema with Canopy as an artifact of the exact version, scoped to the group and the environment the worklist entry names (see [RPT](../public-server/reporting-schemas.md#the-build-contract)).
PGRO MUST send the schema's bytes to Canopy over the connection it already holds.
PGRO MUST register returned reports the same way, once the schema is registered.
PGRO MUST name every artifact it registered in its report.
A build that returns no reports MUST still count as built.
Where Canopy does not accept the reports, PGRO MUST report the schema alone and MUST NOT fail the build.

PGRO MUST report the build's outcome to Canopy with the replica's own health (see [RPT](../public-server/reporting-schemas.md#what-a-build-reports)).
A failed build MUST NOT fail the restore: PGRO MUST report a replica that came up healthy and whose build failed as a healthy restore and a failed build.

## Migrated analytics replica

An `analytics` replica with `migrate_to` set MUST migrate each restore to that version and keep the migrated replica running.
Such a replica MUST follow new snapshots as any `analytics` replica does, migrating each new restore to the target version.
Such a replica MUST take its exposure, its sizing and its restore cadence from the same parameters as any `analytics` replica.
