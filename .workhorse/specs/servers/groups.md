---
id: GRP
---

# Groups

These requirements apply to the state Canopy holds against a group, a group's project details, the ranks and environments of a group's members, and a group's headline rank.

## Terminology

### Group

The unit Canopy holds shared state against.

### Rank

The environment tier of a machine and the applications on it.

### Environment

A group's members at one rank.

### Pending

The state of a machine or application that has no rank yet.

## Group state

Canopy MUST hold the following against a group:

| state | meaning |
| --- | --- |
| backup configuration | one backup configuration and the repository it names, with the group's passphrase, retention and placement (see [BKO](../private-server/backup.md)) |
| notification channel | one channel the group's incidents are announced on, with the delays before an incident opens and closes, carrying the incidents of every environment in the group (see [INC](../monitoring/incidents.md)) |
| domains | the domains the group claims, from which its applications' DNS name grants work (see [DOM](domains.md)) |
| billing identity | one billing identity, from which every member's effective billing labels derive (see [APP](application-types.md#billing-attribution)) |
| Ansible variables | the Ansible variables set on the group and on each of its environments (see [ANSVAR](../private-server/ansible/variables.md)) |
| notes | free-form notes, with the history of their changes (see [FLT](overview.md#notes)) |
| project details | as defined under [Project details](#project-details) |

A machine that belongs to no group has none of this state.
[INC](../monitoring/incidents.md#targets) defines the incident target of such a machine's issues, and [APP](application-types.md#billing-attribution) its billing labels.

Canopy MUST NOT restrict a group's members by application type or by rank.

## Project details

A group carries three project details:

| detail | form |
| --- | --- |
| project | free text |
| PM in charge | one person, named by a tailnet login or an email address |
| contact on the ground | free text |

Each detail is optional.
Canopy MUST trim each detail, and MUST treat a blank one as cleared.
Canopy MUST refuse a PM in charge that is not shaped as a login or an email address: text on either side of exactly one `@`, with no whitespace and no angle bracket.

Wherever Canopy presents the PM in charge, it MUST name them by the display name it holds for that login, compared ignoring case.
Where Canopy holds no display name for the login, it MUST name the PM in charge by the login or address as entered.

The group's page SHOULD present the project details in a panel of their own, beside the group's notes.
The operator interface MUST present an empty detail as none.

Canopy MUST offer the editing of any group's project details to an operator at the PM access level or above (see [ADM](../private-server/access-levels.md#the-levels)).
The operator interface MUST edit the project details in a form of their own, holding only the three details.
The form SHOULD suggest for the PM in charge each operator who holds the PM access level through the PM list or through a `pm` grant in the tailnet policy, by display name and login (see [ADM](../private-server/access-levels.md#how-a-level-is-held)).
The form MUST accept any login or email address typed in.

> [!NOTE]
> Editing is open to every PM, and not to the PM in charge alone: a group with no PM in charge needs someone to name one, and PMs cover for each other.
> The form holds nothing a PM cannot change, so editing the details leads a PM to no control of an administrator's.

Canopy MUST grade the editing of project details as a write (see [SAFE](../private-server/safety-modes.md#grading-the-operator-surface)).
Canopy MUST audit a change to a group's project details, and the audit entry's detail MUST hold each detail changed with its value before and after (see [AUD](../platform/audit-log.md)).
A save that leaves the project details unchanged MUST NOT record an audit entry.

## Environments

A rank MUST be one of `production`, `clone`, `demo`, `test` and `dev`.
The ranks are ordered, `production` the highest, then `clone`, `demo`, `test` and `dev`.

A machine MUST carry at most one rank.
Every application on a machine MUST carry its machine's rank.
The applications in one namespace of a Kubernetes cluster MUST share one rank, as the applications on one machine do (see [K8S](../monitoring/kubernetes.md#the-shape-canopy-relies-on)).

Canopy MUST offer an administrator to rank a machine and to rank an application.
Ranking a machine, or any application on it, MUST rank the machine and every application on it.
Canopy MUST accept a rank for a machine on which no application has reported.
A rank, once set, is changed and never cleared (see [FLT](overview.md#editing)).

An application arriving on a ranked machine MUST take the machine's rank.
An application arriving in a namespace whose applications carry a rank MUST take that rank.
An application arriving on a machine with no rank, or in a namespace whose applications carry none, is pending.
A machine with no rank is pending, and so is every application on it.
Canopy MUST keep a pending machine or application pending until an administrator ranks it.

Canopy MUST count a ranked machine in the environment its rank names, whether or not any application on it has reported.
Canopy MUST NOT count a pending machine or application in any environment.
A group with nothing ranked has no environments.

An environment carries:

- its upgrade plans (see [UPG](../private-server/upgrade-plans.md#a-plan));
- the incidents on it (see [INC](../monitoring/incidents.md#targets));
- the maintenance windows declared over it (see [MNT](../monitoring/maintenance.md#declaring));
- its version (see [APP](application-types.md#versions)).

Canopy MUST hold all other shared state against the group.

## A group's headline rank

A group holds no rank of its own.
A group's headline rank is the highest rank held by any live machine or application in the group.
A group with nothing ranked has no headline rank.

The fleet listing SHOULD bucket each group under its headline rank, and SHOULD leave a group with no headline rank out of that bucketing.

A group's headline environment is its members at its headline rank.
A group with no headline rank has no headline environment.
[INC](../monitoring/incidents.md#targets) defines the incident target of a group's own issues.

A group's headline version is defined by [APP](application-types.md#versions), and its billing stage by [APP](application-types.md#billing-attribution).

## Naming

Wherever Canopy names a group, in the operator interface and in its API, it MUST name it a group.

The `billing.deployment` cost-allocation label names the group (see [APP](application-types.md#billing-attribution)).

> [!NOTE]
> Some infrastructure outside Canopy calls an environment a deployment.
> An installation of Canopy is the [Canopy instance](../overview.md#canopy-instance), so a zone list, an ingress or an account key belongs to the Canopy instance and to no group.
