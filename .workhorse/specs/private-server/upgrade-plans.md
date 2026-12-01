---
id: UPG
---

# Planned upgrades

These requirements apply to upgrade plans: the version an environment intends to move to and when, how Canopy decides a plan is met, the parts of Canopy that read a plan, and how plans are presented and published.

## Terminology

### Upgrade plan

The record that one of a group's environments intends to move to a version, optionally on a day and within hours on it.

### Target version

The version an upgrade plan moves its environment to.

### Planned window

The hours on a plan's planned date during which the plan says the upgrade runs.

### Open plan

An upgrade plan that has not been met, replaced or withdrawn.

## Borrowed terms

| term | meaning |
| --- | --- |
| iCalendar, entry | a calendar and its events as defined by [RFC 5545](https://www.rfc-editor.org/rfc/rfc5545) |
| timezone | a zone of the [IANA Time Zone Database](https://www.iana.org/time-zones) |

## A plan

An upgrade plan holds:

| field | required | meaning |
| --- | --- | --- |
| environment | yes | the group and the rank of the environment that intends to move (see [GRP](../servers/groups.md#environments)) |
| target version | yes | the version it intends to move to |
| planned date | no | the day the upgrade is expected |
| planned time | no | the hour on the planned date at which the planned window opens |
| timezone | with a planned time | the timezone the planned time and the end time are wall-clock times in |
| end time | no | the hour at which the planned window closes |
| note | no | anything an operator needs the next reader to know |
| recorded by, recorded at | yes | the operator who recorded the plan, and when |

Canopy MUST NOT record a plan other than at an [administrator](../overview.md#administrator)'s request.
Canopy MUST refuse to amend or withdraw a plan for any operator other than an administrator.
Canopy MUST refuse to serve plans through the private API to any operator other than an administrator.
Canopy MUST NOT start, schedule or trigger an upgrade on account of a plan.

Canopy MUST refuse a target version that is not published, or that is not newer than the version the environment runs (see [APP](../servers/application-types.md#versions)).
Canopy MUST refuse a plan for a rank at which the group has no environment.
Canopy MUST refuse a planned time without a planned date or without a timezone, a timezone without a planned time, a timezone it does not know, and an end time without a planned time.
Canopy MUST refuse an end time equal to the planned time.
Canopy MUST read an end time earlier in the day than the planned time as the following day's.
When an operator enters a planned time, the operator interface SHOULD offer an end time an hour later, and SHOULD let the operator change or clear it.

An environment MUST have at most one open plan.
Recording a plan for an environment with an open plan MUST replace that plan, and Canopy MUST keep the replaced plan as history.
Recording a plan for one environment of a group MUST NOT replace the plan of any other environment of the group.

Canopy MUST offer an administrator the amending of an open plan's planned date, planned time, timezone, end time and note, and MUST record who amended it and when.
An amendment MUST leave the plan one plan, and MUST NOT enter the history as a second plan.
Canopy MUST NOT offer the amending of a plan's target version.
Canopy MUST refuse to amend a plan that is not open.

Canopy MUST offer an administrator the withdrawing of an open plan, and MUST record who withdrew it and when.
Canopy MUST keep a withdrawn plan as history.

Canopy MUST audit recording, amending and withdrawing a plan (see [AUD](../platform/audit-log.md)).

Wherever Canopy names an environment, it MUST name it by its group followed by its rank, and a production environment by its group alone.

## Meeting a plan

Canopy MUST close an open plan as met, recording when, once the environment's version has reached the plan's target version and neither of these holds:

- the plan's planned window has opened and not yet closed;
- a maintenance window holds over the environment or over its group (see [MNT](../monitoring/maintenance.md)).

Where a plan records a planned time and no end time, its planned window MUST close two hours after it opens.
A plan with no planned time has no planned window.
Canopy MUST NOT hold a plan open on any other ground.
Canopy MUST NOT offer any operator a means of marking a plan met.

> [!NOTE]
> A version is on a machine from the moment it is installed there, which is ahead of the environment serving it: an upgrade reports the version it is putting on as the work begins, with hours of it still to run.

An environment's version past the target version MUST meet the plan.
The version of one environment of a group MUST NOT meet the plan of another, so a clone reaching the target version leaves its production's plan open.
Canopy MUST keep a met plan as history.

## Readers of a plan

Pre-upgrade migration testing takes its candidate versions from open plans (see [RST](../public-server/restore-replicas.md#candidate-versions)).
Recording, amending, replacing or withdrawing a plan MUST NOT invalidate a migration test verdict already recorded.

An upgrade run on a production environment reads the environment's open plan as its permission (see [ANSRUN](ansible/runs.md#planned-upgrades)).

Declaring maintenance from an open plan is specified by [MNT](../monitoring/maintenance.md#declaring).

## The dashboard

The operator interface MUST present the fleet's planned upgrades in one view.

The view SHOULD present open plans a group at a time, under a header naming the group.
Beneath the header, each environment with an open plan SHOULD be a row giving its rank, the version it runs, the planned date and planned window where the plan records them, and the note.
The view SHOULD show each environment's rank as a chip, production's included.
Where every planned environment of a group runs the same version and is going to the same target version, the header SHOULD read as the move from one to the other, and the rows SHOULD leave both out.
Where they share only the target version, the header SHOULD name it and each row its running version.
Where they share only the running version, the header SHOULD name it and each row its own target version.
Where any of them runs a version Canopy does not know, the rows SHOULD keep the running version.
The view MUST show a planned window with its timezone, abbreviated.
The view SHOULD gather an environment's own actions, amending its plan, declaring maintenance over it and withdrawing the plan, behind one control on its row.

The header MUST give the group's pre-upgrade verdict, counting only the applications a testing declaration restores (see [RST](../public-server/restore-replicas.md#verdicts)).
With one such application, the header MUST name it and its result: passed, with how many migrations ran, how long they took and when; failed, with the migration that failed; or not yet tested.
With several, the header MUST say how many of them passed, and SHOULD name a failure first.
A failure MUST tint the header as a warning, and the view MUST offer the error the failure produced on hover.
Where every application the header counts has passed, the header SHOULD be tinted as a success, and SHOULD carry no tint until then.
The verdict MUST link to the group's migration tests, and, where the one application it counts has passed, to that application's run.
Where nothing tests any of the group's planned environments, the header MUST say so in place of a verdict, and MUST NOT present it as a warning.
The header MUST say whether the group is tested on the schedule or only on request.

> [!NOTE]
> Testing is often set up on one machine of a group alone, so an application nothing tests would otherwise read as not yet tested for good.
> A plan nothing tests is never dispatched, so a reader would otherwise wait on a result that cannot arrive.

Where a restore attempt is under way for a group, the header MUST say so, provided the group has a planned environment that could be tested now: one tested on the schedule, or one tested on request while an ask waits.
The header MUST NOT show a restore attempt for a group none of whose planned environments could be tested now.

> [!NOTE]
> A restore is issued credentials for a group's backups without naming the machine it will restore, so an attempt is the group's and not one environment's.

For a group set up for testing, the header MUST offer to test it now, asking for each planned environment that is set up for testing, and MUST say that an ask waits in place of the offer while it waits on a verdict (see [RST](../public-server/restore-replicas.md#dispatching-a-migration-test)).

The view MUST present as late an open plan whose planned date has passed, judged on the day alone.
Canopy MUST NOT treat a late plan as an issue or an incident.

The view SHOULD present the fleet's plans as a calendar, read as a month, a week or a single day.
The week and the day SHOULD place each plan on an hour grid, a block's length being its planned window's.
A planned window running past midnight SHOULD be drawn again on the following morning.
A day in the month SHOULD open that day on its own.
An entry on the calendar SHOULD offer to amend the plan it names.

The view MUST present the plans that have closed, most recently closed first.
Each closed plan MUST show its environment, its target version, the date and hour it was planned for, and how it closed: met, replaced by a later plan, or withdrawn, with the operator who withdrew it and when.

## The calendar feed

Canopy MUST publish its plans as an iCalendar feed, at `/calendar/{secret}/upgrades.ics` on its internet-facing server, apart from the device API.
Canopy MUST grant a read of the feed to the holder of its URL alone, by a secret in the URL's path.
The secret MUST be the one that gates the public server-versions page, configured with the Canopy instance.
Canopy MUST serve one feed at one URL for the whole Canopy instance.
Where no secret is configured, Canopy MUST serve nothing at the feed's address.
Canopy MUST answer a wrong secret exactly as it answers where no secret is configured.
The dashboard MUST offer the feed's URL for copying.

> [!NOTE]
> The calendar services people subscribe through fetch a feed unattended from their own infrastructure, cannot reach the operator network, and cannot be asked for a credential.

The feed MUST carry every open plan and every met plan that records a planned date, and no other plan.
An entry MUST name the environment and the target version.
An open plan's entry MUST carry the version the environment runs and the note, and a met plan's entry the day the plan was met and the note.
An entry MUST NOT carry the operator who recorded the plan.
An entry for a plan with a planned time MUST start at that time resolved from the plan's timezone to an instant, and MUST end at the plan's end time resolved likewise, or an hour after it starts where the plan records no end time.
An entry for a plan with no planned time MUST be an all-day entry on the planned date.
An entry MUST NOT mark its subscriber busy.
An entry MUST keep its identifier for the life of the plan, so that an amended plan moves the entry a subscriber holds.
