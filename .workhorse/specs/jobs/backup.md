---
id: BKJ
---

# Backup control plane

These requirements apply to the backup work Canopy does with no device and no operator asking: repository maintenance, passphrase rotation, inspection, the preflight of its own access to storage, housekeeping of the data devices report, and the detection and alerting that turn the results into issues.

## Terminology

### Signal

A condition Canopy detects about a machine's or a group's backups and raises as a [check](../overview.md#check).

### Snapshot source

The origin a repository files a machine's snapshots of one [backup type](../public-server/backup.md#backup-type) under.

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

Canopy MUST escrow (see [ESC](escrow.md)) each group's passphrase and repository coordinates, and the group, machine, backup configuration, schedule and capability records that frame them.
The schedules escrowed MUST include the fleet-wide defaults, the group overrides and the machine overrides (see [BKO](../private-server/backup.md#scheduling)).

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
