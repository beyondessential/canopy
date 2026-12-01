---
id: MNT
---

# Maintenance windows

These requirements apply to maintenance windows: their declaration, the targets each covers, the suspension each imposes, their ending, and their presentation.

## Terminology

### Maintenance window

An operator's declaration, bounded in time, that an application, one or several machines, a group, or one of a group's environments is being worked on.

### Grain

The level of the fleet a maintenance window is declared at: a group, one of a group's environments, a machine, or an application.

### Line of descent

A grain, every grain that contains it, and every grain it contains, nested as group, environment, machine, application.

### Settle period

The time after a maintenance window ends during which its suspension persists.

## Declaring

Canopy MUST offer an administrator the declaration of a maintenance window over exactly one of:

- one application;
- one machine;
- several machines of one environment;
- one group;
- one of a group's environments.

A declaration MUST give the time the work is expected to end, and Canopy MUST refuse an expected end that is not in the future.
A declaration MAY give a note saying what is being done.
Canopy MUST record the operator who declared the window and when, with the expected end and the note.
Canopy MUST audit declaring, amending and lifting a maintenance window (see [AUD](../platform/audit-log.md)).

A maintenance window over a machine MUST cover the machine's own checks and those of every application running on it.
A maintenance window over several machines MUST cover each of them as a window over that machine alone would.
Canopy MUST refuse a window over several machines that are not all in one environment.
A maintenance window over one application MUST cover that application's checks, and MUST NOT cover the machine's own checks or those of any other application on the machine.

A maintenance window over a group MUST cover the group's own checks and those of every machine in it, including a machine that joins while the window holds.
A maintenance window over one of a group's environments MUST cover the machines in that environment (see [GRP](../servers/groups.md#environments)), and MUST NOT cover anything else of the group.
A maintenance window over a group's headline environment MUST NOT cover the group's own checks.

> [!NOTE]
> A group's own checks are on none of its headline environment's machines, though their incidents are that environment's.

A target MUST stay suspended until the last maintenance window covering it has ended: for an application, its own window and its machine's; for a machine, the window naming it, its environment's and its group's.

