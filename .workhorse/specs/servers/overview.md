---
id: FLT
---

# Machines, applications, and devices

These requirements apply to the records that make up the [fleet](../overview.md#fleet), how each comes to exist and relates to the others, and how operators name, edit, annotate, archive and browse them.

## Terminology

### Machine

A computer an operator has entered into the fleet.

### Application

A piece of software running on a host, known to Canopy through reports.

### Host

The machine or [Kubernetes cluster](../monitoring/kubernetes.md) an application runs on.

## Cardinality

An application MUST run on exactly one host.
A host MAY carry any number of applications, including none.

Canopy MUST hold each fact about a machine against the machine, once, however many applications run on it.
An application on a Kubernetes cluster has no machine, and Canopy MUST NOT present machine facts for it.

A machine MUST have at most one [device](../overview.md#device).
A device MUST belong to at most one machine.
A device of any kind other than a machine principal MUST NOT belong to a machine (see [ACC](../private-server/access/overview.md#principals)).

## Machine creation

Canopy MUST NOT create a machine other than at an administrator's request.
Canopy MUST offer each of the new machine's group, rank, location, silence threshold, monitored setting, notes and tags as optional, and whether its going unreachable alerts (see [CHK](../monitoring/checks.md#reachability)).
Canopy MUST offer to name a tailnet node for the new machine, which it attaches as [tailnet attachment](../private-server/device-trust.md) describes.

Canopy MUST issue an enrolment ticket for a live machine at an administrator's request, and issuing one MUST invalidate any ticket issued for that machine before.
A machine is enrolled once its machine agent presents that ticket (see [DTR](../private-server/device-trust.md)).

The operator interface MUST present a machine that has not yet reported as not yet checked in, and MUST NOT present it as an error.

## Application creation

Canopy MUST NOT create an application other than in response to a report naming it.
Canopy MUST NOT offer an operator any means of creating an application or of setting its type or version.

When a report names an application Canopy holds no record of on that host, Canopy MUST create the application and begin monitoring it.
A new application takes its machine's rank, or is pending where its machine has none (see [GRP](groups.md#environments)).
Canopy MUST audit each application's arrival, with the reporting machine as its actor (see [AUD](../platform/audit-log.md)).

A report MUST NOT remove or archive an application.
An application absent from its host's reports becomes unreachable (see [CHK](../monitoring/checks.md#reachability)) and MUST remain in the fleet until an operator archives it.

> [!NOTE]
> A check source that malfunctions and reports nothing would otherwise remove the applications it monitors, at the moment monitoring is most needed.
> An unreachable application raises an alert; an absent one raises nothing.

## Naming

Every machine MUST have a name.
Canopy MUST trim a machine's name and MUST refuse one that is blank, on creation and on every edit.

An application's name is optional, and Canopy MUST offer an administrator to set and to clear it.
Canopy MUST trim an application's name, and MUST treat a blank one as cleared.
Canopy MUST NOT take an application's name from a report.
The operator interface MUST present an application with no name as the sentence case of its type, so an application of type `tamanu-central` reads as "Tamanu central".

Wherever Canopy names a machine or an application to an operator, including in a check's message, a notification and the operator interface, it MUST use the names this section defines and MUST NOT use a record's internal identifier.
Where one group holds several applications presenting the same name, the operator interface MUST distinguish each by its machine and its rank.

A machine's name is distinct from the hostname its operating system reports, which is a [reported figure](../private-server/figures.md), and from the DNS names its applications serve at.

## Record fields

| field | held on | meaning |
| --- | --- | --- |
| name | machine, application | as defined under [Naming](#naming) |
| device | machine | the device bound by enrolment or [tailnet attachment](../private-server/device-trust.md) |
| group | machine, application | as defined under [Groups](#groups) |
| rank | machine, application | the environment tier (see [GRP](groups.md#environments)) |
| type | application | the application's type and the software and role it decomposes into (see [APP](application-types.md)) |
| public name | application | the name offered to end-user-facing clients (see [APP](application-types.md)) |
| URL | application | where an operator reaches the application (see [SVC](../private-server/service-links.md)), and the origin a [sign-in to Tamanu](../private-server/tamanu-sign-in.md) is sent to |
| DNS names | application | the DNS names the application serves at, with the grants and pause state that work from them (see [DNS](../public-server/dns-names.md)) |
| location | machine | whether the machine is cloud-hosted, and its geolocation |
| silence threshold | machine, application | how long the record may go unreported before it is unreachable (see [CHK](../monitoring/checks.md#reachability)) |
| monitored | machine, application | whether the record's own checks alert (see [CHK](../monitoring/checks.md#monitoring-gate)) |
| notes | machine, application | as defined under [Notes](#notes) |
| tags | machine, application | key/value tags, from which effective billing labels derive (see [APP](application-types.md#billing-attribution)) |

## Groups

A machine MUST belong to at most one group.
An application on a machine MUST belong to its machine's group, and Canopy MUST NOT offer a means of setting an application's group apart from its machine's.
Moving a machine to another group MUST move every application on it.

An application on a Kubernetes cluster takes its group from where it is deployed (see [K8S](../monitoring/kubernetes.md#the-shape-canopy-relies-on)).
A Kubernetes cluster belongs to no group.

## Archival

Canopy MUST archive a machine or an application in place of deleting it, and MUST keep an archived record and its history.
Canopy MUST offer an administrator the archival of an application apart from its machine.
Archiving a machine MUST archive every application on it.

An archived machine or application leaves the live fleet.
An archived machine keeps the rank it was archived at and serves no environment.
Canopy MUST refuse to change the rank of an archived machine with nothing live on it.

The operator interface MUST list archived machines and applications, and MUST offer to restore each from that list.
Canopy MUST refuse to restore a machine whose group is archived until the group is restored.
A restored machine MUST return to the live fleet at the rank it kept, with no device (see [DTR](../private-server/device-trust.md#revocation)).
Restoring a machine MUST NOT restore the applications archived with it.
A restored application MUST take its machine's rank.

## Editing

The operator interface MUST edit a machine and the applications on it in one form, holding a section for the machine and a section for each of its applications.
Editing an application MUST lead to its machine's form.

The machine's section MUST offer its group and its rank, whether or not anything on the machine has reported.
Setting the rank MUST rank the machine and every application on it.
Canopy MUST refuse to clear a rank once set.
The form MUST NOT offer a device.

## Notes

A group, a machine and an application each carry free-form notes.

Notes are GitHub Flavored Markdown, and the operator interface MUST render the current notes and every earlier revision as such.
The renderer MUST keep each line break in the text as a line break.
The renderer MUST drop any inline HTML element or attribute that runs script or embeds another document.
The same rendering applies to incident and issue notes and to [incident memory](../monitoring/incident-memory.md) entries.

Canopy MUST keep every change to a record's notes in the record's revision log, holding the text it replaced, the actor, the means, and the time.
The means is one of:

- the operator interface;
- an [Ansible import](../private-server/ansible/import.md);
- a fleet query access token, through the [fleet query interface](../private-server/mcp.md).

The notes a record is created with MUST start its log.
Clearing the notes is a change.
A save that leaves the notes unchanged MUST NOT record a revision.

The record's page MUST present the revision log, newest first, and MUST offer the text of each earlier revision.

Notes carry a revision, which changes whenever the notes change.
A change made through the fleet query interface MUST state the revision it was made against, and Canopy MUST refuse it if the notes have changed since.

Canopy MUST audit every change to a record's notes, whatever the means (see [AUD](../platform/audit-log.md)).
The audit entry MUST name the record and the revision, and MUST NOT carry the text.

## Navigation

The operator interface MUST offer the fleet browsed by group, with the [projects view](projects.md), the archived records and the [fleet's figures](../private-server/figures.md#fleet-spread) beside it.

Every address of a fleet listing or record MUST sit beneath `/fleet`, in the operator interface and in the private API, with a path segment naming its kind: `/fleet/groups/…`, `/fleet/machines/…`, `/fleet/applications/…`, `/fleet/clusters/…`.

Canopy MUST redirect each of these addresses to its counterpart beneath `/fleet`:

| address | redirects to |
| --- | --- |
| `/servers`, `/servers/archived`, `/servers/figures` | `/fleet`, `/fleet/archived`, `/fleet/figures` |
| `/servers/{id}`, `/applications/{id}`, and each with `/edit` | `/fleet/applications/{id}`, with `/edit` |
| `/machines/{id}`, and with `/edit` | `/fleet/machines/{id}`, with `/edit` |
| `/groups/…` | `/fleet/groups/…` |
| `/api/servers/…`, `/api/applications/…` | `/api/fleet/applications/…` |
| `/api/machines/…` | `/api/fleet/machines/…` |
| `/api/server_groups/…` | `/api/fleet/groups/…` |

A machine's page MUST present the facts the machine reports about itself (its platform, processors, memory, clock and uptime), its own health, the checks filed against it, and the applications on it.
An application's page MUST name the machine it runs on.

A group's page MUST present its machines and, under each, the applications on it, and SHOULD bucket the machines by rank.
A machine that has not reported SHOULD appear under its rank, or apart from the environments where it has none, marked as awaiting check-in.
A pending machine that has reported SHOULD appear apart from the environments, marked as awaiting a rank.

## Machine resolution

Canopy MUST resolve the machine a device belongs to only for a request authenticated by the device's enrolled key or tailnet node credential.
A request authenticated by any other credential MUST resolve no machine.
