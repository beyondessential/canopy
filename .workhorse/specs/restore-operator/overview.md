---
id: PGRO
---

# PGRO

These requirements apply to PGRO, the [restore consumer](../public-server/restore-replicas.md#restore-consumer) that restores backups into Postgres [replicas](../public-server/restore-replicas.md#replica) in a [Kubernetes cluster](../overview.md#kubernetes-cluster) as Canopy directs.

## Terminology

### Restore

One restoration of a snapshot into a database, from which a replica serves until a later restore takes its place.

### Switchover

The point at which a replica begins serving from a newer restore in place of the one it served from.

## Direction

PGRO MUST take the set of replicas it maintains, the snapshot each is restored from and the configuration of each from Canopy's [worklist](../public-server/restore-replicas.md#the-worklist), and from no other source.
PGRO MUST read a backup repository only with credentials Canopy issued for the run that reads it (see [RST](../public-server/restore-replicas.md#credentials)).
PGRO MUST report each replica's outcome to Canopy (see [RST](../public-server/restore-replicas.md#restore-health-reporting)).
PGRO MUST NOT start without the details of its connection to Canopy.

## Reaching Canopy

PGRO MUST reach Canopy over the tailnet, through the Tailscale sidecar in its pod.
PGRO MUST authenticate to Canopy as the tailnet node that sidecar runs as, and MUST NOT hold any other credential to Canopy.
That node is a [device](../overview.md#device), through a tailnet node or tailnet tag credential, holding the permissions of a [restore consumer](../public-server/restore-replicas.md#authorisation) (see [DTR](../private-server/device-trust.md#authentication)).
PGRO's configuration MUST carry the address of Canopy's tailnet endpoint and the address of the sidecar's proxy its calls travel through.

While the sidecar or the tailnet is unavailable, PGRO can obtain no worklist or credentials and cannot report.
PGRO MUST resume when the connection returns.

## Capabilities

PGRO advertises the intents of [INT](intents.md) as [RST](../public-server/restore-replicas.md#consumer-capabilities) requires of a restore consumer.

## Replicas

PGRO MUST run one replica for each worklist entry, as a Postgres instance restored from the entry's snapshot and running in PGRO's Kubernetes cluster.

PGRO MUST run a replica's Postgres with JIT compilation off, unless the replica's own Postgres configuration turns it on.

> [!NOTE]
> The machines replicas are restored from run Postgres with JIT off, and a restore does not carry their setting overrides across.

## Custom resources

PGRO holds each replica and each restore as a namespaced custom resource of the API group `pgro.bes.au`, version `v1alpha1`.
PGRO MUST create, update and delete these resources itself, from the worklist.
PGRO MUST return a `PostgresPhysicalReplica` whose specification was edited by any other party to the specification the worklist gives it, at its next reconciliation of the worklist.

### PostgresPhysicalReplica

A `PostgresPhysicalReplica` is one replica.
Its specification has these members:

| member | type | required | default | meaning |
| --- | --- | --- | --- | --- |
| `canopySource` | object | yes | | the group and backup type whose backups the replica restores |
| `canopySource.group` | string | yes | | the group's identifier |
| `canopySource.type` | string | yes | | the backup type |
| `schedule` | string | yes | | a cron expression for scheduled restores |
| `scheduleJitter` | duration | no | `10m` | random jitter added to a scheduled restore |
| `minimumTtl` | duration | no | | the shortest time between one restore completing and the next starting |
| `switchoverGracePeriod` | duration | no | `5m` | the wait between a switchover and the deletion of the restore it replaced |
| `analyticsUsername` | string | no | `analytics` | the name of the analytics user (see [USER](replica-users.md#analytics-user)) |
| `extraUsers` | array | no | empty | the extra users (see [USER](replica-users.md#extra-users)) |
| `extraUsers[].name` | string | yes | | the role's name |
| `extraUsers[].schemas` | array of string | no | empty | the schemas the role reads |
| `storageClass` | string | no | | the storage class of the restore volumes |
| `storageSizeOverride` | quantity | no | | the smallest restore volume (see [INT](intents.md#restore-volume-sizing)) |
| `storageSizeMaximum` | quantity | no | `2Ti` | the cap on the restore volume |
| `storageHeadroomPercent` | integer | no | `10` | the headroom on the restore volume, as a percentage of its contents |
| `resources` | resource requirements | no | | Postgres CPU and memory, used as given in place of the derived values |
| `resourcesFloor` | resource requirements | no | | the lower bound on the memory derived from the snapshot, and the source of CPU |
| `resourcesMaximum` | quantity | no | | the cap on the memory derived from the snapshot |
| `deploymentReadyTimeout` | duration | no | | how long a restore's Postgres may take to become ready before the restore fails |
| `shmSizeFloor` | quantity | no | | the lower bound on the Postgres pod's shared memory |
| `serviceAnnotations` | map of string | no | | annotations on the replica's Service |
| `podAnnotations` | map of string | no | | annotations on the Postgres pods |
| `affinity` | affinity | no | | scheduling affinity of the Postgres pods |
| `tolerations` | array of toleration | no | empty | tolerations of the Postgres pods |
| `readOnly` | boolean | no | `true` | whether the restored database is read-only |
| `ephemeral` | boolean | no | `false` | whether a restore is torn down once it has come up healthy and been reported |
| `postgresExtraConfig` | string | no | | lines appended to the Postgres configuration |
| `persistentSchemas` | array of string | no | | schemas carried from the previous restore into each new one |
| `preMigrateDropSchemas` | array of string | no | | schemas dropped from a restore before its migration runs |
| `preMigrateSql` | string | no | | SQL run against a restore after those drops and before its migration |
| `migrateTo` | object | no | | the version whose schema migrations each restore applies |
| `migrateTo.version` | string | yes | | the version, as semver |
| `migrateTo.versionId` | string | yes | | Canopy's identifier of the version, empty where Canopy named none |
| `builderImage` | string | no | | the image that builds a reporting schema against each migrated restore |
| `rank` | string | no | | the environment a reporting schema is built for |
| `redaction` | object | no | | the masking applied to a restore before switchover |
| `redaction.manifestUrl` | string | yes | | the location of the masking manifest, which may contain `{version}` |
| `redaction.version` | string | no | | a version to put in place of `{version}` |
| `redaction.versionQuery` | string | no | | a SQL query returning the version to put in place of `{version}` |
| `redaction.versionFallbackToBase` | boolean | no | `false` | whether a manifest missing for a version is sought at that version's `major.minor.0` |

A duration is written as a span of time such as `10m` or `2h`, and a quantity as a Kubernetes quantity.
`redaction.version` and `redaction.versionQuery` are mutually exclusive.

Its status has these members, each optional:

| member | type | meaning |
| --- | --- | --- |
| `phase` | string | `Pending`, `Restoring`, `Ready` or `Failed` |
| `currentRestore` | string | the name of the restore the replica serves from |
| `previousRestore` | string | the name of the restore it served from before |
| `serviceName` | string | the name of the replica's Service |
| `lastRestoreCompletedAt` | time | when the last restore completed |
| `nextScheduledRestore` | time | when the schedule next triggers a restore |
| `latestAvailableSnapshot` | string | the latest snapshot available to restore |
| `canopyDesiredSnapshotId` | string | the snapshot the worklist names, a change in which triggers a restore |
| `verifiedSnapshotId` | string | the last snapshot an ephemeral replica restored and tore down |
| `connectionInfo` | object | where to connect to the replica |
| `connectionInfo.host` | string | the host |
| `connectionInfo.port` | integer | the port |
| `connectionInfo.database` | string | the database |
| `connectionInfo.username` | string | the analytics user's name |
| `connectionInfo.passwordSecret` | string | the name of the Secret holding its password |
| `queuePosition` | integer | the replica's position in the queue of restores |
| `conditions` | array of condition | Kubernetes conditions |
| `scheduleInputHash` | string | a hash of the inputs `nextScheduledRestore` was computed from |
| `schemaMigrationJob` | string | the name of the Job carrying the persistent schemas across |
| `schemaMigrationPhase` | string | `active`, `complete`, `partial`, `timeout-skipped` or `failed: <reason>` |
| `persistentSchemaDataSize` | quantity | the size of the persistent schemas as measured when they were last carried across |
| `consecutiveRestoreFailures` | integer | the number of restores that have failed in a row |
| `redactionPhase` | string | `active`, `complete`, `partial` or `failed: <reason>` |
| `redactionVersion` | string | the manifest version the last redaction resolved |
| `redactionColumnsApplied` | integer | the number of columns the last redaction masked |

### PostgresPhysicalRestore

A `PostgresPhysicalRestore` is one restore.
Its specification has these members:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `replica.name` | string | yes | the name of the replica the restore belongs to |
| `snapshot` | string | yes | the snapshot restored |
| `snapshotSize` | quantity | yes | the size of the snapshot |
| `snapshotTime` | string | no | when the snapshot started, as an ISO 8601 timestamp |
| `storageSize` | quantity | yes | the size of the restore's volume |
| `migrateTo` | object | no | the version whose migrations the restore applies, as on the replica |
| `builderImage` | string | no | the image that builds a reporting schema against the restore |
| `rank` | string | no | the environment the reporting schema is built for |

PGRO MUST copy `migrateTo`, `builderImage` and `rank` from the replica when it creates the restore, and MUST NOT change them on the restore afterwards.

> [!NOTE]
> A target that moves while a restore is under way would otherwise change the version that restore reports having tested.

Its status has these members, each optional:

| member | type | meaning |
| --- | --- | --- |
| `phase` | string | `Pending`, `Restoring`, `Migrating`, `Ready`, `Switching`, `Active` or `Failed` |
| `runId` | string | the run identifier sent with the restore's credential requests and its report |
| `postgresVersion` | string | the version of Postgres the data was restored into |
| `createdAt` | time | when the restore was created |
| `restoredAt` | time | when the restore Job completed |
| `activatedAt` | time | when the replica switched over to the restore |
| `restoreJob` | Job status | the restore Job |
| `migrationJob` | Job status | the migration Job |
| `migrationBaseline` | string | the time of the newest migration batch already in the snapshot when the migration Job was created |
| `migrationResult` | object | the outcome of the migrations |
| `migrationResult.totalElapsedSeconds` | integer | whole seconds the migration Job took |
| `migrationResult.failedMigration` | string | the migration that failed |
| `migrationResult.error` | string | the account of that failure |
| `migrationResult.dataBytesBefore` | integer | the size of the database before the migrations |
| `migrationResult.dataBytesAfter` | integer | the size of the database after them |
| `migrationResult.timings` | array | one entry for each migration that ran, in order, with its `name` and `elapsedSeconds` |
| `migrationResult.lookupRebuildElapsedSeconds` | integer | whole seconds the work after the migrations took |
| `migrationResult.lookupRebuildTimings` | array | one entry for each step of that work, in order, with its `name`, `rows` and `elapsedSeconds` |
| `schemaBuildResult` | object | the outcome of the reporting-schema build |
| `schemaBuildResult.built` | boolean | whether the build produced a schema |
| `schemaBuildResult.error` | string | the account of a failure |
| `schemaBuildResult.totalElapsedSeconds` | integer | whole seconds the build took |
| `schemaBuildResult.schemaBytes` | integer | the size of the schema the build produced |
| `schemaBuildResult.artifacts` | array of string | the identifiers of the artifacts the build registered |
| `schemaBuildJob` | string | the name of the build Job |
| `schemaBuildAttempts` | integer | the number of times the build has been attempted |
| `pvc` | string | the name of the restore's volume claim |
| `deployment` | string | the name of the restore's Deployment |
| `credentialsSecret` | string | the name of the replica's credentials Secret |
| `conditions` | array of condition | Kubernetes conditions |

A Job status has a `name`, a `phase` and an optional `completedAt`.
