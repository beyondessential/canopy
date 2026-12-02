---
id: BAK
---

# Device backups

These requirements apply to the endpoints of the backup API, the section of the Canopy API for backups and their restoration, through which a [machine agent](../overview.md#machine-agent) registers the backups it can run, obtains short-lived credentials and the repository coordinates for a run, reports the run's progress, and reports its outcome.

## Terminology

### Backup type

A name under which a machine agent registers a kind of backup it can run, and under which Canopy schedules backups, issues credentials and tracks snapshots.

### Purpose

The use a run makes of a group's backup storage, `backup` or `restore`.

### Run

One attempt at a backup or a restore of one backup type on one machine, named by a run identifier the machine agent mints when it starts.

### Snapshot moment

The moment a run froze the data it backs up, as distinct from the moment the run finished uploading and the moment Canopy received its report.

## Authentication and resolution

Canopy MUST admit a request to an endpoint of this specification only when it is authenticated as a [device](../overview.md#device) holding the machine role or the admin role (see [DTR](../private-server/device-trust.md#authentication)).
The backup API's endpoints for a restore consumer are defined by [RST](restore-replicas.md#authorisation).

Canopy MUST resolve every request from the authenticated device: the machine the device belongs to, that machine's group, and the group's [backup configuration](../private-server/backup.md#backup-configuration).
Canopy MUST NOT take the device, the machine or the group from a request body.
Resolution MUST stop at the machine and MUST NOT read the applications on it.

Canopy MUST refuse a request from a device that belongs to no live machine.
Canopy MUST refuse a request where the machine belongs to no group.

A machine agent MUST NOT hold storage credentials other than those Canopy issued it for a run.

## Capabilities

A machine agent registers the backup types it can run on its machine with `POST /backup-capabilities`.

| member | type | required | meaning |
| --- | --- | --- | --- |
| `types` | array of string | yes | the backup types the machine agent can run |

Canopy MUST answer a registration it accepts with status 204 and no body.

Canopy MUST record each type the machine has not registered before, enabled where that type's fleet-wide default enables it and disabled otherwise.
Canopy MUST record a type that has no fleet-wide default as disabled.
Canopy MUST leave a type the machine has already registered enabled or disabled as an operator set it (see [BKO](../private-server/backup.md#participation-and-on-demand)).
Canopy MUST NOT require the group's backup configuration to be ready in order to accept a registration.

Canopy MUST treat a backup type as an opaque name.
Canopy MUST NOT derive from a backup type the data a backup of that type captures, nor the application a snapshot belongs to.

## Credentials

A machine agent requests credentials for a backup type and a purpose with `POST /backup-credentials`.

| member | type | required | meaning |
| --- | --- | --- | --- |
| `type` | string | yes | the backup type the credentials are for |
| `purpose` | `backup` or `restore` | no | the purpose the credentials are for, `backup` when absent |
| `run_id` | UUID | no | the run identifier the machine agent minted for the run |

Canopy MUST answer a request it accepts with status 200 and credentials in the AWS `credential_process` output format.

| member | type | meaning |
| --- | --- | --- |
| `Version` | integer | always `1` |
| `AccessKeyId` | string | the temporary access key identifier |
| `SecretAccessKey` | string | the temporary secret access key |
| `SessionToken` | string | the session token that accompanies the key pair |
| `Expiration` | RFC 3339 timestamp in UTC | the moment the credentials expire |

Canopy MUST issue the credentials by assuming the group's [storage role](../private-server/backup.md#per-group-configuration) under a session policy that confines them to the group's bucket and prefix.
Canopy MUST issue credentials that expire no more than one hour after it issues them.
A machine agent MAY request credentials any number of times for one run.

The session policy MUST grant these actions and no others.

| purpose | on objects under the prefix | on the bucket | on the bucket, for keys under the prefix |
| --- | --- | --- | --- |
| `backup` | `s3:GetObject`, `s3:PutObject`, `s3:DeleteObject`, `s3:AbortMultipartUpload`, `s3:ListMultipartUploadParts` | `s3:GetBucketLocation`, `s3:ListBucketMultipartUploads` | `s3:ListBucket` |
| `restore` | `s3:GetObject` | `s3:GetBucketLocation` | `s3:ListBucket` |

Credentials for either purpose MUST NOT permit deleting an object version, bypassing or changing an object's retention, or changing the bucket's object-lock configuration.

> [!NOTE]
> A repository client writes and removes its own metadata, so the backup purpose carries a delete.
> On a versioned, object-locked bucket a delete that names no version writes a delete marker and leaves the locked version in place, so a compromised device cannot destroy backups.

Canopy MUST record every issuance before it returns the credentials.
A machine agent MAY send the run identifier under which it will report the run.
Canopy MUST record a run identifier it is sent on the issuance (see [BKO](../private-server/backup.md#status)).

Canopy MUST refuse credentials for the `backup` purpose unless the type is an enabled capability of the machine, or an operator has queued a one-off backup of that type for the machine (see [BKO](../private-server/backup.md#participation-and-on-demand)).
Canopy MUST refuse credentials for either purpose until the group's backup configuration is ready (see [BKO](../private-server/backup.md#lifecycle-and-provisioning)).
Canopy MUST refuse credentials for either purpose while a rotation of the group's passphrase is in progress (see [BKJ](../jobs/backup.md#passphrase-rotation)).

> [!NOTE]
> Revoking a device (see [DTR](../private-server/device-trust.md#revocation)) ends its access to the backup API.
> Credentials already issued to it stay valid until they expire.

### The restore window

Canopy MUST refuse credentials for the `restore` purpose unless the machine's [restore window](../private-server/backup.md#allowing-a-restore) is open.
The refusal MUST say that restores are to be enabled for the machine in Canopy.

Canopy MUST NOT issue credentials for the `restore` purpose once the window has closed.
Credentials issued while the window was open stay valid until they expire.

> [!NOTE]
> Credentials for the `restore` purpose read the group's entire backup history, the backups of every machine in the group among them.

## Target

A machine agent fetches the coordinates of its group's repository with `GET /backup-target`.
Canopy MUST answer a request it accepts with status 200 and the target.

| member | type | meaning |
| --- | --- | --- |
| `storage` | string | the kind of storage, always `s3` |
| `bucket` | string | the bucket holding the group's repository |
| `prefix` | string | the key prefix the repository lives under, which may be empty |
| `region` | string | the bucket's region, or the Canopy instance's own region where the backup configuration records none |
| `repo_password` | string | the repository passphrase |

A machine agent MUST fetch the target for each run.
A machine agent MUST NOT keep the passphrase beyond the run it was fetched for.
Canopy MUST read the passphrase from its secret store at the time of each request.

Canopy MUST refuse the target until the group's backup configuration is ready.
Canopy MUST refuse the target while a rotation of the group's passphrase is in progress.

## Reporting

A machine agent MUST report the outcome of each run, successful or failed, with one `POST /backup-report`.

| member | type | required | meaning |
| --- | --- | --- | --- |
| `run_id` | UUID | yes | the run identifier |
| `type` | string | yes | the backup type that ran |
| `purpose` | `backup` or `restore` | yes | the purpose of the run |
| `outcome` | `success` or `failure` | yes | whether the run succeeded |
| `error` | string | no | the error, for a run that failed |
| `snapshot_id` | string | no | the identifier of the repository snapshot a successful backup produced |
| `bytes_uploaded` | integer | no | the bytes of backup data the run uploaded |
| `s3_sent_raw_bytes` | integer | no | the bytes of raw traffic the run sent to object storage, protocol and signing overhead included |
| `s3_sent_payload_bytes` | integer | no | the bytes of object payload the run sent to object storage |
| `s3_received_raw_bytes` | integer | no | the bytes of raw traffic the run received from object storage, protocol overhead included |
| `s3_received_payload_bytes` | integer | no | the bytes of object payload the run received from object storage |
| `snapshot_taken_at` | RFC 3339 timestamp | no | the [snapshot moment](#snapshot-moment) |

Canopy MUST answer a report it accepts with status 204 and no body.

Canopy MUST record the run under its run identifier, against the device, machine and group resolved from the request.
Canopy MUST refuse a report whose run identifier it has already recorded a run under.
Canopy MUST NOT require the group's backup configuration to be ready in order to accept a report.

On accepting a report of a backup, Canopy MUST clear any one-off backup an operator queued for the same machine and type, whatever the outcome reported (see [BKO](../private-server/backup.md#participation-and-on-demand)).

## Snapshot moment reporting

A machine agent MAY report a run's snapshot moment as `snapshot_taken_at` on a progress report, on the run's report, or on both.

Canopy MUST record at most one snapshot moment for a run.
The first snapshot moment Canopy receives for a run MUST stand, and a later one MUST NOT replace it.
Canopy MUST store the snapshot moment as the device reported it, and MUST NOT reconcile it against its own clock.

A run whose device reported no snapshot moment has none.
Wherever a snapshot moment is called for and a run has none, Canopy MUST use the time it received the run's report.

> [!NOTE]
> A run may freeze its data beneath the backup engine, before any transfer begins, so the repository does not record the snapshot moment and only the device can supply it.

## Progress

A machine agent MAY report the progress of a run in flight with `POST /backup-progress`, any number of times.

| member | type | required | meaning |
| --- | --- | --- | --- |
| `run_id` | UUID | yes | the run identifier |
| `type` | string | yes | the backup type being run |
| `purpose` | `backup` or `restore` | no | the purpose of the run, `backup` when absent |
| `snapshot_taken_at` | RFC 3339 timestamp | no | the [snapshot moment](#snapshot-moment) |
| `bytes_read` | integer | no | the source bytes read |
| `bytes_hashed` | integer | no | the bytes processed |
| `bytes_uploaded` | integer | no | the bytes uploaded to the repository |
| `bytes_cached` | integer | no | the bytes found already present in the repository |
| `bytes_estimated` | integer | no | the total bytes the run expects to handle |
| `files_done` | integer | no | the files finished |
| `files_estimated` | integer | no | the total files the run expects to handle |
| `errors` | integer | no | the errors encountered |
| `ignored_errors` | integer | no | the errors encountered and ignored |
| `current_path` | string | no | the item the run is working on |
| `s3_sent_raw_bytes` | integer | no | as on a [report](#reporting) |
| `s3_sent_payload_bytes` | integer | no | as on a report |
| `s3_received_raw_bytes` | integer | no | as on a report |
| `s3_received_payload_bytes` | integer | no | as on a report |
| `extra` | object | no | detail specific to the backup engine |

Canopy MUST answer a progress report it accepts with status 204 and no body.

Every counter in a progress report MUST be cumulative from the start of the run.
A machine agent MUST omit a counter it does not measure.
Canopy MUST store `extra` and present it verbatim, and MUST NOT interpret it.

Canopy MUST time each progress report by its receipt, and MUST NOT take that time from the device.
The progress reports of a run form its progress series, which is not part of the run's permanent record (see [BKJ](../jobs/backup.md#housekeeping)).

Canopy MUST record a run that reported no progress as it records any other run.
Canopy MUST NOT require the group's backup configuration to be ready, nor the type to be one it would issue credentials for, in order to accept a progress report.

> [!NOTE]
> A progress report describes a run already under way.
> Refusing it for a group that is not ready would hide the run at the moment something is misconfigured.

Canopy MUST accept no more than 60 progress reports from one device within a five-minute window, and MUST refuse the rest.
Canopy MUST accept a progress report for a run whose report it has already recorded.
A machine agent MUST NOT abandon a run because a progress report was refused.

Where a run's report omits `bytes_uploaded` or an object-storage traffic counter that the run's progress series carries, Canopy MUST record the last value in the series for it.
A figure the run's report supplies MUST stand over the progress series.

## Failure contract

Canopy MUST answer each refusal with the status the table gives, and a problem details body whose `type` is the one the table gives.

| status | `type` | condition | endpoints |
| --- | --- | --- | --- |
| 412 | `/errors/device-has-no-server` | the device belongs to no live machine | all |
| 409 | `/errors/conflict` | the machine belongs to no group | all |
| 409 | `/errors/conflict` | the group has no backup configuration, or one that is not ready | `/backup-credentials`, `/backup-target` |
| 409 | `/errors/conflict` | the type is neither an enabled capability nor queued, for the `backup` purpose | `/backup-credentials` |
| 409 | `/errors/conflict` | the machine's restore window is not open, for the `restore` purpose | `/backup-credentials` |
| 409 | `/errors/conflict` | the run identifier is already recorded | `/backup-report` |
| 429 | `/errors/rate-limited` | the device is reporting progress faster than Canopy accepts | `/backup-progress` |
| 502 | `/errors/upstream` | the credential issuer or the secret store is unavailable or not configured | `/backup-credentials`, `/backup-target` |
| 503 | `/errors/backup-rotation-in-progress` | a rotation of the group's passphrase is in progress | `/backup-credentials`, `/backup-target` |

A machine agent refused with status 503 SHOULD retry the request.
