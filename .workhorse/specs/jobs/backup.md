---
id: BKJ
---

# Backup control plane

These requirements apply to the backup work Canopy does with no device and no operator asking: repository and WAL archive maintenance, passphrase rotation, inspection, the preflight of its own access to storage, housekeeping of the data devices report, and the detection and alerting that turn the results into issues.

## Terminology

### Signal

A condition Canopy detects about a machine's or a group's backups and raises as a [check](../overview.md#check).

### Snapshot source

The origin a repository files a machine's snapshots of one [backup type](../public-server/backup.md#backup-type) under.

### Segment

One file of a postgres cluster's WAL, named by its timeline and its place in the log.

### Gap

A run of segments that replay through a [WAL archive](../public-server/backup.md#wal-archive) needs and the archive does not hold.

## Group interlock

Canopy MUST run maintenance, passphrase rotation, inspection, preflight and detection only for a group whose [backup configuration](../private-server/backup.md#backup-configuration) is ready.
Canopy MUST run at most one of maintenance, passphrase rotation, inspection and the provisioning of the repository (see [BKO](../private-server/backup.md#lifecycle-and-provisioning)) for one group at a time.
Canopy MUST bound the number of groups it runs those operations for at once.

## Maintenance

Canopy MUST run each group's repository maintenance on a cadence.
Canopy MUST NOT grant a machine agent the rights maintenance needs.
Maintenance MUST enforce the group's retention policies (see [BKO](../private-server/backup.md#retention)).
Canopy MUST record the outcome of every maintenance run.
Maintenance MUST disable any repository-level object-lock retention mode the repository carries (see [BKO](../private-server/backup.md#setup-and-the-passphrase)).

Where an administrator has requested a one-off full maintenance run for a group (see [BKO](../private-server/backup.md#participation-and-on-demand)), Canopy MUST run it at the group's next opportunity, ahead of the group's place in the cadence.
A requested run MUST remain subject to the [group interlock](#group-interlock).

### WAL archive maintenance

Maintenance MUST keep each of the group's WAL archives to what its [base backups](../public-server/backup.md#base-backup) need.
For an archive with a retained base backup, maintenance MUST delete every segment before the one holding where replay from the oldest retained base backup starts, and every timeline history file of a timeline before that base backup's timeline.
Maintenance MUST decide which segments come before that point by their WAL position, not by when they were uploaded.
Maintenance MUST NOT delete an object it does not recognise as a segment, a partial segment, a backup history file or a timeline history file.

Maintenance MUST delete an archive with no retained base backup whole, its record with it, only where an inspection has found a base backup for it before; and never where its cluster is reporting `archiving`, or where the repository has not been inspected since the group's newest successful backup.

Canopy MUST keep the archives after the repository's own maintenance has run, and MUST NOT fail a maintenance run, nor hold the repository's maintenance back, because keeping the archives failed.

> [!NOTE]
> A base backup taken since the last inspection is in no inventory, so an archive read from an inventory older than the group's newest backup looks as though it has no base backups at all, and deleting it would take the WAL that backup needs.
> An archive no inspection has ever found a base backup for cannot be told from one whose snapshots carry replay-start tags Canopy cannot read, so its WAL is kept rather than deleted on a reading that may be wrong.
> A segment uploaded late, after an outage, holds WAL no newer than its position says.

An archive's objects hold the bucket's object-lock retention from when they were written, as the repository's own objects do.

Maintenance MUST delete a [base key](../public-server/backup.md#base-keys) once the oldest retained base backup of its archive started after the run the key was minted for, and MUST delete it only after the archive's objects before that base backup's replay start are deleted.
Maintenance MUST delete a base key for a run that produced no base backup on the same condition.
Where maintenance deletes an archive whole, it MUST delete the archive's base keys after the archive's objects and before the archive's record.

> [!NOTE]
> A base key is needed for as long as the objects of its base archive are retained, and retention keeps those objects as long as a retained base backup replays through them.
> Deleting the key last leaves an archive whose deletion failed part-way still readable, where deleting it first would leave objects nothing can open.

## Passphrase rotation

Canopy MUST rotate each group's repository passphrase on a cadence.
Canopy MUST NOT offer an operator any means of running a rotation.

Canopy MUST reconcile an interrupted rotation on the next attempt.
Throughout a rotation, an interrupted one included, the repository MUST stay openable with either the previous passphrase or the new one.

A rotation MUST be subject to the group interlock.
Where a rotation is due and another operation holds the group, Canopy MUST attempt the rotation at the next opportunity within the same period, and MUST NOT defer it to the next period.

Canopy MUST NOT begin a rotation while credentials it issued for the group remain unexpired.
While a rotation is in progress, the backup API refuses the group's machines credentials and the target (see [BAK](../public-server/backup.md#failure-contract)).
Canopy MUST stop treating a rotation as in progress 15 minutes after it began.

> [!NOTE]
> A rotation invalidates the passphrase a run in flight was handed, and that run fails when it next opens the repository.
> A rotation whose process died would otherwise refuse a group its backups without end.

## Recovery escrow

Canopy MUST escrow (see [ESC](escrow.md)) each group's passphrase and repository coordinates, and the group, machine, backup configuration, schedule, WAL archiving switch and capability records that frame them.
The escrow MUST also carry each base key of the group's WAL archives, identity included, with the archive and the run it belongs to (see [BAK](../public-server/backup.md#base-keys)).
The schedules escrowed MUST include the fleet-wide defaults, the group overrides and the machine overrides of both the ordinary and the archiving schedules (see [BKO](../private-server/backup.md#scheduling)).
The WAL archiving switch escrowed MUST include its fleet-wide, group and machine layers (see [BKO](../private-server/backup.md#wal-archiving)).

## Inspection

Canopy MUST periodically inspect each group's repository against the storage directly, independently of the reports devices make.

An inspection MUST verify the repository's integrity.
A failed verification is repository corruption.

An inspection MUST inventory the repository: the latest snapshot of each snapshot source, and the identifier of every snapshot it found.
The inventory MUST describe the repository as it stands at that inspection.
Canopy MUST stop recording a snapshot that an inspection no longer finds.

An inspection MUST record the repository's logical size, its physical size, and the storage cost basis.
An inspection MUST record each snapshot's logical size, and MUST match each snapshot to the run that produced it by snapshot identifier.
Where a run reported no size, Canopy MUST use the recorded size of its snapshot in its place.
Canopy MUST record a snapshot's size once, and MUST NOT change it afterwards.

### WAL archive inspection

Canopy MUST inspect each current WAL archive from the storage directly, independently of what the machine agent reports, at least once a day.
Canopy MUST inspect a current archive after each inspection of its group's repository, and on its own cadence while that inspection is failing or backing off.
Canopy MUST inspect an archive that is no longer current at least once a day, and SHOULD NOT inspect it more often.
One archive that cannot be read MUST NOT stop the inspection of the group's others, and a pass in which any archive failed MUST be treated as failed, so its retries are backed off rather than repeated each time the group is found due.

An inspection MUST list the archive whole and classify each object by barman's WAL layout.
Only a full segment under a compression Canopy can read counts as held; a partial segment, a backup history file and an object Canopy does not recognise MUST NOT fill a gap.

Canopy MUST read each archive object it reads with the identities of the [base keys](../public-server/backup.md#base-keys) it holds for the archive.
An object that no identity opens, or whose checksum does not verify (see [BAK](../public-server/backup.md#archive-encryption)), MUST be treated as unreadable, and a segment so treated MUST NOT count as held.

An inspection MUST take as the archive's base backups the retained snapshots of its base backup type from the archive's own machine whose tags name the archive's cluster and where replay from them starts (see [BAK](../public-server/backup.md#base-backups)).

An inspection MUST follow replay through the archive from the oldest segment it holds to the archive's latest timeline, along the history of the timelines between, and MUST record each gap it meets, with the stretch of time between the uploads of the segments either side of it.
An inspection MUST follow replay the same way from each base backup, to the end of the base backup's own timeline where that timeline is not on the path to the latest one.
A base backup recovers from its snapshot moment to the upload of the last segment its replay reaches without a gap, and the archive's recoverable ranges are those of its base backups, merged.
An archive's newest gap is one no base backup follows unless some base backup replays without a gap to the archive's newest segment on its latest timeline.

An inspection MUST record the archive's size, its newest segment, the runs of segments it holds on each timeline, its gaps and its recoverable ranges.

> [!NOTE]
> After a promotion, postgres reads the segment holding the switch point from the new timeline, and the old timeline's copy of it is archived only as a partial segment, so a gap is found by following the timelines' history rather than by comparing neighbouring names on one timeline.

## Upstream preflight

Canopy MUST check its own access to each group's storage.
Canopy MUST check that its own identity for reaching backup storage resolves.
For each group, Canopy MUST check that it can assume the group's [maintenance role](../private-server/backup.md#per-group-configuration) and perform a read-only operation that changes nothing.
For each group, Canopy MUST check that the bucket's object lock is in force with a default retention of at least 30 days.

A failed preflight check MUST raise its signal.
A failed preflight check MUST NOT take Canopy out of service.

## Housekeeping

Canopy MUST delete each progress report (see [BAK](../public-server/backup.md#progress)) 14 days after receiving it.
Pruning MUST cover the whole fleet, and MUST NOT be subject to the group interlock.

## Detection

Canopy MUST reconcile three records and raise a signal where they disagree: the runs devices reported, the credentials Canopy issued, and the snapshots inspection found in the repository.

### Staleness

Canopy MUST raise staleness for a machine and backup type where the machine has backed the type up successfully before and has no recent successful backup of it.
Canopy MUST raise never-backed-up for a machine and backup type where the machine has never backed the type up successfully and has been expected to for long enough.
Canopy MUST NOT raise either signal for a manual-only type.

Canopy MUST measure a backup's recency from its [snapshot moment](../public-server/backup.md#snapshot-moment).
Canopy MUST use that same measure both to choose a machine's latest successful backup of a type and to age it.

> [!NOTE]
> A backup that took many hours to upload is aged from the moment its data was frozen, so a machine whose data is a day old does not count as fresh because its upload finished minutes ago.

Recency follows the machine's [schedule](../private-server/backup.md#scheduling) for the type.
Under either kind of schedule, a machine MUST be stale once it has missed two consecutive opportunities, and MUST NOT be stale for missing one.
Under an interval, a machine MUST be stale once its latest successful backup is older than twice the interval.
Under a cron expression, a machine MUST be stale once two consecutive firings have had their due windows close with no successful backup since the earlier of the two.

The expectation that a machine back up a type it has never backed up MUST begin at the later of the creation of its group's backup configuration and the machine's enrolment.
For a machine that has never enrolled, that expectation MUST begin at the creation of its group's backup configuration.
Under an interval, never-backed-up MUST be raised once twice the interval has passed since the expectation began.
Under a cron expression, never-backed-up MUST be raised once two firings have had their due windows close since the expectation began.

Canopy MUST count only the firings since a change at any layer last altered the machine's schedule.
A change in the timezone the machine reports moves the machine's firings, and MUST NOT restart that count.
A machine that is already stale when a schedule of either kind takes effect MUST stay stale until it backs up.

### Reconciliation

Canopy MUST raise missing-snapshot for a machine and backup type where a device reported a successful backup naming the snapshot it created and the repository does not hold that snapshot.
Canopy MUST NOT reach a missing-snapshot verdict from an inventory taken before the run was reported.
Canopy MUST NOT judge a run whose snapshot retention could have expired since the run was reported.

Where no verdict can be reached for a machine and backup type, missing-snapshot MUST be neither passing nor failing for that type.
Where no verdict can be reached for any of a machine's backup types, Canopy MUST leave missing-snapshot as it last stood for that machine, and MUST NOT clear it.

Canopy MUST raise report-gap for a machine and backup type where the repository holds a recent snapshot for the machine's snapshot source and no recent successful run was reported.

### Snapshot recency

Canopy MUST raise snapshot-recency for a machine and backup type where the newest snapshot the repository holds for the machine's snapshot source is older than the snapshot moment its latest run reported.
Canopy MUST reach a snapshot-recency verdict only where the run reported a snapshot moment and the snapshot source has been inspected since the run was reported.

> [!NOTE]
> Backups and inspection run on independent cadences, so the two observations compared here are routinely out of step with nothing wrong.

### Size

Canopy MUST raise size-discrepancy for a machine and backup type where a device reported a snapshot size that disagrees with the size inspection recorded for the same snapshot.
Canopy MUST compare the two sizes only where both are known and neither is zero.

### Maintenance health

Canopy MUST raise maintenance-overdue for a group that has had no successful maintenance run for eight days.
Canopy MUST raise maintenance-failed for a group whose most recently finished maintenance run failed.

### WAL archive signals

Canopy MUST raise wal-stalled for a cluster reporting `archiving` that has held a completed segment it has not archived for more than twelve hours, by the positions it reports (see [BAK](../public-server/backup.md#archivable-clusters)).
The segment a cluster is writing MUST NOT count as unarchived.
A stall ends when the cluster reports every segment it has completed as archived.
Canopy MUST NOT raise wal-stalled for a cluster whose last report is older than twelve hours; a machine that has stopped reporting is left to staleness.

> [!NOTE]
> An archive stops being current only on a later push, so a machine that reports a stall and then goes offline would otherwise hold the warning open for as long as it stayed away, with nothing able to clear it.

Canopy MUST raise wal-gap for an archive whose newest gap none of its base backups follows.
wal-gap MUST clear once a base backup follows the gap, and Canopy MUST NOT raise it for an older gap.

> [!NOTE]
> The base backups before a gap still restore, and an older gap is presented with the archive (see [BKO](../private-server/backup.md#wal-archiving)).

Canopy MUST raise wal-reconcile for a cluster that reported archiving a segment which an inspection of its archive taken after that report does not find.
Canopy MUST NOT reach a wal-reconcile verdict from an inspection taken before the report it would contradict.
Canopy MUST NOT raise wal-reconcile for a segment before the one holding where replay from the oldest retained base backup of the archive starts, and MUST NOT raise it for an archive with no retained base backup.

> [!NOTE]
> A machine agent holding no recipient for a cluster discards its segments and lets postgres count them archived, and such a segment is in no archive.
> A segment before every retained base backup's replay start recovers nothing, so a report of it says nothing about what can be restored.

Canopy MUST raise wal-pending for a cluster on a machine whose WAL archiving switch is on (see [BKO](../private-server/backup.md#wal-archiving)) that has reported itself `not-ready` or `waiting-restart` for more than a day.

Canopy MUST raise each WAL archive signal as one check per machine, with each of the machine's archives an instance, keyed by its system identifier and named by its base backup type.

## Alerting

Canopy MUST raise each signal as the check the table names, under the `canopy` check source, against the target the table gives, with the default ceiling and default escalation the table gives (see [CHK](../monitoring/checks.md#policy)).

| signal | check | raised against | default ceiling | escalates by default |
| --- | --- | --- | --- | --- |
| staleness | `backup-staleness` | machine | warning | no |
| never-backed-up | `backup-never` | machine | warning | no |
| missing-snapshot | `backup-reconcile-missing` | machine | warning | no |
| report-gap | `backup-reconcile-report-gap` | machine | warning | no |
| snapshot-recency | `backup-reconcile-recency` | machine | passed | no |
| size-discrepancy | `backup-reconcile-size-mismatch` | machine | warning | no |
| maintenance-overdue | `backup-maintenance-stale` | group | warning | no |
| maintenance-failed | `backup-maintenance-error` | group | warning | no |
| wal-stalled | `backup-wal-stalled` | machine | warning | no |
| wal-gap | `backup-wal-gap` | machine | warning | no |
| wal-reconcile | `backup-wal-reconcile` | machine | warning | no |
| wal-pending | `backup-wal-pending` | machine | warning | no |
| repository corruption | `backup-corruption` | group | failed | yes |
| a rotation that left the repository openable by neither passphrase | `backup-rotation-broken` | group | failed | yes |
| Canopy's own identity not resolving | `preflight-identity` | the Canopy instance, as a [self-alert](../private-server/self-alerts.md) | warning | no |
| a group's maintenance role or bucket out of reach | `preflight-assume` | group | warning | no |
| object-lock protection missing or weakened | `preflight-object-lock` | group | failed | yes |

Other than the three signals the table grades as failed, a backup signal MUST NOT default to a ceiling of failed.
Other than those three, a backup signal MUST NOT escalate by default.

> [!NOTE]
> A failure in Canopy means a live service is down, and is acted on within minutes.
> A backup that is late, unreconciled or unverified is not that, and the fleet's backups are layered, so a single missed run is something to look at and not something to wake anyone for.
> The three exceptions each mean the backups are already gone, unrecoverable or unprotected.
> Raising any other signal to a failure is an operator's decision, made through the check's policy.

A signal whose evidence supports only that something looks off MUST default to a ceiling of passed.
Canopy MUST record such a signal and present it with its observation.
The text of snapshot-recency MUST state the observation, and MUST NOT state that a backup is missing.

Canopy MUST NOT rename a check in the table without migrating the silences stored against it.

Canopy MUST raise a signal about one machine against that machine, including where the condition is a disagreement between the machine agent's report and the group's repository.
One machine's recovery MUST NOT clear another machine's signal.
The effect of a target's monitoring gate on a signal is defined by [CHK](../monitoring/checks.md#monitoring-gate).

Canopy MUST raise each machine signal as one check per machine, however many backup types the machine backs up.
Each backup type MUST be an instance of that check, carried in the check's detail and named in its text (see [CHK](../monitoring/checks.md#checks-with-instances)).

The name a signal's text gives a machine or an application is defined by [FLT](../servers/overview.md#naming).
Canopy MUST recover a signal when the condition that raised it clears.

The signals of restore verification are defined by [RST](../public-server/restore-replicas.md#alerting).
