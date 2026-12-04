---
id: MCP
---

# Fleet query interface

These requirements apply to the fleet query interface, through which a fleet query client reads Canopy's records of the fleet and writes triage decisions, notes and incident memory, to the access tokens that admit a fleet query client from outside the tailnet, and to the interface's page in the operator interface.

## Terminology

### Fleet query client

Software an operator runs that calls the fleet query interface.

### Fleet query access token

A bearer credential an administrator mints to admit a fleet query client to the fleet query interface from outside the tailnet.

### Grant

A write a fleet query access token is permitted, fixed when the token is minted.

## Borrowed terms

| term | meaning |
| --- | --- |
| tool | a named operation a server exposes, with an input schema, as defined by the [Model Context Protocol](https://modelcontextprotocol.io/specification) |
| prompt | a named message template a server offers, as defined by the Model Context Protocol |
| instructions | the guidance a server returns to a client on initialisation, as defined by the Model Context Protocol |
| Streamable HTTP | the HTTP transport defined by the Model Context Protocol |

## Access

Canopy MUST serve the fleet query interface over the Model Context Protocol's Streamable HTTP transport, at two paths with distinct authentication.
Canopy MUST answer each request on its own, and MUST NOT require a fleet query client to keep a session.

> [!NOTE]
> A Canopy instance can run several replicas behind one address, and a session held by one replica is unknown to the next request's.

On the operator path, `/api/mcp` beside the private API, Canopy MUST authenticate every caller by tailnet user identity, as the rest of the operator interface does.
Canopy MUST admit every operator to the operator path, and MUST NOT admit a tagged tailnet device to it.

On the internet-facing path, `/mcp`, Canopy MUST authenticate every caller by a fleet query access token presented as a bearer token in the `Authorization` header.
Canopy MUST NOT admit a request to the fleet query interface on the strength of a device's [identity](../overview.md#identity), and MUST NOT admit a fleet query access token to the device API.
Canopy MUST refuse a missing, malformed, unknown, revoked or expired token alike, with 401 and a `Bearer` challenge, and MUST NOT disclose which it was.
Canopy MUST rate limit failed authentications from one source address.

Canopy MUST attribute each request to its caller: the operator on the operator path, the access token's name on the internet-facing path.

## Access tokens

Canopy MUST offer an administrator to mint, list and revoke [fleet query access tokens](#fleet-query-access-token).
A token carries an administrator-chosen name, the administrator who minted it, when it was minted, its grants, and when it was last used.
Canopy MUST refuse a blank name.
A token MUST expire one year after it is minted, and Canopy MUST NOT offer a means of choosing or extending a token's lifetime.

Canopy MUST present a token's secret once, at minting, and MUST NOT present or log it again.
Canopy MUST store a digest of the secret, and MUST NOT store the secret.
Revoking a token MUST take effect on the token's next request.
Canopy MUST record when each token was last used.

A token carries the [grants](#grant) chosen when it is minted, out of:

| grant | permits |
| --- | --- |
| `triage` | recording, withdrawing and editing vulnerability triage decisions |
| `notes` | adding notes to issues and incidents, editing and deleting notes written through an access token, replacing the notes of a group, machine or application, and recording, amending, retiring and restoring [incident memory](../monitoring/incident-memory.md) entries |

A token MUST be minted with no grant unless the administrator chooses one.
Canopy MUST NOT change a token's grants after minting.
The token list MUST present each token's grants.

Canopy MUST raise a [self-alert](self-alerts.md#conditions), check `mcp-token-expiry` under the `canopy` check source, as a failure, from fifteen days before an unrevoked token expires until the token is revoked.

## Reads and writes

Every tool MUST only read, except the tools this spec names as writes.
Canopy MUST mark each tool, in the tools it lists, as only reading or not.
Canopy MUST refuse a write, without effect, to a caller not permitted it: on the operator path, a caller who is not an administrator; on the internet-facing path, a token without the grant that holds the write.
Canopy MUST audit each write as the action it takes, as when the action is taken in the operator interface (see [AUD](../platform/audit-log.md)), with the caller as its actor.

## Queries

Canopy MUST offer exactly the tools and the prompt this section names, each describing its inputs and returning a structured result.
In the tables below, an input marked `?` is optional.
An identifier input or output is a UUID unless named otherwise.

Wherever a result carries the identifier of a group, machine or application, it MUST carry that record's name beside it, as [FLT](../servers/overview.md#naming) defines.
Where a result is a list cut short by its bound, it MUST say so.

The interface's instructions MUST tell a fleet query client that machines and applications are distinct, which tools answer about each, and that a machine's checks are read on the machine.

### Discovery

| tool | inputs | result |
| --- | --- | --- |
| `find_servers` | `query`?, `type`?, `rank`?, `group_id`?, `include_archived`? (default false), `limit`? (default 200) | applications whose name, URL or identifier contains `query`, each with its identifier, name, URL, type, rank, group, monitored and archived flags, when it was last seen, its last known version, its reachability and its health, with how many matched and how many were returned |
| `find_machines` | `query`?, `group_id`?, `platform`?, `cloud`?, `include_archived`? (default false), `limit`? (default 200) | machines whose name, reported hostname or identifier contains `query`, each with its identifier, name, group, cloud-hosted, monitored and archived flags, platform, how many applications run on it, and its health, with how many matched and how many were returned |
| `find_groups` | `query`?, `limit`? (default 200, at most 200) | groups whose name, identifier or [project details](../servers/groups.md#project-details) contain `query`, each with its live member count, effective version, highest rank among its members, backup configuration state, and when it last backed up |

`find_servers` MUST NOT carry a version for an application whose type has no version (see [APP](../servers/application-types.md#versions)).

### Detail

| tool | inputs | result |
| --- | --- | --- |
| `get_server` | `server_id` | one application: its type, rank, name, URL, cloud-hosted, monitored and archived flags, notes and notes revision, group, how many other applications share its group, the machine or Kubernetes cluster it runs on, its reported figures (platform, database engine version, runtime version, bestool version, timezone), its reachability, its health, and its latest status with its own checks |
| `get_machine` | `machine_id` | one machine: its name, group, cloud-hosted flag, geolocation, monitored and archived flags, notes and notes revision, tags, its reported figures (platform, hostname, operating system timezone, bestool version, processor count, memory, uptime, filesystems, addresses), its health, the applications on it each with its health, and for each backup type it can run whether it is enabled, its effective schedule with the layer it comes from, its next backup and its most recent successful backup |
| `get_group` | `group_id` | one group: its name, notes and notes revision, tags, project details, effective version, its members each with its version and health, its backup configuration, per-type schedules, its machines' schedule overrides, repository statistics and snapshots, recent backup and maintenance runs, and when its repository was last inspected |

`get_server`'s checks MUST be the application's own checks as the operator interface presents them (see [CHK](../monitoring/checks.md#presentation)), and MUST NOT include its machine's.
A machine's backup capability and history MUST be reported on the machine, once however many applications run on it (see [BAK](../public-server/backup.md)).

### Versions

| tool | inputs | result |
| --- | --- | --- |
| `list_versions` | `include_drafts`? (default false) | the known Tamanu versions, each with its number, release status, head release date, changelog summary, and how many live applications report running it |
| `get_version` | `version` | one Tamanu version: its changelog, known issues, the later versions available as updates from it, and the applications that run it, with their count |

### Planned upgrades

| tool | inputs | result |
| --- | --- | --- |
| `list_upgrade_plans` | none | each open [upgrade plan](upgrade-plans.md), named by its group and rank, with the version the environment runs, its target, its planned date and time, whether the date has passed unmet, its note, and who recorded it and when; and each group's headline environment that runs behind the newest published version with no plan, with how far behind it is |
| `get_upgrade_plan_history` | `group_id` | every plan the group's environments have had, newest first, each with its rank, target, planned date and time, note, outcome (open, met, replaced or withdrawn), who recorded, amended and withdrew it and when; and the group's environments, each with the version it runs and how far behind the newest published version that is |

### Fleet triage

| tool | inputs | result |
| --- | --- | --- |
| `fleet_summary` | none | application counts by type, by software and by rank, the distribution of running versions, a rollup of application health, the number of groups, and a rollup of backup health |
| `find_backup_problems` | `group_id`? | the current backup problems, fleet-wide or in one group, graded by urgency: machine and backup type pairs overdue against their schedule, types that have never reported a backup, groups whose backup repository is in an error state, recent failed backup runs, and maintenance runs that appear stuck |

### Backups

| tool | inputs | result |
| --- | --- | --- |
| `list_backup_runs` | `group_id`?, `machine_id`?, `outcome`? (`success` or `failure`), `since_days`?, `limit`? (default 50, at most 200) | backup runs, each with its group, machine, device, backup type, purpose, outcome, error, bytes uploaded and transferred, snapshot and its logical size, and when it was reported |
| `list_maintenance_runs` | `group_id`?, `kind`? (`quick` or `full`), `outcome`? (`success`, `failure` or `running`), `since_days`?, `limit`? (default 50, at most 200) | repository maintenance runs, each with its group, kind, start and finish, outcome, error and bytes reclaimed |
| `get_backup_defaults` | none | for each backup type, the Canopy-wide default schedule and retention, whether it is enabled automatically, and whether a schedule below the floor is allowed |

### Restore replicas

| tool | inputs | result |
| --- | --- | --- |
| `find_restore_replicas` | `group_id`?, `consumer_device_id`?, `enabled_only`? (default false) | [restore replica](../public-server/restore-replicas.md) declarations, each with its consumer device and its name, group, machine, backup type, intent, name, overdue threshold, whether it is enabled, whether the consumer advertises its intent, and when a restore of it was last verified healthy |
| `get_restore_replica` | `replica_id` | one declaration, with its consumer's intent descriptor and its recent restore checks |

### Incidents and issues

| tool | inputs | result |
| --- | --- | --- |
| `find_incidents` | `since_days`? (default 7), `group_id`?, `status`? (`open`, `resolved` or `all`, default `all`), `limit`? (default 100) | the [incidents](../monitoring/incidents.md) open at any point in the window, each with its group and rank, status (open, closed or resolved), when it opened, closed and was resolved, who resolved it and why, whether it escalated, whether it was published, how long it was open, and how many issues it covers; with how many were returned and how many of those were published |
| `get_incident` | `incident_id` | one incident, with its notes and the issues attached to it, each issue with its observed and effective results, check source, check name, message, the scope it is filed at and the record that scope names, whether it is active, and when it joined and left the incident |
| `find_issues` | `active_only`? (default true), `results`?, `group_id`?, `machine_id`?, `application_id`?, `since_days`?, `limit`? (default 100) | issues across the fleet, each with the scope it is filed at and the record that scope names, its check source, check name, observed and effective results, message, degraded instances, whether it is active, when it was first and last seen, resolved and snoozed until |
| `get_issue` | `issue_id` | one issue, with its detail and instances, its resolution, its notes, and the incidents it is or was part of |
| `get_check_documentation` | `source`, `check_name` | the check's [documentation](../monitoring/checks.md#documentation) and its current policy |
| `get_check_stability` | `checks` (1 to 32 pairs of `source` and `check_name`), `application_id`?, `group_id`? | each matching check state's [stability](../monitoring/checks.md#stability) record and derived flap statistics, with the state's target, check source, check name, observed and effective results, and whether it is active |

`find_incidents` MUST return each incident open at any point in the window: one still open, and one closed no earlier than the window's start.
The interface's instructions MUST tell a fleet query client to count published incidents (see [INC](../monitoring/incidents.md#notification)) when it summarises or ranks incidents.

`find_issues` filtered by application MUST return the application's own issues, as the application presents them, and MUST NOT return its machine's.

`get_issue` and `get_incident` MUST return each note newest first, with its author, whether it was written by an operator or through an access token, its revision and its time.

`get_check_documentation` MUST take a check's presented name as other tools return it (see [CHK](../monitoring/checks.md#names)).
It MUST read a prefix as an application type only where it names one, and otherwise MUST read the name whole.
Where a bare name matches only application types' checks, it MUST refuse the call, listing the presented names it could mean.
Its description MUST tell a fleet query client to prefer the documentation over inferring a check's meaning from its name.

### Vulnerabilities

| tool | inputs | result |
| --- | --- | --- |
| `find_vulnerabilities` | `source`?, `status`?, `min_severity`?, `scope`?, `package`?, `workspace_package`?, `has_suggestion`?, `include_closed`? (default false), `search`?, `sort`?, `cursor`?, `page_size`? (default 50, at most 200), `fields`?, `include_details`?, `group_by`? | a page of items, with how many match in all and a cursor for the next page; or, with `group_by`, each group with how many matching items fall in it |
| `get_vulnerability` | `id`, `source` | one item in full |
| `record_vulnerability_decisions` | `decisions` (at most 100, each an `id`, a `source` and its `entries`) | the outcome for each item, in the order given |
| `withdraw_vulnerability_decisions` | `items` (at most 100, each an `id` and a `source`), `reason` | the outcome for each item, in the order given |
| `edit_vulnerability_decision` | `id`, `source`, `workspace_package`?, `reason`?, `issue_url`? | the edited decision |

An item is a vulnerability within one source, as [VUL](../security/vulnerabilities.md) defines.

`find_vulnerabilities` MUST filter, search and order as the operator interface's list does, and MUST order a search by relevance.
Each item carries its identifier and aliases, summary, severity, source, affected packages with their scopes and minimum fix versions, the number of machines it exposes for a Linux item, its triage status with the current decision and whether that decision was withdrawn or edited, whether it is closed, and the model's suggestion where there is one.
Where `fields` names fields, the result MUST carry only those, with the identifier and source always included.
The result MUST NOT carry an advisory's details unless `fields` names them or `include_details` is set.
`group_by` MUST be one of `package`, `workspace_package`, `scope`, `source` and `status`, and Canopy MUST count an item in each group it falls in.

`get_vulnerability` MUST return the advisory's details and affected ranges with the versions that fix it; for a repository, the affected packages on the default branch with each one's version and minimum fix version, the workspace packages that reach it, whether directly, the scope and shortest chain of packages of each path, and the commit they were read at; for Linux, the exposed machines with each one's group, installed version and minimum fix version; its decision history; and the model's suggestion with its reasoning and basis (see [VTR](../security/vulnerability-triage.md)).

Every description of a tool that returns a model's suggestion, and every suggestion it returns, MUST say that the suggestion was made without access to source code.

`record_vulnerability_decisions`, `withdraw_vulnerability_decisions` and `edit_vulnerability_decision` are writes held by the `triage` grant, with the rules of [VTR](../security/vulnerability-triage.md#decisions) and [VTR](../security/vulnerability-triage.md#changing-a-decision).
A recorded decision MAY replace any current decision, an operator's included.
Canopy MUST judge each item of a batch on its own, record and audit each valid one, and refuse each invalid one with the reason.
Canopy MUST present a decision made through the interface as made through it by its caller.

The prompt `triage_vulnerabilities` takes a tracked `repository`, and MUST refuse a repository Canopy does not track, naming those it does.
It MUST guide a fleet query client that holds the repository's source to list the repository's items needing triage, group and order them for a person to review, and read how the code uses each vulnerable package.
It MUST tell the fleet query client to put its proposed decisions to the person running it in batches of ten, each with a reason naming the checks made, and to record a batch only once the person confirms it.
It MUST tell the fleet query client that the model's suggestions were made without source and are to be checked, that an advisory it cannot verify from the code is left for a person, and that an item needing a fix is `will_fix` whether or not it has an issue to link, and never `accepted_risk`.

### Notes

| tool | inputs | result |
| --- | --- | --- |
| `add_issue_note` | `issue_id`, `body` | the note added |
| `add_incident_note` | `incident_id`, `body` | the note added |
| `edit_note` | `note_id`, `kind`? (`issue` or `incident`), `revision`, `body` | the note edited |
| `delete_note` | `note_id`, `kind`? | the note deleted |
| `replace_notes` | `id`, `kind`? (`group`, `machine` or `application`), `notes`, `revision` | the notes replaced, with their new revision |
| `get_notes_history` | `id`, `kind`? | the record's notes revision log, newest first, each revision with its text, author, means and time |

`add_issue_note`, `add_incident_note`, `edit_note`, `delete_note` and `replace_notes` are writes held by the `notes` grant.
Issue and incident notes are defined by [CHK](../monitoring/checks.md) and [INC](../monitoring/incidents.md#resolution), and record notes by [FLT](../servers/overview.md#notes).

A note added through the interface MUST be attributed to its caller.
Canopy MUST refuse `edit_note` and `delete_note` on a note an operator wrote, naming that as the reason, unless the caller is that operator on the operator path.
Canopy MUST refuse `edit_note` where the note has changed since the revision given, returning the note as it stands.

`get_group`, `get_machine` and `get_server` return the record's notes with their revision.
Where `kind` is absent and `id` names more than one record, `replace_notes` and `get_notes_history` MUST refuse the call, naming the kinds it names.
Where `kind` is absent and `note_id` names a note on an issue and one on an incident, `edit_note` and `delete_note` MUST refuse the call, naming both.
Canopy MUST refuse `replace_notes` where the notes have changed since the revision given, returning the current notes and revision.
Canopy MUST record a change made through `replace_notes` in the record's revision log as made through the interface by its caller.

### Incident memory

| tool | inputs | result |
| --- | --- | --- |
| `find_memory` | `query`?, `link_kind`? (`fleet`, `group`, `check` or `incident`), `group_id`?, `check_source`? with `check_name`?, `incident_id`?, `include_retired`?, `limit`? (default 50, at most 200) | matching entries, newest amended first, each with its identifier, title, body, link resolved to a name beside its identifier, revision and when it was last amended |
| `get_memory_entry` | `id` | one entry, with its history |
| `get_memory_index` | `group_id`?, `window_days`? (default 90) | the index described below |
| `record_memory_entry` | `title` (at most 512 characters), `body` (at most 16,384 characters), `link`? (a group, an incident, or a check by source and presented name) | the entry recorded |
| `amend_memory_entry` | `id`, `revision`, `title`?, `body`?, `link`?, `clear_link`? | the entry amended |
| `retire_memory_entry` | `id`, `reason` (at most 500 characters) | the entry retired |
| `restore_memory_entry` | `id`, `revision`, `to_revision` | the entry restored |

`get_memory_index` MUST return:

- every current entry in compact form (identifier, title, link resolved to a name, when last amended), grouped as fleet-wide, per group, per check and per incident;
- the checks that have been part of the most incidents in the window, each with how many incidents, how many were published, when the latest was, the groups they were on, and how many entries link to the check;
- the groups with the most incidents in the window, each with how many incidents, how many were published, and how many entries link to the group;
- the incidents in the window that carry notes, each with its target, status, how many notes, and when the latest was written.

Narrowing to a group MUST narrow the second, third and fourth lists to that group's incidents, and the first to entries that are fleet-wide or link to the group, one of its incidents, or a check it has had incidents on.
`get_memory_index` MUST list a check or group that has had incidents and has no entry linked, with no entry.

`record_memory_entry`, `amend_memory_entry`, `retire_memory_entry` and `restore_memory_entry` are writes held by the `notes` grant.
Canopy MUST refuse `amend_memory_entry` and `restore_memory_entry` where the entry has changed since the revision given.

### Alert triage

| tool | inputs | result |
| --- | --- | --- |
| `get_alert_triage_guidance` | none | the guidance by which a [triage agent](../monitoring/alert-triage.md#triage-decision) triages an incident notification |

The interface's instructions MUST tell a fleet query client to read the guidance before triaging an alert, and to record its verdict with `add_incident_note`.

### Audit log

| tool | inputs | result |
| --- | --- | --- |
| `find_audit_entries` | `window_days`? (1 to 90, default 7), `actor`?, `action`?, `record`?, `include_routine`? (default false), `limit`? (default 50, at most 200) | matching entries of the [audit log](../platform/audit-log.md), newest first, each with when it happened, its actor, its action, the records it acted on, its detail, and, for an entry committed ahead of its action, whether it was done, failed or is unconfirmed |

`find_audit_entries` MUST leave out routine actions unless `include_routine` is set or `action` names one.
It MUST NOT reach back further than ninety days, and its description MUST say so.
Canopy MUST refuse a longer window, naming the limit.

## Result semantics

An application's reachability MUST be as [CHK](../monitoring/checks.md#reachability) defines.
An application's last known version MUST be retained however long the application has been silent.

The health and reachability states and the backup classifications (overdue, never reported, failed, stuck) the interface reports MUST be those the operator interface presents for the same records.
An application's health MUST be its own checks', and a machine's its own checks'.

Version adoption counts and the version distribution MUST count live applications by the version each currently reports.

## In the operator interface

Canopy MUST offer every operator a page of the operator interface for the fleet query interface, in the [Query section](query.md).
The page MUST present the interface's instructions, each tool with its description, its inputs and whether it writes, and each prompt with its arguments, as the operator path gives them.

### Calling a tool

The page MUST offer to call any tool through the operator path, as the operator, with a form built from the tool's inputs, including inputs that are lists or objects of further inputs.
The page MUST leave out the control that calls a tool the operator is not permitted to call, as [ADM](access-levels.md#presenting-controls-by-level) requires.
The page MUST present the arguments the form makes, as the tool receives them, for copying into a fleet query client.
The page MUST present a call's result, or the reason the call was refused with whatever the refusal returns.
The page SHOULD present a result as data whose nested parts can be folded away.
The page MUST present an identifier in a result as a link to its record's page, where the name of the field holding it says which kind of record it names and the operator interface has a page for that kind.
For a field named `id`, the name of the object or list holding it MUST be taken as the field's name.
The control that calls a tool MUST carry the tool's [grade](safety-modes.md#handler-grades), presented as [SAFE](safety-modes.md#presenting-graded-controls) defines.

> [!NOTE]
> The fleet query interface holds no sessions, so a tool's grade governs the page's control and not the call it makes.

The page MUST hold the chosen tool or prompt and the form's arguments in its address.
Opening the address MUST choose that tool or prompt and fill its form with those arguments, and MUST NOT call the tool or render the prompt.
Where the address names a tool or prompt the operator path does not offer, the page MUST say so.
Where the address holds arguments the form cannot hold, the page MUST say which, and MUST leave them out of the form.

> [!NOTE]
> A shared address that called the tool on opening would let a link make a write as whoever opens it.

### Rendering a prompt

The page MUST offer to render any prompt through the operator path, with a form built from the prompt's arguments, and MUST present the messages it returns.

### Connecting a client

The page MUST present the address of the operator path, and of the internet-facing path when the [internet-facing address](../overview.md#internet-facing-address) is configured, each with a client configuration for copying.
The configuration for the internet-facing path MUST carry the `Authorization` header, with a placeholder where the token goes.
The page MUST say where a [fleet query access token](#fleet-query-access-token) is minted.
