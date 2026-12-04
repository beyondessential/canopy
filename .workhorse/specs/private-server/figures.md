---
id: FIG
---

# Reported figures

These requirements apply to the figures Canopy derives from reported detail, their presentation on a machine's and an application's pages and status snapshots, and their spread across the fleet.

## Terminology

### Reported figure

A fact about a machine or an application, derived from the detail its check sources report.

## Sourcing

Canopy MUST derive every [reported figure](#reported-figure) from the detail [check sources](../monitoring/checks.md#check-sources) report (see [STA](../public-server/statuses.md#health-and-detail)).
Canopy MUST NOT offer an operator any means of entering a figure.

Canopy MUST keep each check source's detail as that check source's current report on the target.
An ingested push MUST replace the detail its check source previously reported for the target.
An ingested push MUST NOT change the reports of other check sources on the same target.
A status Canopy generates itself carries no reported detail, and MUST NOT change a target's reports.
Canopy MUST keep a check source's current report for as long as the target exists, however long the target has been quiet, and MUST discard the report with the target.

A report that carries no application version MUST keep the application version its check source last reported.

> [!NOTE]
> A machine agent omits the version when it cannot read it, as when the application is down or mid-upgrade.
> The omission says nothing about the version the application is installed to run.

Canopy MUST take each figure from the check source that most recently reported that figure, whichever check source pushed most recently.

The operator interface MUST omit a figure that has never been reported, and MUST NOT present it empty.

## Machine figures

A machine's page MUST present these figures:

| figure | value |
| --- | --- |
| platform | the operating system the machine reports running, qualified by the operating system version where one is reported |
| operating system timezone | the machine's own configured timezone |
| hostname | the machine's own name, as the machine reports it |
| bestool version | the version of bestool, as bestool reports it |
| processor count, memory, filesystems, uptime, addresses | as reported |

A machine's page MUST present each filesystem at its mount point with its type and, where the machine reports them, how its storage is encrypted at rest and how that encryption is unlocked at boot.
A machine's page MUST NOT present an unlock the machine reports as unknown.

Where a machine reports no operating system, Canopy MUST take the platform from the operating system family that the database engine version reported by an application on the machine reveals.
That fallback distinguishes Windows from every other family, and nothing finer.

The operator interface MUST name the operating system timezone as the operating system's, apart from an application's configured timezone.

## Application figures

An application's page MUST present these figures:

| figure | value |
| --- | --- |
| application version | as [APP](../servers/application-types.md#versions) defines for the application's type |
| database engine version | as reported |
| runtime version | as reported |
| configured timezone | the application's own configured timezone, as reported |
| active mobile devices | for a Tamanu central, the count of mobile devices that synced to it in the last 30 days, as reported |

For an application whose type has a [tracked release train](../servers/application-types.md#tracked-release-train), the operator interface MUST present the application version with its distance behind the latest published version, and with the minimum embedded browser version that release requires.
The operator interface MUST NOT present either beside the version of an application of any other type.

Canopy MUST hold the database engine version and the runtime version against the application, and MUST NOT hold either against the application's machine.
Where no check source reports the runtime version, Canopy MUST take it from the runtime named by the connection metadata of the [device](../overview.md#device) belonging to the application's machine.

The operator interface MUST present a reported count of active mobile devices of zero as zero.
The operator interface MUST NOT present a count, zero included, for an application whose check sources report none.

## Every reported field

A machine's page and an application's page MUST present every field the target's check sources report, the figures' own fields included.
Each field MUST be presented once, at the value the resolution in [sourcing](#sourcing) gives it, with the check source that value was taken from.
Each field MUST link to its spread in the [fleet view](#fleet-spread).
The list SHOULD be ordered by check source, then by field name.
The list SHOULD sit beneath the target's checks, collapsed until the operator opens it, under a heading counting its fields.

## Fleet spread

The fleet view MUST present the spread of each figure across the fleet: each distinct value, the count of targets reporting it, and those targets.
The fleet view SHOULD order the values of a spread by their counts.
A machine figure MUST spread over machines, and an application figure over applications.
The fleet view MUST count the targets reporting no value for a figure together, as a group of their own.
The fleet view MUST cover every live machine and application, and MUST NOT cover an archived record or Canopy itself.

The spread of the application version, and any crossing with the application version as an axis, MUST cover only applications whose type has a tracked release train.
An application excluded on that ground MUST be absent from the spread, and MUST NOT be counted among the targets reporting no value.
A crossing MUST drop such an application from both axes, and MUST NOT place it in the unreported row.

The fleet view MUST spread the application version by release branch, and the database engine version by the engine's major version.
The exact versions MUST remain available as figures in their own right.
The fleet view SHOULD lead with the spreads by release branch and by major version.

The fleet view MUST offer each spread ordered by its values, in place of by count.
Ordering a spread by value MUST NOT change the values a large spread collapses.
Values MUST compare as numbers where they are numbers, component by component where they are versions, and as text otherwise.
The group of targets reporting no value SHOULD stay last in either order.

The fleet view MUST offer the spread of any field a check source reports, named by the operator.
The fleet view MUST have an address naming a field, which opens on that field's spread.
The fleet view SHOULD suggest the fields the fleet currently reports.
For a field whose values are near-unique across the fleet, the fleet view SHOULD present the largest groups and collapse the remainder.

A field that a check source reports on one of its checks, and not against the target itself, MUST be named through the check that reports it, as `check.field`.
Such a field MUST spread as any other field does.
A check's graded result MUST be available as one such field.
The spread of a check's field MUST present the check as the target's own check list presents it: a silenced check as skipped, and a decommissioned check not at all (see [CHK](../monitoring/checks.md#presentation)).

## Crossings

The fleet view MUST offer the crossing of any two fields: a table of one against the other, giving for each combination of values the count reporting both, with the machines behind each combination available.

A crossing MUST count machines, whichever figures are on its axes.
The fleet view MUST name the unit a crossing counts.
A machine whose applications report differing values of an application figure MUST appear in the cell of each value.

Machines reporting no value for a field MUST occupy a row or a column of their own.
The rows and columns of a crossing SHOULD offer the two orders a spread offers.
The crossing SHOULD open on the application's release branch against the database engine's major version.

## Active versions

The status view MUST summarise the release branches the production fleet is running: the count of distinct branches, the branches themselves, and the range of exact versions across them.
The summary MUST cover only the production applications whose type has a tracked release train.

A production application MUST count once, at the version given by the check source that most recently reported a version.
The summary MUST NOT count an application that has not reported within the last seven days.

> [!NOTE]
> The bound is particular to this summary.
> Without it, a decommissioned application that was never archived stays in the count.

## Point in time

A status snapshot MUST present the same figures as of the moment viewed, taking each check source's most recent report at or before that moment.
A check source silent for the thirty days before that moment MUST contribute nothing to the snapshot.
