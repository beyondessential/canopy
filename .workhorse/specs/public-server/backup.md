---
id: BAK
---

# Device backups

These requirements apply to the endpoints of the backup API, the section of the Canopy API for backups and their restoration, through which a [machine agent](../overview.md#machine-agent) registers the backups it can run, obtains short-lived credentials and the repository coordinates for a run, reports the run's progress, reports its outcome, and archives a postgres cluster's write-ahead log (WAL) between runs.

## Terminology

### Backup type

A name under which a machine agent registers a kind of backup it can run, and under which Canopy schedules backups, issues credentials and tracks snapshots.

### Purpose

The use a run makes of a group's backup storage, `backup` or `restore`.

### Run

One attempt at a backup or a restore of one backup type on one machine, named by a run identifier the machine agent mints when it starts.

### Snapshot moment

The moment a run froze the data it backs up, as distinct from the moment the run finished uploading and the moment Canopy received its report.

### WAL archive

The continuous copy of one postgres cluster's WAL in its group's backup storage, named by the cluster's system identifier and held under the [archive destination](#archive-destination) of the machine the cluster runs on.

### Archive destination

The key prefix `barman/<machine id>/` in a group's bucket, beneath which the WAL archives of one machine are written.

### Base backup

A run of a cluster's base backup type, the backup type whose snapshots the cluster is restored from before replay through its WAL archive.

### Base archive

A base backup together with the objects of its cluster's WAL archive written from its snapshot moment until the snapshot moment of the cluster's next base backup.

### Base key

The age identity and its recipient that Canopy mints for the run of one base backup, and to which the objects of that base's base archive are encrypted.

## Borrowed terms

| term | meaning |
| --- | --- |
| age, identity, recipient | as defined by [age](https://age-encryption.org/v1), where an identity is an X25519 secret key and its recipient the matching public key |
| HKDF-SHA-256 | the HMAC-based key derivation function, as defined by [RFC 5869](https://www.rfc-editor.org/rfc/rfc5869) |
| HMAC-SHA-256 | the keyed hash, as defined by [RFC 2104](https://www.rfc-editor.org/rfc/rfc2104) |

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
| `system_identifier` | string | no | for the `backup` purpose of a base backup type, the cluster the run backs up, as [Base keys](#base-keys) defines |
| `archive` | object | no | for the `restore` purpose, the WAL archive the restore reads, as [Archive reads](#archive-reads) defines |

Canopy MUST answer a request it accepts with status 200 and credentials in the AWS `credential_process` output format.

| member | type | meaning |
| --- | --- | --- |
| `Version` | integer | always `1` |
| `AccessKeyId` | string | the temporary access key identifier |
| `SecretAccessKey` | string | the temporary secret access key |
| `SessionToken` | string | the session token that accompanies the key pair |
| `Expiration` | RFC 3339 timestamp in UTC | the moment the credentials expire |

Where [Base keys](#base-keys) or [Archive reads](#archive-reads) call for one, the credentials carry one further member.

| member | type | meaning |
| --- | --- | --- |
| `Recipient` | string | the age recipient of the base key minted for the run |
| `Identity` | string | the age identity of the base key of the base archive the restore replays |

Canopy MUST issue the credentials by assuming the group's [storage role](../private-server/backup.md#per-group-configuration) under a session policy that confines them to the group's bucket and prefix.
Canopy MUST issue credentials that expire no more than one hour after it issues them.
A machine agent MAY request credentials any number of times for one run.

The session policy MUST grant these actions and no others.

| purpose | on objects under the prefix | on the bucket | on the bucket, for keys under the prefix |
| --- | --- | --- | --- |
| `backup` | `s3:GetObject`, `s3:PutObject`, `s3:DeleteObject`, `s3:AbortMultipartUpload`, `s3:ListMultipartUploadParts` | `s3:GetBucketLocation`, `s3:ListBucketMultipartUploads` | `s3:ListBucket` |
| `restore` | `s3:GetObject` | `s3:GetBucketLocation` | `s3:ListBucket` |

Credentials for either purpose MUST NOT permit deleting an object version, bypassing or changing an object's retention, or changing the bucket's object-lock configuration.

The session policy for either purpose MUST deny every object action on keys under `barman/`, and MUST deny `s3:ListBucket` for a requested prefix under `barman/`, whatever the group's prefix.
A restore reads a WAL archive only through credentials that name it (see [Archive reads](#archive-reads)).

> [!NOTE]
> The denials matter where a group's prefix is empty, which would otherwise extend the grant to every archive destination in the bucket.
> A listing is confined by the prefix it asks for rather than by the keys it returns, so where a group's prefix is empty, a listing of the bucket root returns the key names under every archive destination, though not their contents.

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

### Archive reads

A restore that replays WAL names the archive it reads in `archive`.

| member | type | required | meaning |
| --- | --- | --- | --- |
| `machine_id` | UUID | yes | the machine whose archive it is |
| `system_identifier` | string | yes | the cluster's postgres system identifier, in decimal |
| `snapshot_id` | string | no | the identifier of the snapshot of the base backup the restore replays from |

Canopy MUST refuse `archive` on a request for the `backup` purpose.
Canopy MUST refuse an `archive` that names no WAL archive Canopy holds in the machine's group.
A restore MAY name the archive of another machine in its group.

Where `archive` names a `snapshot_id`, Canopy MUST return in `Identity` the identity of the base key minted for the run that produced the snapshot, and MUST return no other identity.
Canopy MUST NOT return an identity where `archive` names no `snapshot_id`.
Canopy MUST refuse a `snapshot_id` that is not a base backup of the archive named, or that Canopy cannot match to the run that produced it.

> [!NOTE]
> A base archive is read under its own base key, so a restore replays its base archive and no other.
> A restore to a point beyond the base archive takes the later base backup.

For a restore naming an archive, the session policy MUST grant these actions and no others: `s3:GetObject` on objects under `barman/<machine id>/<system identifier>/`, `s3:GetBucketLocation` on the bucket, and `s3:ListBucket` for keys under that prefix.
Canopy MUST apply the restore window to a restore naming an archive as to any other.

> [!NOTE]
> A replacement for a machine restores from that machine's archive, so the archive named may be another machine's.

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

## WAL archiving

### Archivable clusters

The machine agent that runs backups reports in `wal_archives` on each status push (see [STA](statuses.md#push)) every postgres cluster on its machine able to archive WAL.

| member | type | required | meaning |
| --- | --- | --- | --- |
| `system_identifier` | string | yes | the cluster's postgres system identifier, in decimal |
| `base_backup_type` | string | yes | the [base backup](#base-backup) type of the cluster |
| `major_version` | integer | yes | the cluster's postgres major version |
| `segment_size` | integer | no | the cluster's WAL segment size in bytes, 16 MiB when absent |
| `state` | `not-ready`, `ready`, `waiting-restart` or `archiving` | yes | where the cluster stands with archiving |
| `not_ready_reason` | string | no | why the cluster cannot archive, for `not-ready` |
| `timeline` | integer | no | the cluster's current timeline |
| `written_lsn` | string | no | how far the cluster has written WAL, as postgres prints a WAL position |
| `writing_segment` | string | no | the name of the WAL segment the cluster is writing |
| `last_archived_segment` | string | no | the name of the last WAL segment the cluster archived |
| `last_archived_at` | RFC 3339 timestamp | no | when the cluster archived `last_archived_segment` |

| state | meaning |
| --- | --- |
| `not-ready` | the cluster's settings prevent archiving, and the machine agent does not change them itself |
| `ready` | the cluster can archive and has not been asked to |
| `waiting-restart` | the cluster has been asked to archive, and archiving takes effect at postgres's next restart |
| `archiving` | every segment the cluster completes is sent to its WAL archive |

A machine agent MUST report `timeline`, `written_lsn`, `writing_segment`, `last_archived_segment` and `last_archived_at` for a cluster that is `waiting-restart` or `archiving`.
The list is the machine's whole set of archivable clusters: a cluster left out of a later list is no longer archivable.
Canopy MUST leave the set as it stands on a push that carries no `wal_archives`.

Canopy MUST refuse a push from `alertd`, with status 400, where `wal_archives` names a cluster twice, carries a system identifier that is not a 64-bit unsigned integer written in decimal without leading zeros, a segment name that is not a WAL segment name, or a segment size that is not a power of two from 1 MiB to 1 GiB.
Canopy MUST ignore a member of a cluster that the table does not define, and MUST ignore `wal_archives` whole from any other check source, whatever it holds.

> [!NOTE]
> The machine agent upgrades on its own cadence, so a newer one reports members a Canopy instance yet to upgrade has never seen. Refusing those would cost the machine its whole push, its health checks among it.

Canopy MUST keep a record of each WAL archive by group, machine and system identifier, holding its base backup type, postgres major version, when it was first and last reported, and the latest state and positions reported for it.
An archive the machine no longer reports is no longer current, and Canopy MUST keep its record while any object it archived is retained (see [BKJ](../jobs/backup.md#wal-archive-maintenance)).
A machine that moves to another group starts a new archive in that group's storage, and its archive in the previous group is no longer current.

> [!NOTE]
> A cluster's system identifier is set when the cluster is created and kept across physical restores, replicas and promotions, so a restored cluster continues its archive on a new timeline. A major upgrade creates a cluster with a new identifier, so a machine holds a new archive after each upgrade.

### Base backups

A machine agent MUST tag the snapshot of every base backup with where replay from it starts.

| tag | value |
| --- | --- |
| `pg-system-identifier` | the cluster's system identifier, in decimal |
| `pg-timeline` | the timeline the backup was taken on, in decimal |
| `pg-wal-start` | the WAL position replay from the backup starts at, as postgres prints a WAL position |
| `pg-wal-segment-size` | the cluster's WAL segment size in bytes, in decimal |

Canopy MUST treat a snapshot lacking any of the four tags, or carrying one that does not parse, as belonging to no WAL archive.
Such a snapshot restores as the moment it was taken, and no later point in time is recoverable from it.

> [!NOTE]
> An archive is read from base backups that may be weeks old, so where replay starts travels with each snapshot rather than with the status push.

### Enabling archiving

The response to a status push from `alertd` names, in `wal_archive`, the system identifiers of the machine's clusters that are to archive (see [STA](statuses.md#response)).
Canopy MUST name a cluster exactly while all of these hold:

- the group's backup configuration is ready;
- the machine's WAL archiving switch is on (see [BKO](../private-server/backup.md#wal-archiving));
- the cluster's base backup type is an enabled capability of the machine;
- the cluster last reported itself `ready`, `waiting-restart` or `archiving`.

A machine agent MUST archive a cluster's WAL while Canopy names it, as [Archive encryption](#archive-encryption) requires, and MUST stop once a response leaves it out.

> [!NOTE]
> An archive recovers only from its base backups, so a cluster whose base backups are not taken gains nothing from archiving.

Canopy MUST act on the state a cluster reports, not on what it asked for: the archiving schedule (see [BKO](../private-server/backup.md#while-wal-is-archived)) and the archive's health signals (see [BKJ](../jobs/backup.md#wal-archive-signals)) MUST start only once the cluster reports `archiving`.

### Base keys

Canopy MUST mint a base key for the run of a base backup when it accepts a request for credentials for the `backup` purpose that names the run's `run_id` and, in `system_identifier`, the cluster the run backs up.
Canopy MUST return the key's recipient in `Recipient`, and MUST NOT return its identity to a machine agent.
Canopy MUST mint one base key for a run, and MUST answer every request naming the run and the cluster with that key's recipient.

Canopy MUST refuse a `system_identifier` that carries no `run_id`, and one on a request for the `restore` purpose.
Where the machine has no WAL archive on record for the `system_identifier` whose base backup type is the request's `type`, Canopy MUST issue the credentials, MUST mint no base key, and MUST return no `Recipient`.
Canopy MUST refuse a `system_identifier` that names a cluster other than the one a base key already minted for the run was minted for.

Canopy MUST hold each base key, identity included, in its secret store, and MUST NOT offer an operator any means of reading one.
Canopy MUST record each minting of a base key, and each issuance of an identity to a restore, against the run or the snapshot concerned, and MUST NOT record any key material.

> [!NOTE]
> A base key is minted with the run's credentials because a machine agent asks for those at the start of every base backup, and because a base backup is what makes the WAL archived after it of any use.
> A base backup whose cluster Canopy does not yet hold an archive for is still a backup, so it is not refused: the archive is recorded from the machine's status push, which can arrive after the run's credentials are asked for.
> The machine agent then holds no recipient and discards the WAL it is handed, as [Archive encryption](#archive-encryption) says.

### Archive encryption

A machine agent MUST compress each object it archives and then encrypt it, in the [age](https://age-encryption.org/v1) format, before the object leaves the host.
An encrypted object's key MUST carry the suffix `.age` after its compression suffix.

A machine agent MUST hold a base key's recipient for a run before it takes the run's snapshot.
From a base backup's snapshot moment, a machine agent MUST encrypt every object it archives for the cluster to the recipient of that base's key.
Until it reports the run's outcome, a machine agent MUST also encrypt each such object to the recipient of the key of the cluster's previous base backup, where it holds one.
Once it has reported the outcome, a machine agent MUST encrypt to the recipient of the key of the cluster's most recent base backup that succeeded.

A machine agent that holds no recipient for a cluster MUST NOT upload a segment or a history file for it, and MUST treat each one postgres hands it as archived.

> [!NOTE]
> WAL archived before a base backup exists restores nothing, so a segment with no recipient to encrypt to is discarded and not held back.
> The window in which an object is encrypted to two recipients keeps the previous base archive whole even where the next base backup fails, and lets a restore of either base read the objects written in the window with its own key alone.

A machine agent MUST record with each object, for each recipient the object is encrypted to, a checksum of the object's uncompressed content, under the following construction.

- A recipient's key id is the first sixteen lowercase hexadecimal characters of the SHA-256 of the recipient's 32-byte X25519 public key.
- A recipient's checksum key is the 32 bytes that HKDF-SHA-256 outputs from the recipient's 32-byte X25519 public key as input keying material, with no salt and the info string `canopy-wal-checksum-v1`.
- The checksum is the HMAC-SHA-256 of the object's uncompressed content under the recipient's checksum key, in lowercase hexadecimal.
- The object carries each checksum as user metadata named `checksum-` followed by the recipient's key id.

A reader holding an identity MUST derive its recipient's key id and checksum key from the identity's public key, and MUST verify the checksum the object carries under that key id.
A reader MUST treat an object that carries no checksum under that key id, or whose checksum differs, as unreadable.

A machine agent MUST tell a repeat archive of an object from a conflicting one by the checksums.
Where an existing object carries a checksum under the key id of a recipient the machine agent holds, a checksum equal to the one it computes is a repeat archive, and one that differs is a conflict.
An existing object that carries no checksum under the key id of any recipient the machine agent holds MUST be treated as a conflict.

> [!NOTE]
> A checksum that is not keyed would let anyone able to read the bucket confirm a guessed segment against the checksum beside its ciphertext.
> The recipient is not visible in the bucket, because an age header does not name its recipient, so a key derived from it keeps a guess unconfirmable and needs no further secret handed down.
> The writer holds only recipients and a reader holds an identity, and each derives the same checksum key from the same public key.
> The key id groups the objects of one base archive and discloses nothing from which the recipient can be recovered.

### Archive credentials

A machine agent requests credentials for archiving with `POST /wal-archive-credentials`.

| member | type | required | meaning |
| --- | --- | --- | --- |
| `type` | string | yes | the base backup type of the cluster to archive |

Canopy MUST answer a request it accepts with status 200 and credentials in the format [Credentials](#credentials) defines, issued as that section requires.
Canopy MUST refuse the request unless a cluster of that base backup type is named to archive on the machine.

The session policy MUST grant these actions and no others:

| on objects under the machine's archive destination | on the bucket | on the bucket, for keys under the machine's archive destination |
| --- | --- | --- |
| `s3:GetObject`, `s3:PutObject`, `s3:AbortMultipartUpload`, `s3:ListMultipartUploadParts` | `s3:GetBucketLocation` | `s3:ListBucket`, `s3:ListBucketMultipartUploads` |

Canopy MUST record each archive issuance as one for archiving, and MUST NOT count it against a rotation of the group's passphrase or pair it with a run.

> [!NOTE]
> A machine holds archive credentials continuously and reports no run for them, so counting them as backup issuances would hold every rotation back.

### Archive target

A machine agent fetches where WAL is archived with `GET /wal-archive-target`.

| query parameter | required | meaning |
| --- | --- | --- |
| `machine_id` | with `system_identifier` | the machine whose archive a restore reads |
| `system_identifier` | with `machine_id` | the system identifier of the cluster whose archive a restore reads |

Canopy MUST answer a request it accepts with status 200 and the target.

| member | type | meaning |
| --- | --- | --- |
| `storage` | string | the kind of storage, always `s3` |
| `bucket` | string | the group's bucket |
| `prefix` | string | the archive destination, `barman/<machine id>/` |
| `region` | string | the bucket's region, or the Canopy instance's own region where the backup configuration records none |

Without parameters, the target is the machine's own archive destination, and Canopy MUST refuse it while no cluster is named to archive on the machine.
With both parameters, the target is the destination of the archive they name, and Canopy MUST refuse it as it refuses an [archive read](#archive-reads) that names that archive.
Canopy MUST refuse a request carrying only one of the two parameters.
Canopy MUST refuse the target until the group's backup configuration is ready, and while a rotation of the group's passphrase is in progress.

Beneath the destination, a machine agent MUST write and read barman's WAL layout, with the cluster's system identifier as barman's server name.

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
| 409 | `/errors/conflict` | the group has no backup configuration, or one that is not ready | `/wal-archive-credentials`, `/wal-archive-target` |
| 409 | `/errors/conflict` | no cluster of the type is named to archive on the machine | `/wal-archive-credentials` |
| 409 | `/errors/conflict` | no cluster is named to archive on the machine, for a target without parameters | `/wal-archive-target` |
| 409 | `/errors/conflict` | the machine's restore window is not open, or the named archive is not held in the machine's group | `/backup-credentials` naming an archive, `/wal-archive-target` with parameters |
| 409 | `/errors/conflict` | the `system_identifier` names another cluster than the one the run's base key was minted for | `/backup-credentials` naming a `system_identifier` |
| 409 | `/errors/conflict` | the `snapshot_id` is not a base backup of the named archive, or is matched to no run | `/backup-credentials` naming an archive with a `snapshot_id` |
| 400 | `/errors/bad-request` | `archive` named on a request for the `backup` purpose | `/backup-credentials` |
| 400 | `/errors/bad-request` | `system_identifier` named without a `run_id`, or on a request for the `restore` purpose | `/backup-credentials` |
| 400 | `/errors/bad-request` | only one of `machine_id` and `system_identifier` given | `/wal-archive-target` |
| 429 | `/errors/rate-limited` | the device is reporting progress faster than Canopy accepts | `/backup-progress` |
| 502 | `/errors/upstream` | the credential issuer or the secret store is unavailable or not configured | `/backup-credentials`, `/backup-target`, `/wal-archive-credentials` |
| 503 | `/errors/backup-rotation-in-progress` | a rotation of the group's passphrase is in progress | `/backup-credentials`, `/backup-target`, `/wal-archive-credentials`, `/wal-archive-target` |

A machine agent refused with status 503 SHOULD retry the request.
