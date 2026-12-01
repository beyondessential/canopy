---
id: AUD
---

# Audit log

These requirements apply to Canopy's record of the actions taken through the operator interface, the device API and the fleet query interface and by its own background work, and to the archive of that record.

## Terminology

### Entry

The record of one action taken: when, by whom, on which records, and with which detail.

### Action

A kind of thing done, named in Canopy's catalogue of actions.

### Actor

The operator, device, fleet query access token or Canopy job that took an action.

### Audited handler

A handler that declares the actions it takes and records an entry for each one it takes.

### Silent handler

A handler that declares that it records no entry.

### Pending entry

An entry committed ahead of its action and not yet settled.

### Lapsed entry

A pending entry past the hour in which it can be settled.

## Coverage

An entry MUST record an action taken, and MUST NOT record the request a caller sent.

Every handler of the operator interface, the device API and the fleet query interface MUST declare itself audited or silent.
Canopy's build MUST fail on a handler that declares neither.
Canopy MUST NOT derive whether a handler is audited from the handler's safety grade (see [SAFE](../private-server/safety-modes.md)).

An audited handler MUST declare the actions it takes.
An audited handler MUST record an entry for each action it takes, including where one request takes several.
Canopy MUST fail a request whose audited handler completes without recording an action, and MUST roll back every change that handler made.
Canopy MUST fail a request whose audited handler records an action it did not declare, and MUST roll back every change that handler made.
A silent handler MUST NOT record an entry.

An audited handler MAY declare that a request changed nothing, as where a save sends the values already held, and the request then completes with no entry.
Canopy MUST fail a request whose handler declares that nothing changed and records an action.

A handler that records only for the records it creates MAY declare its actions as optional, and then completes with no entry when it creates nothing.
Such a handler MUST NOT record an action it did not declare.

On the device API, a handler that issues a credential or trust material, or that changes Canopy's records beyond reporting status, MUST be audited.
A device API handler that only reads MUST be silent.
A status report MUST record an entry for each record it creates, such as an application or a check, and MUST NOT record any other entry.

A background job of Canopy's own MUST record an entry for each change the job declares as recorded.

