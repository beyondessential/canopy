---
id: BKO
---

# Operator backup control

These requirements apply to an operator's control of a group's backups: the group's backup configuration and its lifecycle, schedules and retention, each machine's participation and WAL archiving, on-demand backups and maintenance, restore windows, and the backup status the operator interface presents.

## Terminology

### Backup configuration

The record of where a group's backup repository lives and how Canopy reaches it.

### Schedule

The rule that decides when a machine's backup of one [backup type](../public-server/backup.md#backup-type) is due.

### Restore window

A span of time during which a machine may obtain credentials to restore from its group's repository.

### Archiving schedule

The schedule a machine's backups of a [base backup](../public-server/backup.md#base-backup) type follow while its clusters of that type archive WAL.

## Access

Canopy MUST offer the reads this spec describes to any operator.
Canopy MUST require the admin access level for every change this spec describes (see [ADM](access-levels.md)).

## Per-group configuration

A group MUST have at most one backup configuration.

| field | meaning |
| --- | --- |
| bucket | the bucket holding the group's repository |
| prefix | the key prefix the repository lives under |
| region | the bucket's region |
| storage role | the role Canopy assumes to issue a machine agent its credentials (see [BAK](../public-server/backup.md#credentials)) |
| maintenance role | the role Canopy assumes for its own work on the repository (see [BKJ](../jobs/backup.md)) |
| passphrase reference | where Canopy's secret store holds the group's repository passphrase |
| placement | as defined below |
| state | provisioning or ready (see [Lifecycle and provisioning](#lifecycle-and-provisioning)) |

A backup configuration's placement MUST be one of:

- external, where an administrator supplies the bucket and the roles Canopy assumes;
- shared, where Canopy provisions and names a bucket in its own shared account, and an administrator supplies at most a region.

Canopy MUST NOT change a backup configuration's bucket, prefix or placement once the configuration is created.
Canopy MUST offer an administrator to change a backup configuration's region.

Canopy MUST offer an administrator to decommission a group's backups.
Decommissioning MUST delete the group's backup configuration, and MUST delete the group's passphrase and every [base key](../public-server/backup.md#base-keys) of the group's WAL archives from Canopy's secret store.
Decommissioning MUST leave the bucket and its contents in place.
Decommissioning a group whose configuration is already deleted MUST delete the group's passphrase and those base keys.

> [!NOTE]
> A decommission that deleted the configuration and then failed to reach the secret store would otherwise leave a live credential for the retained bucket that nothing removes, the retry having nothing left to read the passphrase's name from.

## Lifecycle and provisioning

A backup configuration is either provisioning or ready.
Canopy MUST create a backup configuration as provisioning, and MUST then create or connect its repository.
Canopy MUST make the configuration ready once that work succeeds.
Where that work fails, Canopy MUST record the error against the configuration, and the operator interface MUST present it.
The effect of a configuration's state on a machine agent is defined by [BAK](../public-server/backup.md#credentials).

Canopy MUST offer an administrator a second, idempotent means of creating an external configuration, for use by infrastructure-as-code.
By that means Canopy MUST create a configuration only onto an empty bucket that no other group's configuration names.
Repeating that request for a group that already has an external configuration MUST reconcile the configuration's roles and region to the request, and MUST retry provisioning that has not yet succeeded.
Canopy MUST refuse a repeated request that names a different bucket or prefix.
Canopy MUST refuse that request for a group whose configuration is shared.

## Setup and the passphrase

When an external configuration is created, Canopy MUST probe the target bucket and classify it as exactly one of:

- empty;
- holding a kopia repository;
- holding unrelated content;
- inaccessible.

The classification chooses the mode the configuration is created in:

- from-birth, for an empty bucket, where Canopy generates a passphrase and creates a new repository;
- passphrase, for a bucket holding a repository, where an administrator supplies the repository's passphrase and Canopy connects to it.

Canopy MUST create a shared configuration from-birth.
Canopy MUST refuse to create a configuration onto a bucket holding unrelated content.
Canopy MUST NOT delete anything from a bucket to make room for a repository.

On connecting to an existing repository, Canopy MUST disable any repository-level object-lock retention the repository carries.

> [!NOTE]
> A repository's immutability comes from the bucket's object lock, and the expiry of its snapshots from Canopy's maintenance.
> A repository-level retention mode left in force blocks both a machine agent's writes and the storage maintenance reclaims.

In either mode Canopy MUST hold the group's passphrase in its own secret store.
Canopy MUST store the passphrase as part of creating the configuration, and MUST remove the configuration where the passphrase cannot be stored.
A backup configuration MUST NOT exist without its passphrase.
Canopy MUST NOT offer an operator any means of reading a group's passphrase.

The rotation of a group's passphrase is defined by [BKJ](../jobs/backup.md#passphrase-rotation), and its recovery without Canopy by [ESC](../jobs/escrow.md).

## Scheduling

Every pairing of a machine and a backup type has one schedule, which MUST be one of:

- manual-only, where a backup is due only on an explicit request (see [Participation and on-demand](#participation-and-on-demand));
- an interval, of at least one hour;
- a cron expression, with or without a timezone to read it in.

Canopy MUST resolve a machine's schedule for a type as the override set for that machine and type, otherwise the override set for the machine's group and that type, otherwise the fleet-wide default for the type.
A type with no fleet-wide default is manual-only.
An override MUST replace the schedule beneath it whole: its kind, its timing and its timezone.

Canopy MUST offer an administrator to set and to clear each of the three layers independently of the others.
Canopy MUST refuse an interval shorter than one hour.
Canopy MUST keep a machine's override with the machine when the machine moves to another group, and when the type is disabled on the machine.

Wherever the operator interface presents a schedule, it MUST name the layer the schedule comes from.
Canopy MUST record every setting and every clearing of a layer, with the operator who made it and the time.
The operator interface MUST present each layer's history where that layer is edited.

### Cron expressions

A cron expression MUST have five fields, in this order.

| field | values |
| --- | --- |
| minute | 0 to 59 |
| hour | 0 to 23 |
| day of month | 1 to 31 |
| month | 1 to 12, or a three-letter English month name |
| day of week | 0 to 7, where 0 and 7 are both Sunday, or a three-letter English weekday name |

Canopy MUST accept in each field a single value, a range, a step and a list.
Canopy MUST accept in the day of month field `L`, for the last day of the month, and the form `15W`, for the weekday nearest the 15th.
Canopy MUST accept in the day of week field the form `5L`, for the month's last Friday, and the form `5#3`, for its third Friday.
When either day field starts with `*`, a day MUST match both day fields for a firing to fall on it.
Otherwise a day that matches either day field MUST carry the firing, as in Vixie cron.

Canopy MUST accept `H` alone in any field, standing for a single value that Canopy derives from the machine and the type and maps into that field's range.
The value derived for a field MUST be the same every time for one machine and type.
The values derived SHOULD spread the types of one machine, and the machines of one group, across the field.

Canopy MUST refuse an expression that would never fire.
Canopy MUST refuse an expression in which any two consecutive firings would be less than one hour apart.
Canopy MUST refuse an expression longer than 512 characters.
Validation MUST consider every value `H` could take.
Validation MUST read the expression on a clock with no daylight-saving changes.

Canopy MUST validate an expression when it is set, and MUST read a stored expression without validating it again when it runs.
A stored expression that Canopy cannot read MUST make no backup due.
The operator interface MUST present such an expression as unreadable wherever it presents the machine's next backup.
Canopy MUST count such an expression as missing every firing (see [BKJ](../jobs/backup.md#staleness)).

Canopy MUST read an expression in the timezone set on its schedule, otherwise in the operating system timezone the machine reports (see [FIG](figures.md#machine-figures)), otherwise in UTC.
Canopy MUST read a reported Windows zone name as its IANA equivalent.
Where a machine's cron schedule is read in UTC because the machine has reported no timezone, or has reported one Canopy does not recognise, the operator interface MUST mark it as such wherever it presents the machine's schedule or next backup, and in the firing preview.

Firings MUST follow the zone's wall clock across daylight-saving changes.
A firing at a wall-clock time the clocks skip MUST NOT happen that day.
Canopy MUST skip a firing that falls less than one hour after the previous firing, and a firing that repeats the previous firing's wall-clock time as the clocks go back.
A skipped firing opens no due window and does not count as a firing.
The due window of the firing before a skipped one MUST run on to halfway to the next firing that is kept.

### Due backups

A machine's backup of a type MUST be due only while the type is an enabled capability of the machine and the group's backup configuration is ready.
Canopy MUST tell the machine agent of a due backup in its answer to the machine's next status report (see [STA](../public-server/statuses.md#response)).

Under an interval, a backup MUST become due once the interval has passed since the [snapshot moment](../public-server/backup.md#snapshot-moment) of the machine's latest successful backup of the type, or at once where the machine has none.
A backup due under an interval MUST stay due until a backup of the type succeeds.

Under a cron expression, each firing opens a due window, which closes halfway to the next firing.
A backup MUST be due while a due window is open and no backup of the type has succeeded with a snapshot moment since that window's firing.
A due window that closes with no such success is a missed firing.
After a missed firing, the backup MUST NOT become due before the next firing.
A machine that starts participating while a due window is open MUST be due at once.

For an expression without `H`, Canopy MUST open each machine's due window a delay after the firing.
The delay MUST be derived stably from the machine and the type.
The delay MUST NOT exceed 15 minutes, nor a quarter of the due window.
For an expression with `H`, Canopy MUST open each due window at the firing.

Canopy MUST decide whether a backup is due from the machine's schedule as it stands.
Canopy MUST record the moment each machine's schedule for a type took effect.
That moment is the latest at which a change at any layer altered the schedule the machine resolves to, at which the machine moved between its ordinary and its archiving schedule, or at which the timezone the schedule is read in changed, a change in the timezone the machine reports included.
A machine that reports another name for the zone its schedule was read in, or one unrecognised name in place of another, has not changed its timezone.
A firing from before that moment MUST NOT open a due window.
A change of schedule MUST NOT affect a run already in progress.

### While WAL is archived

A machine and a backup type that is the base backup type of a cluster the machine reports (see [BAK](../public-server/backup.md#archivable-clusters)) also have an archiving schedule, resolved through its own machine, group and fleet-wide layers as the ordinary schedule is.
Where no fleet-wide archiving schedule is set for a type, the fleet-wide default MUST be an interval of one week.

Canopy MUST resolve a machine's schedule for a type from the archiving schedule while every cluster of that base backup type on the machine reports `archiving` and none of their archives has stalled (see [BKJ](../jobs/backup.md#wal-archive-signals)), and from the ordinary schedule at any other time.
An override of the ordinary schedule MUST NOT apply while the archiving schedule does, at any layer, and an override of the archiving schedule MUST NOT apply at any other time.
Wherever the operator interface presents a machine's schedule, it MUST name whether the schedule is the ordinary or the archiving one, as well as the layer it comes from.

> [!NOTE]
> An ordinary override is chosen for base backups that are a machine's only recovery points, so it is usually more frequent than a machine with continuous WAL needs. Carrying it over would keep an archiving machine on base backups its archive makes unnecessary.

For a cluster reporting `archiving`, Canopy MUST make its base backup type due at once, whatever the schedule, when the cluster first reports `archiving`, when its archive stalls, when inspection finds a gap in its archive that none of its base backups follows (see [BKJ](../jobs/backup.md#wal-archive-inspection)), and when the cluster reports a timeline it has not reported before.
The type MUST stay due until a backup of it succeeds with a snapshot moment after that event.
While the archive is stalled, the type MUST also be due once a day has passed since the snapshot moment of its latest successful backup, where its schedule would leave it longer.
Canopy MUST NOT make a manual-only type due on any of these.

> [!NOTE]
> An archive recovers only from a base backup taken once it holds WAL, so a new archive, the one a major upgrade starts among them, recovers to no point in time until its first. While an archive is stalled, the WAL written since its last archived segment is held only on the machine. A gap is WAL that never reached the archive, and point-in-time recovery cannot cross it. A new timeline means the cluster was restored or promoted.

### Editing schedules

The operator interface SHOULD offer the fleet-wide default for editing on the backup defaults settings page, and a group's override on the group's backup view.
The operator interface SHOULD offer a machine's override for editing both beside the machine's participation on the group's backup view and on the machine's own page.
Each place a schedule is edited MUST offer all three kinds.
The operator interface SHOULD offer a type's archiving schedule for editing beside its ordinary schedule at each layer.
Each place a machine's override is edited MUST present the schedule the machine inherits when it has no override.

While a cron expression is being edited, the operator interface MUST present the next few firings the expression produces, each in the zone it is read in and with `H` resolved.
For a machine's override, the firings presented MUST be that machine's own.
For a group's override or a fleet-wide default, the firings MUST be presented for one machine in each distinct timezone among the machines the schedule applies to.
The operator interface MUST report an expression that would be refused while it is being typed, with the reason.

Wherever the operator interface lists a machine's backups, it MUST present the machine's next scheduled backup of each type.
Under a cron expression, the next scheduled backup is the next firing, in the zone the expression is read in, or, while a due window is open, that the backup is due until the window closes.
Under an interval, the next scheduled backup is the moment the backup next falls due, or that it is due now.
The operator interface MUST present a manual-only type as manual.

## Retention

Every pairing of a group and a backup type has one retention policy.
Canopy MUST take that policy from the override set for the group and type, otherwise from the fleet-wide default for the type.
Canopy MUST NOT hold a retention policy against a machine.
A group's retention policy for a type MUST also bound how long the WAL archives of that base backup type are kept (see [BKJ](../jobs/backup.md#wal-archive-maintenance)).

> [!NOTE]
> The machines of a group share one repository, so a retention policy applies to all of them.

Canopy MUST refuse a retention policy that keeps fewer than 7 daily, 4 weekly or 6 monthly backups, unless the override or default it is set on opts out of that floor.
Canopy MUST record an opt-out from the floor as such.

The enforcement of a retention policy is defined by [BKJ](../jobs/backup.md#maintenance).

## Participation and on-demand

A machine participates in a backup type while that type is an enabled capability of the machine (see [BAK](../public-server/backup.md#capabilities)).
Canopy MUST offer an administrator to enable and to disable each capability of each machine.
Canopy MUST hold participation against the machine, once per type, however many applications run on it.

Canopy MUST offer an administrator to queue a one-off backup of a type for a machine, to run on the machine's next cycle.
Canopy MUST offer an administrator to cancel a queued one-off backup before it runs.

Canopy MUST offer an administrator to request a one-off full maintenance run for a group whose backup configuration is ready (see [BKJ](../jobs/backup.md#maintenance)).
Canopy MUST offer an administrator to cancel that request before Canopy starts the run.
A group MUST have at most one such request pending.

### Allowing a restore

Canopy MUST offer an administrator to open a machine's restore window.
An open restore window MUST close by itself 24 hours after it was opened.
Opening a restore window that is already open MUST restart the 24 hours.
Canopy MUST offer an administrator to close a restore window early.
Canopy MUST accept the closing of a restore window that is already closed, without effect.

A restore window MUST belong to a machine, and MUST cover the machine however many applications run on it.
The effect of a restore window on a machine agent is defined by [BAK](../public-server/backup.md#the-restore-window).

Canopy MUST record the operator who opened a restore window.
The operator interface MUST present the moment an open restore window closes, on the group's backup view and on the machine's own page.
Wherever the operator interface presents a restore window, it MUST present an expired one as closed.

## WAL archiving

Canopy MUST resolve whether WAL archiving is switched on for a machine as the machine's setting where one is set, otherwise its group's setting, otherwise the fleet-wide default, which is off.
Canopy MUST offer an administrator to set and to clear each of the three layers independently of the others.
Canopy MUST keep a machine's setting with the machine when the machine moves to another group.
Canopy MUST record every setting and every clearing of a layer, with the operator who made it and the time.
Canopy MUST refuse a machine setting of on for a machine that reports no cluster able to archive.

The operator interface SHOULD offer the fleet-wide default on the backup defaults settings page, a group's setting on the group's backup view, and a machine's setting both beside the machine's participation on the group's backup view and on the machine's own page.
Wherever the operator interface presents the switch, it MUST name the layer the switch comes from.

Which clusters are asked to archive is defined by [BAK](../public-server/backup.md#enabling-archiving).
Beside the switch, the operator interface MUST present each cluster's reported state, and for a cluster that is switched on but not asked to archive, the reason: that it reports itself not ready, with its reason, that the machine does not participate in its base backup type, or that the group's backup configuration is not ready.

For each WAL archive, current or not, the machine's own page and the group's backup view MUST present, from Canopy's inspection of it (see [BKJ](../jobs/backup.md#wal-archive-inspection)):

- the ranges of time it can recover to, and the window they span;
- each gap, as the stretch of time it covers;
- how long since its newest segment landed;
- its size;
- for a current archive, its timeline, and how far the cluster has written WAL against what it last archived, as it reported them.

## Status

The operator interface MUST present, for each group, the repository's size and cost basis, recent runs with their outcomes and errors, recent maintenance, and the latest snapshot of each machine.
The operator interface MUST present each one-off request that is pending or in flight, a pending full maintenance request and the operator who made it among them.

Canopy MUST take a run's duration as the time from the first issuance of credentials recorded under its run identifier to its report (see [BAK](../public-server/backup.md#credentials)).
Where credentials were issued for a run and no report has arrived, the operator interface MUST present the run from that issuance: as in progress while the credentials remain valid, and as a run of unknown outcome once they have expired.
A report that arrives for such a run MUST replace the entry derived from its issuance.
Where a run reported a snapshot moment, the operator interface MUST present that moment alongside the time of the run's report.

For a run that reports progress (see [BAK](../public-server/backup.md#progress)), the operator interface MUST present the amount the run has transferred against the total it expects, its current transfer rate, and the time since the device last made contact.
Those figures MUST advance while the view stays open, without the operator reloading it.
The view SHOULD refresh more often while a run is in flight than while it presents only settled history.
The operator interface MUST present those figures wherever it presents a backup of a type as running: on the group's activity and per-machine views, and on the machine's own page.

The operator interface MUST present a run that reports no progress as in progress.
The operator interface MUST present a figure no progress report carried as unknown, and MUST NOT present it as zero or as a fault.

The operator interface MUST offer a run's transfer rate over the run's life as a series, for a run in flight and for a finished one, for as long as the run's progress series is kept (see [BKJ](../jobs/backup.md#housekeeping)).
The operator interface MUST present the backup engine's own transferred figure against the object-storage traffic reported for the run.
The operator interface MUST offer the engine-specific detail a device reported, verbatim.