A group and each of its environments are separate targets of a declaration.
A target MUST have at most one open maintenance window.
A declaration over a target that has an open window MUST amend that window, and Canopy MUST record who amended it and when.
A machine MUST be named by at most one open maintenance window, whether alone or among several, and a window over several machines is the window of each of them.
A maintenance window is the work of its declarer and of the operator whose amendment of it stands (see [ANSRUN](../private-server/ansible/runs.md#work-under-way)).

Canopy MUST NOT open a maintenance window of its own accord other than when an Ansible run starts.
When an Ansible run starts, Canopy MUST declare a window over the targets the run acts on, and the operator holding the run's lease MUST be its declarer (see [ANSRUN](../private-server/ansible/runs.md#work-under-way)).
A window a run declared MUST last the run, in place of lasting to an expected end.
Taking over the lease MUST pass the window to the new holder as an amendment.

The operator interface MUST offer the declaration over an environment from that environment's open upgrade plan, prefilled with the plan's window and note (see [UPG](../private-server/upgrade-plans.md)).
An environment MUST be declarable whether or not an upgrade plan is open on it.
An upgrade plan's planned window MUST NOT suspend anything on its own.

The operator interface MUST offer the declaration over an open incident's target from that incident.
A group's page, a machine's page and an application's page MUST each offer the declaration over that record from its maintenance section, and SHOULD offer it again at the head of the page beside the page's other actions.
The control at the head of the page SHOULD read "Maintenance" whatever the target's state.
Where the target has an open window of its own, that control MUST open as an amendment of it, and MUST offer to lift it.

## Choice of grain

A declaration MUST start at the grain it was offered from, and the operator interface MUST show that grain before anything is declared.
Canopy MUST offer to retarget the declaration to any grain on the starting grain's line of descent:

| starting grain | grains offered |
| --- | --- |
| application | its machine, the machine's environment, and its group |
| machine | its group, the environment it is in, and its applications |
| environment | its group, the machines in it, and their applications |
| group | each of its environments, and every machine and application in it |

From an environment, or from one of its machines, Canopy MUST also offer the choice of several of the environment's machines, and SHOULD list that choice between the environment and its machines.
A grain the starting grain has none of MUST be passed over: a machine in no group offers its applications alone, and a pending machine offers its group with no environment between them.
The operator interface SHOULD list the choices in the order they nest, group over environment over machine over application.
The operator interface SHOULD list a group's pending machines under the group, apart from its environments.

Retargeting onto a grain that has an open window of its own MUST make the declaration an amendment of that window.
The operator interface MUST say so, and MUST show that window's expected end and note.
The amendment MUST change only the fields the operator has explicitly changed.

A declaration offered from an open incident MUST start at the incident's environment.
The operator interface MUST mark a choice that leaves any of the incident's failing checks contributing as not covering them all.
Coverage MUST be reckoned against the incident's failures alone (see [INC](incidents.md#membership)).

Canopy MUST NOT offer to retarget the declaration an upgrade plan offers, or the one the start of an Ansible run makes (see [UPG](../private-server/upgrade-plans.md) and [ANSRUN](../private-server/ansible/runs.md#work-under-way)).

## Moving a window

Canopy MUST offer an administrator to move an open maintenance window, as an amendment, to any grain on its target's line of descent.
A moved window MUST remain the same window, keeping its declarer and the time it was declared.
Canopy MUST record the move as an amendment, and the window is the mover's work from then on as well as its declarer's.

A moved window MUST be the new target's window from the move on, and MUST join the new target's history when it ends.
The target it left MUST keep the window in its own history over the span the window covered it.

The operator interface MUST list a grain that has an open window of its own, and a machine another open window names, and MUST NOT offer either as the destination of a move.
Canopy MUST refuse a move onto either.
Canopy MUST offer to move a maintenance window over several machines by adding or removing machines of its environment.
A window left naming a single machine is that machine's window.

A declaration offered over a target that has an open window of its own MUST be an amendment of that window from the start, wherever it is offered from, and choosing another grain in it MUST move that window.
A declaration offered over a target with no window of its own MUST declare at the grain chosen.

A maintenance window declared from an upgrade plan's offer is that plan's window.
Canopy MUST offer to amend and to lift it, and MUST refuse to move it off the plan's environment (see [UPG](../private-server/upgrade-plans.md#when-a-plan-is-met)).
Any other window over that environment MUST move as any window does.
Canopy MUST refuse to move a maintenance window an Ansible run's lease is being served against while that lease is held (see [ANSRUN](../private-server/ansible/runs.md#work-under-way)).

The targets a move newly covers MUST be suspended from the moment of the move.
The targets a move leaves uncovered MUST serve the settle period as though the window had ended over them.
Canopy MUST audit a move and MUST NOT notify it.
Canopy MUST NOT notify when the targets a move left uncovered are watched again.

## Suspension

While a maintenance window holds over a target, Canopy MUST observe, grade and present the target's checks exactly as it would without the window.
While a maintenance window holds over a target, an issue on that target MUST NOT contribute to an incident: it MUST NOT open one, join one, or notify.

When a maintenance window is declared or moved over a target, each issue on that target MUST leave any open incident it is in.
An incident whose last effective failure leaves in this way MUST close at once, as it does on any operator action (see [INC](incidents.md#membership)).
Where that close is notified, the notice MUST say that maintenance was declared.

A maintenance window MUST NOT suspend a Canopy-wide check (see [SELF](../private-server/self-alerts.md)).

A maintenance window holds off Ansible runs by other operators over the environments it covers (see [ANSRUN](../private-server/ansible/runs.md#work-under-way)).

## Ending

Canopy MUST offer an administrator to lift an open maintenance window.
Canopy MUST end a maintenance window when its expected end passes.
Canopy MUST record which of the two ended the window, with the operator and the time.

Canopy MUST offer an administrator to amend an open window's expected end before it passes.
Canopy MUST refuse to amend or reopen a maintenance window that has ended.

A maintenance window a run declared has no expected end, and MUST end when the run's lease ends, whether released or expired.
Canopy MUST offer the operator whose work such a window is to hold it, giving it an expected end, and MUST refuse a hold by anyone else.
A held window MUST end as any other window does, whatever becomes of the lease.

Canopy MUST retain an ended maintenance window as its target's maintenance history.
A window over several machines MUST be retained in the history of each of them.

## Settling

Suspension MUST persist for the settle period after a maintenance window ends, and MUST suppress exactly the things the window suppressed.
The settle period MUST be the same for every window.
When the settle period elapses, every issue still degraded on the target MUST contribute to incidents from then on.

> [!NOTE]
> A machine is back before the check sources on it have reported again, and a machine whose every check source is stale is unreachable (see [CHK](checks.md#reachability)).
> Without a settle period, a machine that had just come back would raise an incident for having been away as long as the work took.

## Notification

Canopy MUST notify operators when a maintenance window is declared and again when it ends, over the channel that carries the target's incidents, which for a machine is its group's (see [INC](incidents.md#notification)).
The declaration notice MUST name the target, the operator, the expected end and the note.
For a window a run declared, the declaration notice MUST say that the window lasts the run, in place of an expected end.
The ending notice MUST say whether an operator lifted the window, its expected end passed, or the run's lease ended, and when the target is watched again.

## Presentation

A target under a maintenance window MUST present its own health and reachability.
Wherever its health and reachability are presented as they currently stand, the operator interface MUST mark the target as under maintenance, distinguishably from a target that is not monitored (see [CHK](checks.md#monitoring-gate)).

The mark MUST be drawn at the grain the window is over: an application's dot, a machine's mark, an environment's row, or a group's card.
A window over several machines MUST mark each of them.
An application's dot SHOULD be hollowed.
The mark MUST sit on the target, and MUST NOT be repeated on each of the target's checks.

Every target a window reaches, marked or not, MUST have its health muted, and MUST carry the window and when it ends.
Wherever an expected end would be shown, a window a run declared MUST read as lasting until the run ends.

A target serving out the settle period MUST keep the mark, distinguished from the mark of a target whose window holds.
The targets a move leaves uncovered MUST be marked as settling at the grain the window was over before it moved.
The mark of a holding window SHOULD move, and the mark of a settling one SHOULD be still.
A mark drawn with room SHOULD be crossed, and a mark drawn small SHOULD pulse.
The operator interface MUST NOT animate the mark for a reader who has asked for less motion, and MUST tell the two apart for that reader by weight alone.
The status legend MUST name both marks.

Canopy MUST present every open maintenance window across the fleet in one view, giving for each the target it covers, its declarer, when it ends, and its note.

A target's page MUST present its open window, with the actions to amend and to lift it, and its ended windows as history.
A machine named by a window over several machines MUST present that window as its own, naming the other machines it covers.
An application MUST present the window over the machine it runs on.
A machine covered by its group's window or its environment's MUST present that window.
In both cases the page MUST name the target that holds the window and link to it.
A group MUST present the windows over its environments beside its own, each naming the environment it covers, and MUST offer the actions to amend and to lift each of them.