Canopy MUST roll back an action that errors.
An action that errors MUST leave no entry, other than an entry committed ahead of it (see [Writing as a condition of the action](#writing-as-a-condition-of-the-action)).

## Actions

Every entry MUST name its action from Canopy's catalogue of actions.
An action MUST name a kind of thing done, and MUST NOT name one instance of it.
The facts that vary between instances of an action MUST be held in the entry's detail.

An action's name MUST NOT change, including when the operator interface or an API is reorganised.
An action MUST be recorded the same way whichever interface it is taken through.

> [!NOTE]
> A search by action reaches the whole audit log, the archive included, only while the action's name stays the same.

Every action MUST be either important or routine.
A routine action is one taken at high volume that a reader of the audit log does not look for by default, such as issuing credentials to a backup run or serving an environment to an Ansible run.

## Actors

Every entry MUST name its actor, which is one of:

- an operator, by their tailnet login;
- a device, by its role (see [DTR](../private-server/device-trust.md)), and by the application it acted for where it acted for one;
- a fleet query access token, by the token (see [MCP](../private-server/mcp.md));
- Canopy itself, by the job that acted.

Canopy MUST record a device's enrolment as an action whose actor is the device the enrolment creates.

## Entry contents

An entry MUST hold the time its action was taken, its actor, its action, the records it acted on, and the action's detail.

The records acted on are the machines, groups, applications, configurations, credentials and other records the action concerned.
An action that creates a record MUST name the record it created among the records acted on.
An entry MUST hold each record acted on by the record's identifier and by the record's name as it was when the action was taken.

The detail holds the facts its action defines for an instance, such as the reason given for a revocation or the intent a lease was taken with.
An entry MUST NOT hold anything its action does not define.

An entry MUST NOT hold a secret.
An entry MUST record an issued credential by the credential's identifier.
An action MUST NOT define a secret as part of its detail.

Canopy MUST be able to look entries up by the records they acted on and by values in their detail.
Canopy MUST be able to count entries by values in their detail over a window of time.

## Writing as a condition of the action

Canopy MUST NOT carry out an audited action unless the action's entry is written.
Canopy MUST commit an entry together with the change it records, so that both stand or neither does.

A handler MAY commit an entry ahead of the rest of its action.
An entry committed ahead MUST stand whatever becomes of its action.
An action MUST settle its pending entry at most once, as done or as failed.
Settling a pending entry as done MUST commit together with the rest of the action's work.
Settling a pending entry as failed MUST commit on its own.
An action MUST NOT settle its pending entry as failed unless it knows that its effect did not take place.
Settling MAY add to the entry's detail the facts the action has learned since the entry was committed, such as the identifier of a credential an outside service issued.

A pending entry lapses one hour after it was committed.
Canopy MUST refuse to settle a lapsed entry.
Canopy MUST NOT present a pending entry while it can still be settled.
Canopy MUST present a lapsed entry as unconfirmed.

> [!NOTE]
> The effect a lapsed entry records may have taken place although its action did not complete.

An action with an effect outside Canopy's own records, such as issuing cloud credentials or changing something on a Kubernetes cluster, MUST commit its entry ahead of the effect.
An audited read MUST commit its entry ahead of the read.
Canopy MUST settle the entry of an audited read that fails as failed.
A feature MAY commit an entry ahead in order to keep a decision when its action does not go ahead, such as a refusal with its reason, where that feature's spec requires such an entry.

## Keeping entries

Canopy MUST store the audit log in its database as a history (see [HST](history-storage.md)).
Canopy MUST keep an entry in its database for ninety days.
An action MAY set the retention of its entries to one year, where its entries are few and matter long after the fact.

Canopy MUST NOT remove an entry from its database until the entry's retention has passed and the entry's week has been archived.
Canopy MUST NOT remove an unarchived week from its database, however old.

## Archive

Canopy MUST write the archive to the recovery escrow's storage (see [ESC](../jobs/escrow.md)), under a prefix of its own.
Canopy MUST NOT encrypt the archive to the escrow recipients.

> [!NOTE]
> Canopy reads the archive back.

Canopy MUST write the archive one closed week at a time, as one object per week.
Canopy MUST archive every entry exactly once.
Canopy MUST NOT write a week while an entry in it is pending and can still be settled.
A week's object MUST hold every entry recorded in that week, whatever the entry's retention in the database.
Canopy MUST write an object for a week with no entries.
A week's object MUST be in Parquet format.

A week is archived once its object has been written, read back and checked against the bytes sent, and is under object lock.

Each week's object MUST record the hash of the previous week's object.
The first week's object MUST record that it has no previous week.
Before writing a week, Canopy MUST read back the previous week's object and check that it is unchanged since it was archived.
Canopy MUST raise a self-alert for a previous week that is missing or substituted (see [Self-alerts](#self-alerts)).
Canopy MUST check each archived week it loads for the log page against the hash the following week's object records, and the log page MUST show a break at the week where it falls.

Canopy MUST keep archived weeks indefinitely.
Each archived week MUST be under object lock for the same retention as the recovery escrow's own versions, and MUST remain after the lock expires.

## Reading the log

Reading the audit log in the operator interface MUST require the admin access level.
The operator interface MUST offer an administrator the whole audit log.

The log page MUST list the entries of the last ninety days from Canopy's database alone, and SHOULD list them newest first.
The log page MUST offer filters by actor, by action, by time within those ninety days, and by the records acted on.
The log page MUST list important actions only, unless the reader asks for routine actions too.
Where the reader filters by a routine action, the log page MUST list that action.

Canopy MUST read entries older than ninety days from the archive.
Canopy MUST NOT load entries from the archive other than at an operator's request.
Each such request MUST load entries further back, within the filters in force.

The fleet query interface MUST offer the last ninety days of the audit log to every fleet query client it serves, on the same terms for routine actions (see [MCP](../private-server/mcp.md#audit-log)).

## Self-alerts

The audit log's weekly ranges are provisioned ahead and alerted on as [HST](history-storage.md#running-short) requires of every history.

> [!NOTE]
> With no weekly range to write an entry into, no audited action can be carried out.

Canopy MUST raise a self-alert (see [SELF](../private-server/self-alerts.md)) as a warning when a closed week has gone one day without being archived.
Canopy MUST raise that self-alert as a failure once the earliest entries of an unarchived week are ninety days old.
The self-alert MUST name the weeks outstanding.
Canopy MUST clear the self-alert once every closed week is archived.

Canopy MUST raise a self-alert as a failure when an archived week reads back missing or changed since it was archived.
That self-alert MUST name the week.
Canopy MUST clear that self-alert once the week reads back as it was archived.
