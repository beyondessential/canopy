---
id: INC
---

# Incidents

These requirements apply to incidents: the incident targets they are on, the issues that make them up, the notifications they send, their resolution, and the notes held on incidents and on issues.

## Terminology

### Incident

A span of trouble on one incident target, aggregating the issues active on it over that span.

### Incident target

The environment, or Canopy as a whole, an incident is on.

### Grace period

How long an incident stays open before it notifies.

### Linger window

How long an incident stays open after its last effective failure ends.

## Targets

An incident MUST be on one incident target: one of a group's [environments](../servers/groups.md#environments), or Canopy as a whole.
Each of a group's environments MUST be an incident target of its own.
Canopy MUST hold at most one open incident on each incident target.
An incident MUST hold the [issues](checks.md#issue) active on its incident target from when it opens until it closes or an administrator resolves it.

Canopy MUST assign an issue to an incident target by the target its check is held against (see [CHK](checks.md#targets)):

| issue held against | incident target |
| --- | --- |
| an application | the environment the application's rank names |
| a machine | the environment the machine's rank names |
| a group | the group's headline environment (see [GRP](../servers/groups.md#a-groups-headline-rank)) |
| Canopy as a whole | Canopy as a whole |

> [!NOTE]
> A group's own checks are held once for the group however many environments it has, as its backups are one repository, so they belong to one environment.

An issue MUST have no incident target, and MUST NOT contribute to incidents, where it is held against:

- an application or a machine that belongs to no group;
- a [pending](../overview.md#pending) application or machine;
- a group with nothing ranked;
- a [Kubernetes cluster](../overview.md#kubernetes-cluster), whose issues are read on its page and count towards its health (see [K8S](kubernetes.md#kubernetes-cluster-page)).

Canopy MUST take an environment's notification channel, grace period and linger window from its group.

## Membership

Canopy MUST open an incident when a check's effective result becomes failed on an incident target with no open incident.
While an incident is open, every issue on its incident target MUST join it, effective warnings included.

An issue MUST leave the incident when it stops being an issue: when its effective result recovers to passed or skipped, by report or by policy; when it is resolved or snoozed; or when the machine or application it is held against stops being monitored.
An issue MUST also leave as [MNT](maintenance.md#suspension) defines.
Warnings MUST NOT hold an incident open.
A member whose effective result falls from failed to warning MUST stay in the incident, and its failure MUST count as ended.

Where the last effective failure ends because its check's own report recovered or lessened it, Canopy MUST NOT close the incident at once.
The incident MUST then linger for its linger window, remaining its incident target's open incident.
An effective failure on the incident target during the linger window, a new failure or the same one returning, MUST end the lingering, and the incident continues.
An incident whose linger window elapses without an effective failure MUST close, recording its close as of when its last effective failure ended.
Where the last effective failure ends through resolution, a snooze, a silence, a change to its check's policy, a [maintenance window](maintenance.md#maintenance-window) declared over its target, or its target's monitoring being switched off, Canopy MUST close the incident at once.

> [!NOTE]
> Lingering damps a check source's flapping, and does not delay the effect of an operator's action.

Canopy MUST keep each incident's membership history: which issues joined and left it, and when.
The operator interface MUST present the membership history as the incident's timeline.
An issue MAY leave and rejoin the same incident.

The timeline SHOULD order issues by effective result, most severe first, and issues sharing a result most recent first.
An issue with no recorded result SHOULD be ordered below every graded one.
The timeline SHOULD order the incident's [notes](#notes) most recent first, below every issue.

Canopy MUST re-evaluate the incident membership of the affected issues upon an operator action that changes which issues count: a change of monitoring switch, of group membership, of rank, of policy, or of silence.
A policy change re-grades its check's check states without waiting for the check to report again (see [CHK](checks.md#policy)), and the re-graded results MUST count from then on, in either direction.
A failure graded away MUST close an incident it leaves with no effective failure.
A failure graded in MUST open or join an incident as a reported failure would.
A change of rank MUST move the issues of every application sharing the rank, and of the machine they share it on, to the environment they then belong to.
A change of a group's headline rank MUST move the issues held against the group with it.
Canopy MUST close an incident such a move leaves with no effective failure.
Ranking a pending machine or Kubernetes namespace MUST bring its issues, and the issues of its applications, into incident membership from then on.

Canopy MUST record an issue's state when the report carrying it arrives.
Canopy MUST open, join, leave or close an incident in response within a short, bounded delay of the report, and MAY do so after recording the report rather than with it.

## Notification

Canopy MUST notify [operators](../overview.md#operator) of an incident over its notification channel: the incidents of every environment in a group over the group's notification channel, and Canopy-wide incidents over the operator channel.
Wherever Canopy names an incident target, it MUST name an environment by its group's name followed by its rank, and a production environment by its group's name alone.
On a group's own page, the operator interface SHOULD name an environment by its rank alone.

Canopy MUST notify an incident once it has stayed open past its grace period, and only while an effective failure is live, so the notification waits out any lingering.
An incident that closes before its notification is sent MUST NOT notify.
Canopy MUST record whether an incident notified, as its published flag.
An effective failure of an escalating check (see [CHK](checks.md#policy)) MUST notify at once, bypassing any remaining grace period.
Where the incident has already notified, such a failure joining it MUST escalate it with a further notification, at most once per incident.
A policy change that makes a member's live failure escalating MUST escalate the incident as such a join would.
A notified incident MUST notify again when it closes.

A notified incident still open a day after it opened MUST send a reminder, and another for each further day it stays open.
Where reminders for several days fall due at once, Canopy MUST send one.
A reminder MUST wait out any lingering as the opening notification does, and a reminder whose incident closes while lingering MUST NOT be sent.

The opening notification, an escalation and a reminder MUST each summarise the incident as it stands when the notification is sent, including issues that joined during the grace period.
The summary MUST give the incident target, the incident's worst live result as the notification's severity, critical where a live failure escalates, and how many of its live issues sit at each result.
The summary MUST then list the live issues in timeline order, one line each, giving the issue's result, its headline or its check where it has none, and the application or machine it is held against.
An issue held against a group or Canopy as a whole MUST carry no location.
The list MUST show at most five issues, and MUST count any beyond those at its end.
A reminder MUST lead with how long the incident has been open.

Where Canopy gives up delivering a notification, it MUST raise a [self-alert](../private-server/self-alerts.md) as a failure, naming the notification's kind, its incident target and the last error.
That self-alert MUST stay active until an operator resolves it.

## Resolution

Canopy MUST offer an [administrator](../overview.md#administrator) to resolve an incident, open or closed, recording the administrator and a reason.
Resolving an incident MUST resolve each of its open issues with the same attribution.
An issue already resolved MUST keep its own resolution.
A resolved incident MUST close.
Canopy MUST offer an administrator to undo an incident's resolution, which MUST clear the resolution record and MUST NOT reopen the incident.

## Notes

Canopy MUST hold free-form notes on each issue and each incident.
A note holds:

| member | meaning |
| --- | --- |
| text | markdown, rendered as [FLT](../servers/overview.md#notes) defines |
| author | the operator's login, or the name of the fleet query access token the note was written through |
| author kind | `agent` for a note written through a fleet query access token, `operator` for any other |
| written | when the note was written |
| revision | the note's revision, which changes whenever the note is edited |
| deleted | for a deleted note, who deleted it and when |

Canopy MUST refuse a note whose text is empty or only whitespace.

Canopy MUST offer an administrator, in the [operator interface](../overview.md#operator-interface), to add a note and to delete any note.
Through the [fleet query interface](../private-server/mcp.md#notes), Canopy MUST offer an administrator, and a fleet query access token holding the notes grant (see [MCP](../private-server/mcp.md#access-tokens)), to add a note and to edit and delete a note of author kind `agent`.
Canopy MUST refuse a write to a note through the fleet query interface from any other caller.
Through the fleet query interface, Canopy MUST refuse to edit or delete a note of author kind `operator` unless the caller is the operator who wrote it, and MUST name that as the reason.

An edit MUST state the revision of the note it was made against.
Canopy MUST refuse an edit if the note has changed since that revision, and MUST return the note as it stands.
An edit that leaves the text unchanged MUST NOT make a new revision.
Canopy MUST keep the text each edit replaced, with who made the edit and when.
Canopy MUST refuse to edit a deleted note.

Deleting a note MUST remove it from the notes presented, and Canopy MUST keep it, recording who deleted it and when.
Canopy MUST present deleted notes only to an administrator who asks for them.
Canopy MUST present an issue's or an incident's notes newest first.

Canopy MUST audit the adding, editing and deleting of a note (see [AUD](../platform/audit-log.md)).
The audit entry MUST name the note and its author, and MUST NOT carry the text.
