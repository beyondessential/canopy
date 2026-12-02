---
id: SAFE
---

# Safety modes

These requirements apply to the safety mode each session of the operator interface runs in, the grade each handler of the private API requires, and the presentation of both in the operator interface.

## Terminology

### Safety mode

The extent of change a session may make at a given moment: read-only, write or danger.

### Session

The record Canopy holds of one client of the operator interface, named by an identifier the client presents with each request, holding a safety mode.

### Grade

The safety mode a handler, or a control in the operator interface, requires.

### Raise

A change of a session to a higher safety mode for a limited time.

### Mode control

The control of the operator interface that presents the session's safety mode and offers to raise and lower it.

### Blocked control

A control the operator could use in a higher safety mode than their session holds.

## The modes

The safety modes are read-only, write and danger, in ascending order.
Each mode MUST permit everything the modes below it permit.

A session MUST begin in read-only.
Canopy MUST return a raised session to read-only ten minutes after the raise, whatever requests the session has made since.

Canopy MUST accept requests at a raised grade for one minute longer than the raise lasts.
The operator interface MUST NOT present that minute.

> [!NOTE]
> The extra minute keeps a request already in flight as a raise ends from being refused for an expiry the operator could not anticipate.

## Raising and lowering

The operator interface MUST offer a raise from the mode control and from a blocked control (see [Raising from a blocked control](#raising-from-a-blocked-control)).
From the mode control, a raise to write MUST take effect without confirmation.
From the mode control, a raise to danger MUST ask the operator to confirm first.

The mode control MUST offer to lower the mode at any time, taking effect at once.

The mode control MUST offer every mode to every operator.
Canopy MUST accept a raise to any mode from any operator, whatever their access level.

> [!NOTE]
> A raise authorises nothing.
> Each handler admits a caller by the caller's access level (see [ADM](access-levels.md)), and a safety mode guards against mistakes within the actions that level admits.

## Raising from a blocked control

Activating a blocked control MUST ask the operator to confirm a raise to the mode the control requires, for a control requiring write as for one requiring danger.
The confirmation MUST be titled with the control's action name (see [Presenting graded controls](#presenting-graded-controls)), and MUST say the action needs that mode.
Its confirming choice MUST say the action continues in that mode.
For a control requiring danger, the confirmation MUST give every reason declared by the handlers the control calls (see [Handler grades](#handler-grades)).
A control requiring danger MUST raise straight to danger, from write as from read-only.
A blocked save MUST ask for the mode its submission needs as the form stands when the save is activated.

Confirming MUST raise the session to that mode and then carry out the activation as it would be carried out unblocked, whether the control makes a change itself or opens or leads to a form, dialog or confirmation for one.
A control with a confirmation of its own MUST still present that confirmation after the raise.
Activating the control again while its raise is being asked for or made MUST do nothing further.

Cancelling MUST leave the mode and the control as they were.
If the raise fails, the operator interface MUST tell the operator that their mode is unchanged, and MUST NOT carry out the action.
The operator interface MUST keep the values entered in a form whether the operator confirms, cancels or the raise fails.

A blocked item in a menu MUST close the menu when chosen, before asking for the raise.

A blocked control MUST be reachable from the keyboard, and activating it there MUST do as clicking it does.
Pressing Enter in a field of a form whose save is blocked MUST do as activating the save does.
Focus MUST move into the confirmation without landing on its confirming choice.
When the confirmation closes without the action opening something of its own, focus MUST return to the control.

## The session

Canopy MUST hold each safety mode against one session, and MUST NOT hold one against an operator.
An operator working in two clients MUST have two sessions, whose modes are independent.

Canopy MUST hold each session's mode itself, and MUST decide every graded request against that mode, whatever the client states about its own mode.
A session's mode MUST hold across every instance of the private server, and MUST survive a restart.

A client that has lost its record of its own mode MUST treat itself as read-only.
Canopy MUST NOT require a session for a request graded read-only.
Canopy MUST decide as read-only a request presenting a session identifier that is unknown, expired or another login's.
Canopy MUST decide as read-only a request that presents no session and does not name itself as a command's or a script's.

Canopy MUST NOT hold a request that names itself as a command's or a script's to any grade, danger included, and MUST decide it by the caller's access level alone.
An Ansible run takes, extends and releases its lease this way (see [ANSRUN](ansible/runs.md#run-leases)).
The operator interface MUST NOT name itself as a command or a script.

Canopy MUST retire a session no request has presented for a day.

## Handler grades

Every handler of the private API MUST declare the grade it requires.
A handler that declares no grade MUST fail the build.
Canopy MUST make each handler's grade available to the operator interface.

A handler that changes nothing MUST be graded read-only, however sensitive its read.
The SQL playground, which runs an operator's query in a read-only transaction that is always rolled back, MUST be graded read-only.

A handler that changes something MUST be graded danger where any of these reasons holds for it, and write otherwise:

| reason | holds where the handler | presented as | qualifies | does not qualify |
| --- | --- | --- | --- | --- |
| irreversible | makes a change that cannot be undone from the operator interface | it cannot be undone | deleting a backup configuration | creating one |
| fleet | acts on the fleet, beyond amending Canopy's own records | it acts directly on the fleet | revoking a machine's certificate | renaming a group |
| unprotects | removes a protection without destroying anything at the time | it removes a protection | closing a machine's restore window, pausing certificate renewal | |
| issues | issues credentials or trust material | it issues credentials | minting a fleet query access token, changing the certificate authority | |
| invalidates | invalidates credentials or trust material | it invalidates credentials | | |

A handler graded danger MUST declare each reason that holds for it.
A handler graded danger that declares no reason MUST fail the build.
Canopy MUST make each handler's declared reasons available to the operator interface beside its grade.
The operator interface MUST give the operator the reasons in the order of the table, worded as its presented column.

Canopy MUST grade a change to a backup schedule write at every layer, including setting it to manual-only and clearing it (see [BKO](backup.md#editing-schedules)).

Canopy MUST grade adding a machine write, including adding it with its reachability check silenced.
Canopy MUST grade silencing a check on an existing machine danger.

> [!NOTE]
> A machine being added has no alerting yet to remove, so a silence it is added with removes no protection.

Canopy MUST grade write a handler that lets an already trusted machine obtain credentials, such as opening a machine's restore window.

> [!NOTE]
> Making a machine trusted is graded danger, and the decision to trust it is made there.

Canopy MUST grade signing in to Tamanu read-only (see [TSI](tamanu-sign-in.md)).

> [!NOTE]
> The token signing in issues is the caller's own, for one Tamanu, for a minute, and issuing it changes nothing on the fleet or in Canopy's records.

Canopy MUST grade recording, withdrawing and editing a vulnerability triage decision write (see [VTR](../security/vulnerability-triage.md)).

Canopy MUST grade every tool of the [fleet query interface](mcp.md) read-only, other than recording, withdrawing and editing triage decisions, which Canopy MUST grade write.
The fleet query interface has no sessions, and Canopy MUST admit its writes by the caller's standing: an administrator on the operator path, and a token holding the triage grant on the token path.
The handlers that mint, revoke and list fleet query access tokens are handlers of the private API, and Canopy MUST grade minting and revoking danger and listing read-only.

Canopy MUST grade read-only the handlers by which an operator reads and changes their own safety mode or [homepage](homepage.md).

> [!NOTE]
> A read-only session has to reach these handlers, and they change only the operator's own session or preference.

Canopy MUST grade a handler by the criteria of this section alone, whatever access level the handler admits.
Every session MUST have a safety mode, whatever the operator's access level.

## Refusals

Canopy MUST refuse a graded request from a session below the grade it requires, naming the grade required.
A client refused for its mode MUST return its mode indicator to read-only, and MUST tell the operator that their raise has lapsed.

## Presenting the mode

The operator interface MUST present the current mode and the time remaining on it at all times, counting down from ten minutes when a raise is made.
While raised, the mode control SHOULD be filled in that mode's colour and wear its stripe (see [Presenting graded controls](#presenting-graded-controls)).
In the mode control's offer of a raise, each mode above read-only SHOULD wear its stripe in its colour, muted at rest, and in full colour under the pointer and for the current mode.

A reloaded page MUST be read-only.

## Presenting graded controls

The operator interface MUST present a control the operator could use in a higher mode as blocked, and MUST NOT remove it.
A blocked control MUST name the grade it requires, and activating it MUST offer the raise (see [Raising from a blocked control](#raising-from-a-blocked-control)).

Every graded control MUST carry an action name, beyond its visible label, naming the record it acts on, such as "Revoke certificate for host-3".

A control that makes several changes MUST carry the highest of their grades.
A control that opens a form, dialog or confirmation for making a change MUST carry the grade of that change.
Where the change a form saves needs a higher grade for some inputs than for others, the form's opener MUST carry the lowest of them, and its save MUST carry the grade of the submission it would make.
A control that opens something also worth reading without making a change, such as a detail view with an edit inside it, MUST NOT carry a grade, and the change inside it MUST.

A control requiring write or danger SHOULD carry its grade as a diagonal stripe in that grade's colour, muted at rest and in full colour under the pointer.
Write and danger stripes SHOULD differ in angle as well as colour.
The operator interface SHOULD use the same treatment throughout, the mode control included.

A control the operator can use SHOULD be drawn in the colour of the grade it requires, which is the colour of its stripe when blocked and of the mode that permits it.
The grade's colour SHOULD take the place of any colour the control would otherwise have.
A control that requires no grade SHOULD keep its own colour.

A control disabled for a reason unrelated to its grade, such as a request in flight or an incomplete form, MUST be presented as disabled and MUST NOT be presented as blocked, whatever the operator's mode.
Such a control MUST carry no stripe and MUST NOT offer a raise.
Once that reason clears, the control MUST be blocked or usable according to its grade.

A control the operator's access level does not reach is left out as [ADM](access-levels.md#presenting-controls-by-level) requires.
