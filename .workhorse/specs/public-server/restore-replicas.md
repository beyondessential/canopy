---
id: RST
---

# Managed restore replicas

These requirements apply to the replicas Canopy declares and keeps restored from a group's latest backups through a restore consumer, the endpoints of the [backup API](backup.md) a restore consumer calls, and the restore-verification, migration-test and redaction checks those replicas produce.

## Terminology

### Restore consumer

A [device](../overview.md#device) holding Write on restore replica work, which restores backups into replicas as Canopy directs and reports the outcome of each.

### Replica

A database restored from one [machine](../overview.md#machine)'s backup of one backup type, for one declaration.

### Declaration

The record by which Canopy asks a restore consumer to maintain replicas of a group's backups.

### Worklist

The set of replicas Canopy asks one restore consumer to act on at the time it asks.

### Intent

A named way of handling a replica, which a restore consumer advertises and a declaration selects.

### Semantic

A behaviour of Canopy's that a restore consumer opts an intent into.

### Gap

A declaration whose intent its restore consumer does not advertise, or an application a redacting declaration covers that cannot be redacted.

### Overdue bound

The longest time a declaration lets one of its replicas go without meeting the health expectation of its intent.

### Candidate version

The version an application is tested against ahead of an upgrade.

### Ask

An administrator's request that an environment's data be tested against its open plan.

### Verdict

The standing of one application's data against one version: not tested, passed or failed.

### Masking manifest

The document a product publishes for one of its versions, naming the columns to mask and how each is masked.

## Authorisation

A restore consumer authenticates as a device (see [DTR](../private-server/device-trust.md#authentication)) bound to no machine.
Canopy MUST refuse a request to register capabilities, fetch the worklist or obtain credentials from a device not holding Write on restore replica work (see [ACCROL](../private-server/access/roles.md#the-catalogue)).
Canopy MUST refuse a report of a restore verification, a migration test or a redaction check from a device not holding Write on restore-health reports.
Canopy MUST refuse every request of this specification from a device bound to a machine.

Canopy MUST NOT issue credentials that permit writing to a backup repository through the endpoints of this specification (see [BAK](backup.md#credentials)).

> [!NOTE]
> The refusal is Canopy's and does not depend on the conduct of the restore consumer, so a compromised restore consumer cannot write to or poison a repository.

A restore consumer is authorised for a pair of group and backup type while it holds an enabled declaration of that group and type.
Canopy MUST NOT hold any other grant of access for a restore consumer.
Canopy MUST refuse a credential request or a report for a pair of group and backup type the calling restore consumer is not authorised for.

## Consumer capabilities

A restore consumer MUST register the intents it can satisfy when it starts and whenever that set changes.
Registration is `POST /restore-capabilities`, with this body:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `intents` | array of intent descriptor | yes | every intent the restore consumer can satisfy |

An intent descriptor has these members:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `intent` | string | yes | the intent's name |
| `description` | string | no | text presented to an operator choosing an intent |
| `semantics` | array of string | no | the [semantics](#semantics) the intent opts into; empty when absent |
| `params` | object | no | the intent's [parameter](#parameters) schema, each member a parameter's name and its value a parameter descriptor; empty when absent |

A parameter descriptor has these members:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `type` | string | yes | one of `duration`, `bytes`, `boolean`, `integer`, `text` |
| `default` | any JSON value | no | the value sent for a replica whose declaration leaves the parameter unset |

Canopy MUST answer a registration with `204` and no body.
Canopy MUST replace the restore consumer's whole advertised set with the registered one.
Canopy MUST accept any intent name, and MUST NOT attach behaviour to an intent's name.

The operator interface MUST offer, when a replica is declared, the intents the chosen restore consumer advertises, each with its description and its parameters.
Canopy MUST NOT put on a restore consumer's worklist an entry whose intent that restore consumer does not advertise.

An enabled declaration whose intent its restore consumer does not advertise is a gap.
Canopy MUST present the gap on the declaration.
Canopy MUST NOT raise a check for a declaration being a gap.

### Semantics

| semantic | behaviour |
| --- | --- |
| `check` | Canopy expects a report for each replica of the intent and holds each to its overdue bound |
| `once` | Canopy dispatches a given snapshot to a replica of the intent at most once |
| `url` | Canopy presents the link to the running replica that each report of the intent carries |
| `migrate` | Canopy names a target version for each replica of the intent, whose schema migrations the restore consumer applies |
| `reporting-schema` | Canopy has a Tamanu reporting schema built from each replica of the intent |
| `redact` | Canopy offers redaction on each declaration of the intent |

Canopy MUST store every semantic a restore consumer registers.
A semantic absent from this table MUST NOT change Canopy's behaviour.

Canopy MUST NOT raise a check for a replica of an intent that does not carry `check`.

For an intent carrying `once` and not `migrate`, Canopy MUST omit a replica from the worklist while the latest snapshot of its machine and backup type is the snapshot of that replica's most recent healthy report.
For an intent that does not carry `once`, a healthy report MUST NOT take a replica off the worklist.

A report of an intent carrying `url` MUST carry the link as the `url` member of its `health_details`.

The `migrate` semantic is specified under [Pre-upgrade migration testing](#pre-upgrade-migration-testing), and the `redact` semantic under [Redaction](#redaction).

A restore consumer MUST opt an intent carrying `reporting-schema` into `migrate` as well.
The dispatch of a reporting-schema build, the declarations a build is dispatched for, and the settling of a build are specified in [RPT](reporting-schemas.md#the-build-contract).

### Parameters

A parameter's value is typed by its descriptor:

| type | value |
| --- | --- |
| `duration` | a non-negative whole number of seconds |
| `bytes` | a non-negative whole number of bytes |
| `boolean` | a JSON boolean |
| `integer` | a JSON whole number |
| `text` | a JSON string |

Every parameter is optional, and JSON `null` MUST be accepted for a parameter of any type.
Where the restore consumer advertises the declaration's intent, Canopy MUST refuse to save a declaration carrying a value that names no parameter of the intent's schema, or a value that does not match its parameter's type.
Canopy MUST store the values with the declaration.
Canopy MUST NOT interpret a parameter's value beyond its type, other than a parameter this specification assigns to Canopy.

A worklist entry MUST carry one resolved value for each parameter its intent advertises, and for no other.
The resolved value is the declaration's value where it is set, otherwise the parameter's default, otherwise JSON `null`.
Canopy MUST keep a stored value whose parameter the intent has stopped advertising.

Canopy resolves the value of a parameter this specification assigns to it (see [Redaction](#redaction)).
Canopy MUST discard a value an operator supplies for such a parameter, and MUST NOT send a value stored with the declaration for one.

## Declared replicas

Canopy MUST NOT create a declaration other than at an administrator's request.
Canopy MUST offer an [administrator](../overview.md#administrator) to edit every field of a declaration, to enable and disable it, and to delete it.
Canopy MUST audit the creation, each edit and the deletion of a declaration (see [AUD](../platform/audit-log.md)).

| field | meaning |
| --- | --- |
| restore consumer | the restore consumer that maintains the declaration's replicas |
| group | the [group](../overview.md#group) whose repository holds the backups |
| machine | one machine of the group, or none where the declaration covers every machine of the group |
| type | the backup type to restore |
| intent | the intent the declaration's replicas are handled under |
| name | the name its replicas go by |
| parameter values | values for the intent's parameter schema |
| redacts | whether its replicas are de-identified (see [Redaction](#redaction)) |
| publishes schemas | whether it publishes its group's reporting schema (see [RPT](reporting-schemas.md#the-build-contract)) |
| tests on request | whether a migrating declaration tests only at an ask (see [Dispatching a migration test](#dispatching-a-migration-test)) |
| overdue bound | optional; a declaration with none is never overdue (see [Alerting](#alerting)) |
| enabled | whether the declaration is dispatched and authorises its restore consumer |

Canopy MUST trim a declaration's name and MUST refuse one that is blank.
Canopy MUST refuse a declaration whose name another declaration of the same restore consumer holds.
Canopy MUST NOT hold a declaration to any other uniqueness: several declarations MAY share a group, machine, type and intent.
Canopy MUST refuse a declaration that redacts under an intent that does not carry `redact`.

A declaration naming a machine covers that machine while it is live and in the declaration's group.
A declaration naming no machine covers every live machine of its group, and Canopy MUST follow the group's membership without an operator's action.
Each machine a declaration covers has one replica of that declaration, which Canopy MUST dispatch, record reports for and alert on apart from every other replica.
A machine covered by two declarations has two replicas.

A report names the declaration it concerns.
Canopy MUST record, with each report, the name its declaration had when the report arrived.
Canopy MUST keep the reports of a deleted declaration, each with its group, machine, type, intent and recorded name.

## The worklist

A restore consumer fetches its worklist with `GET /restore-worklist`.
Canopy MUST answer with the complete set of entries for the calling restore consumer, computed at the time of the request, as a JSON array.

Canopy MUST compute the worklist from the restore consumer's enabled declarations whose intent it advertises, one entry for each replica the restore consumer is to act on.
Canopy MUST omit every entry of a group whose backup configuration is not ready (see [BKO](../private-server/backup.md#lifecycle-and-provisioning)).

| member | type | meaning |
| --- | --- | --- |
| `replica_id` | UUID | the declaration |
| `group_id` | UUID | the declaration's group |
| `machine_id` | UUID | the machine whose backup is restored |
| `server_id` | UUID | the value of `machine_id` (see [API](../platform/api-compatibility.md#renaming-a-field)) |
| `type` | string | the backup type |
| `intent` | string | the intent |
| `name` | string | the declaration's name |
| `overdue_after_seconds` | integer or null | the overdue bound in whole seconds |
| `params` | object | the resolved [parameter](#parameters) values |
| `snapshot_id` | string or null | the snapshot to restore (see [Snapshot authority](#snapshot-authority)) |
| `snapshot_at` | string or null | when that snapshot's backup run was reported, as an RFC 3339 timestamp |
| `storage` | string | the kind of object storage, always `s3` |
| `bucket` | string | the bucket holding the group's repository |
| `prefix` | string | the key prefix the repository lives under |
| `region` | string | the bucket's region |
| `target_version` | string or null | for a `migrate` intent, the version whose migrations to apply |
| `target_version_id` | UUID or null | Canopy's identifier of that version |
| `application_type` | string | for a `migrate` intent, the type of the application whose candidate version the entry carries; absent otherwise |
| `rank` | string or null | for a reporting-schema build, the environment the schema is built for (see [RPT](reporting-schemas.md#the-build-contract)) |

`snapshot_id` and `snapshot_at` are null where Canopy knows of no successful backup of the machine and type.
An entry MUST NOT carry a storage credential or the repository password.

A restore consumer MUST reconcile the worklist against the replicas it runs, creating, refreshing and tearing down replicas until the two match.
A restore consumer MUST tear down a replica that has left the worklist.
A restore consumer MAY restore less often than backups are produced, and MAY skip every snapshot between the one it last restored and the one the worklist names.

### Snapshot authority

The snapshot Canopy names for a machine and backup type MUST be the snapshot of that machine's most recent successful backup run of that type.
The operator interface MUST present the same snapshot as the machine's latest.

## Credentials

A restore consumer obtains credentials for one group and backup type with `POST /restore-credentials`:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `group` | UUID | yes | the group whose repository is read |
| `type` | string | yes | the backup type |
| `run_id` | UUID | no | an identifier the restore consumer mints for the run, and sends again with the run's report |

Canopy MUST answer `200` with:

| member | type | meaning |
| --- | --- | --- |
| `credentials` | object | temporary object-storage credentials |
| `credentials.Version` | integer | always `1` |
| `credentials.AccessKeyId` | string | the access key identifier |
| `credentials.SecretAccessKey` | string | the secret access key |
| `credentials.SessionToken` | string | the session token |
| `credentials.Expiration` | string | when the credentials expire, as an RFC 3339 timestamp |
| `repo_password` | string | the repository password |

The credentials MUST permit reading the group's repository and MUST NOT permit writing, overwriting or deleting any object.
The credentials MUST expire no more than one hour after they are issued.
A restore consumer MUST request fresh credentials as a restore outlasts them.

Canopy MUST refuse the request:

| status | condition |
| --- | --- |
| `403` | the restore consumer is not authorised for the group and type |
| `409` | the group's backup configuration is not ready |
| `502` | the credential issuer or the secret store did not supply the credentials |

A `403` is definitive, and a restore consumer MUST report it as a failure and MUST NOT treat it as transient.

Canopy MUST audit each issuance (see [AUD](../platform/audit-log.md)).
Canopy MUST record the `run_id` on the issuance.
Canopy MUST NOT issue a restore consumer a storage credential for anything it publishes (see [RPT](reporting-schemas.md#the-build-contract)).

## Restore-health reporting

A restore consumer MUST report the outcome of each restore attempt, successful or not, with `POST /restore-verification`:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `replica_id` | UUID | yes | the declaration, from the worklist entry |
| `group` | UUID | yes | the group whose backup was restored |
| `machine_id` | UUID | one of the two | the machine whose backup was restored |
| `server_id` | UUID | one of the two | the machine, under the name the worklist entry also carries it by |
| `type` | string | yes | the backup type |
| `intent` | string | yes | the intent |
| `snapshot_id` | string | no | the snapshot restored; absent where the attempt failed before one was selected |
| `outcome` | string | yes | `success` or `failure` |
| `error` | string | no | a description of the failure |
| `replica_healthy` | boolean | yes | whether the restored database started and passed the restore consumer's readiness checks |
| `postgres_version` | string | no | the version of the Postgres server the data was restored into |
| `observed_at` | string | yes | when the result was observed, as an RFC 3339 timestamp |
| `s3_sent_raw_bytes` | integer | no | bytes sent to object storage, with protocol overhead |
| `s3_sent_payload_bytes` | integer | no | bytes of object payload sent |
| `s3_received_raw_bytes` | integer | no | bytes received from object storage, with protocol overhead |
| `s3_received_payload_bytes` | integer | no | bytes of object payload received |
| `health_details` | any JSON value | no | health data of the restore consumer's choosing |
| `run_id` | UUID | no | the identifier sent with the run's credential requests |
| `migration` | object | no | the [migration test report](#migration-test-report), under a `migrate` intent |
| `reporting_schema` | object | no | the build report (see [RPT](reporting-schemas.md#build-report)) |
| `redaction` | object | no | the [redaction report](#redaction-report), for a replica that redacts |

Canopy MUST answer a recorded report with `204` and no body.
Canopy MUST refuse a report:

| status | condition |
| --- | --- |
| `400` | the report names the machine in both `machine_id` and `server_id`, or in neither |
| `403` | the restore consumer is not authorised for the group and type |
| `404` | the machine does not exist |
| `403` | the machine is not in the reported group |
| `404` | the declaration does not exist |
| `403` | the declaration is another restore consumer's |

A report is healthy where its `outcome` is `success` and `replica_healthy` is true.
A restore consumer MUST report a failure at any stage as unhealthy: the restore, the database failing to start, or a readiness check failing.

Canopy MUST store `health_details` as sent and MUST present it to operators without interpreting it, other than the `url` member of an intent carrying `url`.
Canopy MUST retain every report.

Canopy MUST derive a restore's duration as the interval between the first credential issuance of its run and the arrival of its report.
The operator interface MUST present a run for which credentials were issued and no report has arrived as in progress while its credentials remain valid, and afterwards as a restore whose outcome is unknown.
Canopy MUST present such runs for every intent, including one that does not carry `check`.
Canopy MUST NOT derive a restore from an issuance to the device of one of the group's machines (see [BAK](backup.md#the-restore-window)).

## Pre-upgrade migration testing

A restore consumer MUST apply, to each replica of an intent carrying `migrate`, the schema migrations of the target version its worklist entry names.
A restore consumer MUST obtain those migrations from the version's published artifacts (see [ART](../platform/artifacts.md)).
A restore consumer MUST opt an intent carrying `migrate` into `check` as well.

> [!NOTE]
> An entry of a `migrate` intent is withheld from a machine with no candidate version, so an intent that both verified backups and migrated would leave unverified the backups of every application outside Tamanu and of every environment with no open plan.
> A migrated replica sits at a version its group is not running, so an intent that keeps a replica for querying and also migrated it to a candidate version would hand an operator a schema that does not match production.

### Candidate versions

An application's candidate version is the target version of its environment's open plan (see [UPG](../private-server/upgrade-plans.md#a-plan)), where that version is published.
Canopy MUST NOT derive a candidate version from any other source, and MUST NOT take one from an operator for an application.

An application has no candidate version where any of these holds:

- its environment has no open plan;
- it is [pending](../overview.md#pending) (see [GRP](../servers/groups.md#environments));
- its plan's target version is not published;
- it does not run Tamanu.

A migration test MUST restore the snapshot of the machine the application runs on and apply that application's candidate version's migrations to it.

> [!NOTE]
> Migrations are applied in sequence, so one test against the plan's target applies every migration between the snapshot's version and the target.

### Dispatching a migration test

Canopy MUST omit from the worklist a replica of a `migrate` intent whose machine carries no application with a candidate version.
An entry of a `migrate` intent MUST name the target version and the type of the application whose candidate version it is.
A restore consumer MUST send that application type back in its report.
Where a report names no application type, Canopy MUST attribute it to the application on the machine that the reported version identifies, and MUST refuse a report it cannot attribute to one application.

A declaration of a `migrate` intent tests either on the schedule or on request.
For an intent carrying `migrate`, the `once` semantic is keyed to the pair of the latest snapshot and the target version.
That pair is due:

- under a declaration on the schedule, as the schedule below defines, or from an ask, whichever is earlier;
- under a declaration on request, from an ask and at no other time.

Canopy MUST put a replica of an intent carrying `migrate` and `once` on the worklist while its pair is due, and MUST omit it otherwise.
Canopy MUST omit a replica of a declaration on request while no ask is held for it.
Canopy MUST treat a declaration that builds reporting schemas as testing no plan.

On the schedule, a pair is due where its snapshot has no verdict for the version and either of these holds:

- no test of the machine against the version has reported, or the most recent one reported seven days ago or more;
- the environment's plan starts within 24 hours, and no test of the machine against the version has reported since 24 hours before that start.

A plan starts at the opening of its window where it records an hour, and otherwise at the start of its planned day in UTC.
Canopy MUST count the time since a test from when its report reached Canopy, and MUST NOT count it from a time the restore consumer states.
A pair whose snapshot has a verdict for the version MUST NOT fall due on the schedule, whether that verdict is a pass or a failure.

> [!NOTE]
> A migration that fails against a fixed snapshot fails the same way on every attempt, and each attempt costs a full restore.
> Backups that have stopped arriving would otherwise spend a restore each week on a verdict already held.

Canopy MUST offer an administrator to ask for a test.
The operator interface MUST offer the ask from a group's header in the upgrades view, for each of the group's planned environments that is set up for testing (see [UPG](../private-server/upgrade-plans.md#the-dashboard)), and from an application's row on the group's page, for that application's environment.
An ask MUST cover every machine of its environment that a testing declaration restores and that carries an application the plan gives a candidate version.
An ask MUST NOT cover a machine no testing declaration restores.

An ask MUST make each machine it covers due against its latest snapshot, including a machine whose pair already has a verdict.
An ask MUST NOT delay a test the schedule already owes.
Canopy MUST hold an ask for a machine until a verdict for that machine and version arrives from a test that began after the ask.
Until then, the operator interface MUST present the ask as waiting wherever it offers one.
A test begins when its restore consumer is first issued credentials for its run.
Canopy MUST take a report naming no run to have begun its migration's elapsed time before the time it was observed.

An ask belongs to the plan it was made under, and MUST NOT dispatch anything once that plan is met, withdrawn or replaced.

A report whose restore failed and which names no failed migration records no verdict.
Such a report MUST leave its pair due and its ask held.

### Migration test report

The `migration` member of a report has these members:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `target_version` | string | one of the two | the version whose migrations were applied, as semver |
| `target_version_id` | UUID | one of the two | that version, by the identifier the worklist entry carried |
| `application_type` | string | no | the type of the application whose candidate version was tried, from the worklist entry |
| `total_elapsed_seconds` | integer | yes | whole seconds the migration run took |
| `failed_migration` | string | no | the migration that failed |
| `error` | string | no | the migration runner's account of the failure |
| `data_bytes_before` | integer | yes | the size of the data before the migrations ran |
| `data_bytes_after` | integer | yes | the size of the data after they ran |
| `timings` | array | yes | one entry for each migration that ran, in the order they ran |
| `timings[].name` | string | yes | the migration's name |
| `timings[].elapsed_seconds` | integer | yes | whole seconds the migration took |
| `post_migration_elapsed_seconds` | integer | no | whole seconds the application's work after its migrations took |
| `post_migration_timings` | array | no | one entry for each step of that work which did something, in the order they ran |
| `post_migration_timings[].name` | string | yes | the step's name |
| `post_migration_timings[].rows` | integer | no | the rows the step wrote |
| `post_migration_timings[].elapsed_seconds` | integer | yes | whole seconds the step took |

Canopy MUST read `target_version` in preference to `target_version_id` where a report carries both.
Canopy MUST refuse a report that carries neither, or whose `target_version` names no version Canopy holds.
Canopy MUST refuse a report that carries `post_migration_timings` without `post_migration_elapsed_seconds`.
Canopy MUST keep no more than the first 2000 characters of `error`.
A restore consumer MUST NOT put a credential or a connection string in `error`.

The report's `outcome` and `replica_healthy` describe the restore, and `failed_migration` describes the migrations.
A restore consumer MUST report a restore that came up healthy and whose migrations then failed as a healthy restore naming the failed migration.

A restore consumer MUST report the work an application does after its migrations apart from the migrations, where the version records it.
Where a version records only the total, the report carries no steps.

### Verdicts

Canopy MUST derive a verdict for each pair of an application and its candidate version, from the most recent test of the application's machine against that version.
The verdict is passed where that test's restore succeeded and it names no failed migration, failed where it names a failed migration, and not tested where no test has recorded a verdict.
A later test of the same pair MUST supersede the verdict, and Canopy MUST keep the reports it supersedes.

An application is set up for testing where a declaration that tests its plan restores its machine.
The operator interface MUST present verdicts per group.
The operator interface MUST list each application set up for testing with its verdict.
The operator interface SHOULD count the remaining applications on one line, and SHOULD list them on request.
Where every listed application has the same candidate version, the operator interface SHOULD name that version once beside the heading.

The operator interface MUST present a verdict with the snapshot it was reached against and the time its test reported.

The operator interface MUST present whether a test is under way beside the verdict, and MUST NOT replace the verdict with it.
A test is under way, or has ended without reporting, as [Restore-health reporting](#restore-health-reporting) defines for any run.

### Version readiness

Where a test fails and names the migration that failed, Canopy MUST record a known issue against the target version, naming the application and the migration.
A known issue recorded this way MUST have the same effect on the version's rollout as one an operator files (see [ART](../platform/artifacts.md#offered-artifacts)).
A `failed_migration` that is blank or `unknown` names no migration.
Canopy MUST NOT record a known issue for a failed test that names no migration.
Such a test still stands as its pair's verdict.

Canopy MUST NOT clear a known issue because a later test passes.
Clearing a known issue MUST be an operator's action.

## Redaction

A restore consumer MAY serve a replica of an intent carrying `redact` with its data de-identified.
Canopy MUST offer redaction as an option on each declaration of such an intent.
A declaration MUST NOT redact unless an administrator has set it to.
A restore consumer MUST serve a replica that does not redact with its data as restored.

Canopy owns these parameters of an intent carrying `redact`, and resolves each the intent advertises:

| parameter | type | value for a redacting replica |
| --- | --- | --- |
| `redaction_manifest_url` | `text` | the location of the product's masking manifests, with `{version}` standing for the version |
| `redaction_version_query` | `text` | the SQL query that reads the application's version out of the restored data |
| `redaction_version_fallback_to_base` | `boolean` | whether a manifest missing for a version is sought at that version's `major.minor.0` |

Canopy MUST send each of these as JSON `null` for a replica that does not redact.
A restore consumer MUST NOT redact a replica whose `redaction_manifest_url` is null.

### The masking manifest

Canopy MUST hold, for each product it can redact, the three values above (see [APP](../servers/application-types.md)).
Canopy MUST resolve them from the applications on the machine being restored, at the time the worklist is computed.
Canopy MUST NOT take a masking manifest's location from an operator.

A restore consumer MUST resolve the version against the data it restored, and MUST fetch the masking manifest of that version.

> [!NOTE]
> The version of a snapshot's data is not necessarily the version its application reports running at the time of the restore.

Canopy MUST omit from the worklist a replica of a redacting declaration whose machine carries no application of a product with masking manifests.
Canopy MUST present each application a redacting declaration covers whose product has no masking manifests as a gap on the declaration.

> [!NOTE]
> A replica restored unredacted in place of a redacted one exposes the data the declaration was made to withhold.

Canopy MUST check each product's manifest location against the artifacts published for the version each covered application reports running.
Canopy MUST present an application whose reported version has no published masking manifest as a gap on the declaration.
Canopy MUST NOT present as a gap an application it holds no reported version for.

### Redaction report

The `redaction` member of a report has these members:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `outcome` | string | yes | `complete`, `partial` or `failed` |
| `manifest_version` | string | no | the version resolved into the manifest's location |
| `columns_masked` | integer | no | the columns the manifest masked |
| `columns_skipped` | integer | no | the columns the manifest named and could not mask |
| `error` | string | no | a description of the failure |

An outcome of `complete` means every column the manifest named was masked.
An outcome of `partial` means the manifest was applied and some of its columns were not masked.
An outcome of `failed` means no masking took effect.

A restore consumer MUST NOT serve a redacting replica whose redaction is neither `complete` nor `partial`.
A restore consumer whose redaction failed MUST leave the replica serving the data it served before.
A restore consumer MUST report the restore's health as it found it, whatever the redaction's outcome.
A restore consumer MUST report a failed redaction when it fails.

The operator interface MUST present each replica's redaction outcome beside its restore health.

## Alerting

Canopy MUST file the checks of this section itself, from a periodic sweep.
A report MUST take effect on these checks at the next sweep.
Each check MUST default to a warning that does not escalate (see [BKJ](../jobs/backup.md#alerting)).
Each check is subject to the gates of any check on its target (see [CHK](../monitoring/checks.md#monitoring-gate)).

| check | target | instances |
| --- | --- | --- |
| `restore-verification` | the machine | each of the machine's replicas |
| `redaction` | the machine | each of the machine's replicas that has reported a redaction outcome |
| `migration-test` | the application | each replica holding a verdict, or due a test, for the application |

Each check MUST be one check on its target with its replicas as instances (see [CHK](../monitoring/checks.md#checks-with-instances)).
Canopy MUST NOT put a backup type, an intent, a declaration's name or a version in a check's name.

An instance's key MUST be the replica's backup type, intent and declaration name joined by `:`, with each `%` within a part written `%25` and each `:` written `%3A`.
The detail of every instance MUST carry:

| field | value |
| --- | --- |
| `type` | the backup type |
| `intent` | the intent |
| `replica_key` | the backup type and the intent, joined as `<type>:<intent>` |
| `replica` | the declaration's name |

> [!NOTE]
> A policy rule condition reads one field, so `replica_key` is the field by which one rule matches a replica's type and intent together.
> A silence for a single replica names its instance key (see [CHK](../monitoring/checks.md#silencing-one-instance)).

### Replicas of a machine

A machine's replicas are derived at each sweep.
A live machine has a replica for each enabled declaration covering it, whether or not the declaration's restore consumer advertises its intent.
A live machine also has a replica for each report Canopy holds about it, while an enabled declaration of the report's group, backup type and intent exists.
A replica that neither rule derives MUST stop being an instance, and Canopy MUST NOT hold a finding against it.
Canopy MUST recover a check whose target has no instance left.

> [!NOTE]
> A restore consumer cannot report on a replica no declaration asks for, so a finding held against one could never recover.

### Restore verification

An instance of `restore-verification` MUST observe failed where the replica's latest report is not healthy or the replica is overdue, and passed otherwise.
The instance's detail MUST also carry `snapshot_id`, `overdue`, `latest_snapshot_unverified` and `why`.
A replica of an intent carrying `migrate` MUST NOT be an instance of `restore-verification` until Canopy holds a report for it.

A replica is overdue only where its intent carries `check` and its declaration has an overdue bound.
A replica of an intent carrying `once` and not `migrate` is overdue where the latest snapshot of its machine and type is not the one its most recent healthy report verified, and that snapshot's backup run was reported longer ago than the bound.
A replica of an intent carrying neither `once` nor `migrate` is overdue where its most recent healthy report was observed longer ago than the bound, or it has no healthy report.

### Migration test

An instance of `migration-test` MUST observe a warning where the replica's latest verdict is failed, or where a pair the replica is due to test has gone untried for longer than its declaration's overdue bound.
An instance MUST observe passed where the replica's latest verdict is passed and no due pair has gone untried past the bound.
The instance's detail MUST also carry `target_version`, `failed_migration`, `snapshot_id` and `why`.
Where a failed test named no migration, the instance MUST say so.

A declaration on request MUST NOT be overdue without an ask.
A recorded verdict MUST keep its instance whatever declares the replica, until a later verdict supersedes it.

### Redaction check

An instance of `redaction` MUST observe a warning where the replica's latest report carries a redaction outcome of `partial` or `failed`, and passed where it is `complete`.
A replica whose latest report carries no redaction outcome MUST NOT be an instance of the check.
The instance's detail MUST also carry `outcome`, `manifest_version`, `columns_masked`, `columns_skipped`, `error` and `why`.
