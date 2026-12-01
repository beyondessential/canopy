---
id: MEM
---

# Incident memory

These requirements apply to the incident memory: the entries it holds, how they change, who reads and writes them, and the page that presents them.

## Terminology

### Incident memory

The store of short titled entries that carry knowledge from past incidents to later investigations.

### Memory entry

One titled entry in the incident memory.

## Entry contents

A memory entry holds:

| member | meaning |
| --- | --- |
| title | at most 512 characters |
| body | free-form markdown, at most 16,384 characters |
| link | optional: one group, one check, or one incident |
| recorded | who recorded the memory entry, and when |
| amended | who last amended the memory entry, and when |
| retired | whether the memory entry is retired, and if so who retired it, when and why |
| revision | the memory entry's revision, which changes whenever the memory entry changes |

A memory entry with no link MUST apply to the fleet as a whole.
A link to a check MUST name the check by its [check source](checks.md#check-source) and its presented name (see [CHK](checks.md#names)), and the memory entry MUST apply wherever that check is filed.
Canopy MUST refuse a link to a group, a check or an incident it holds no record of.

Canopy MUST trim a memory entry's title and body.
Canopy MUST refuse a memory entry whose title is blank.
Canopy MUST refuse a title over 512 characters or a body over 16,384 characters, naming the limit.

A memory entry carries knowledge a later investigator would otherwise rediscover, such as a recurring cause, how a check's failure was told apart from another, a standing quirk of a site, a misleading reading, where a fix is kept, or who answered for a site or check.
The [triage agent](alert-triage.md#triage-agent) keeps its knowledge here (see [TRI](alert-triage.md#memory-upkeep)).
The record of one incident's span is the incident's own timeline and notes (see [INC](incidents.md#membership)).

## Changing entries

Canopy MUST offer the amendment of a memory entry's title, body and link, each replaceable on its own.
An amendment MUST state the revision of the memory entry it was made against, and Canopy MUST refuse it if the memory entry has changed since.
An amendment that changes nothing MUST NOT make a new revision.
Canopy MUST refuse to amend a retired memory entry.

Canopy MUST offer the retirement of a memory entry, recording who retired it and a reason.
Canopy MUST refuse a retirement with a blank reason or a reason over 500 characters.
Canopy MUST refuse to retire a memory entry already retired.
Canopy MUST NOT offer a retired memory entry by default.
Canopy MUST keep a retired memory entry in full, with its history, and MUST offer it to a search that asks for retired memory entries.

Canopy MUST offer the restoration of a memory entry to an earlier version of itself.
A restoration MUST state the revision of the memory entry it was made against and the version to restore, and Canopy MUST refuse it if the memory entry has changed since.
A restoration MUST give the memory entry that version's title, body and link, and MUST make the memory entry current if it was retired.
A restoration MUST be a new version in the memory entry's history, and MUST NOT remove the versions after the one restored.

Canopy MUST keep in a memory entry's history every version it has had, every retirement and every restoration, each with who made it, the means, and when.
The means MUST be one of the [operator interface](../overview.md#operator-interface), and a fleet query access token through the [fleet query interface](../private-server/mcp.md#incident-memory).
The operator interface SHOULD present the history newest first.

Canopy MUST audit the recording, amending, retiring and restoring of a memory entry (see [AUD](../platform/audit-log.md)).
The audit entry MUST name the memory entry and the revision it concerns, and MUST NOT carry the memory entry's text.

## Access

Canopy MUST offer memory entries to every [operator](../overview.md#operator) to read in the operator interface.
Canopy MUST NOT record, amend, retire or restore a memory entry through the operator interface other than at an [administrator](../overview.md#administrator)'s request.
Through the fleet query interface, Canopy MUST offer memory entries to every caller to read.
Through the fleet query interface, Canopy MUST NOT record, amend, retire or restore a memory entry other than at the request of an administrator, or of a fleet query access token holding the notes grant (see [MCP](../private-server/mcp.md#access-tokens)).
A caller that may write memory entries MUST be able to amend, retire and restore any memory entry, whoever recorded it.

> [!NOTE]
> The incident memory is kept chiefly by fleet query clients, with operators reading and contributing to it, so a fleet query client keeps it correct whoever wrote the memory entry it corrects.
> A note on an issue or an incident is its author's own statement on the record, which is why a fleet query client cannot edit a note an operator wrote (see [INC](incidents.md#notes)).

## The memory page

The operator interface MUST offer a page, under incidents, listing the memory entries.
The list SHOULD be ordered newest amended first.
The page MUST offer a free-text search matched against titles and bodies.
The page MUST offer filters narrowing the list to one link kind, to one group, check or incident, or to the memory entries relevant to an incident, and MUST offer to include retired memory entries.
The memory entries relevant to an incident MUST be those linked to the incident, to the group of its [incident target](incidents.md#incident-target), or to a check among its issues.
The page MUST hold the search and every filter in its address.
Each memory entry MUST open to its body, rendered as [FLT](../servers/overview.md#notes) defines, its link resolved to the group, check or incident it names, and its history.
The page MUST offer an administrator the recording, amending, retiring and restoring of memory entries.

An incident's page MUST present how many memory entries are relevant to it, leaving retired memory entries out, as a link to the memory page filtered to those memory entries.

## Memory index

Canopy MUST offer the index of the incident memory through the fleet query interface, as [MCP](../private-server/mcp.md#incident-memory) defines.
