---
id: ACCROL
---

# Roles and permissions

These requirements apply to the permissions a request is decided by: the catalogue of nouns, the roles that bundle permissions, the holdings that give roles to principals, and the roles Canopy seeds.

## Terminology

### Permission

A verb on a noun of the catalogue.

### Role

A named set of permissions, held by principals.

### Holding

One principal's holding of one role, directly or through a grant.

## Permissions

A permission's verb is Read or Write.
A permission MUST apply across all of Canopy, and MUST NOT be narrowed to a group, an environment or a record.
A role holding Write on a noun that accepts Read MUST be taken to hold Read on that noun too.

Wherever a spec offers an action to an operator, Canopy MUST admit to it a caller holding Read on the noun the action falls under.
Wherever a spec offers an action to an [administrator](../../overview.md#administrator), Canopy MUST admit to it a caller holding Write on the noun the action falls under.
A spec that names a permission for an action holds the action to that permission alone.

A principal bound to a machine acts on the device API for that machine alone, whatever permissions it holds (see [ACC](overview.md#bound-principal)).
A principal bound to no machine MUST NOT be admitted to an action of the device API that acts for the calling machine.

## The catalogue

The catalogue MUST hold these nouns, in these sections:

| section | noun | verbs | Read admits | Write admits | spec |
| --- | --- | --- | --- | --- | --- |
| Fleet | Groups | Read, Write | reading groups, their environments and ranks | creating and editing groups, and ranking machines and applications | [GRP](../../servers/groups.md) |
| Fleet | Projects | Read, Write | reading project details and the projects view | editing a group's project details | [GRP](../../servers/groups.md#project-details), [PRJ](../../servers/projects.md) |
| Fleet | Machines | Read, Write | reading machines | creating, archiving and restoring machines, issuing and revoking enrolment tickets, and attaching tailnet nodes | [FLT](../../servers/overview.md), [DTR](../device-trust.md), [DID](../../public-server/machine-identity.md) |
| Fleet | Applications | Read, Write | reading applications | naming and archiving applications, and setting their public names | [FLT](../../servers/overview.md), [APP](../../servers/application-types.md) |
| Fleet | Status | Read | reading statuses and check states | | [STA](../../public-server/statuses.md), [CHK](../../monitoring/checks.md) |
| Fleet | Status reports | Write | | pushing a status | [STA](../../public-server/statuses.md#push) |
| Fleet | Checks | Read, Write | reading the check catalogue and its policies | setting check policies, sources, silences, snoozes, resolutions, documentation and manual conditions, and decommissioning checks | [CHK](../../monitoring/checks.md) |
| Fleet | Maintenance windows | Read, Write | reading maintenance windows | declaring, moving, amending and lifting maintenance windows | [MNT](../../monitoring/maintenance.md) |
| Fleet | Upgrade plans | Read, Write | reading upgrade plans | recording, amending and withdrawing upgrade plans | [UPG](../upgrade-plans.md) |
| Fleet | Ansible variables | Read, Write | reading Ansible variables, a secret one by its name alone | setting, restoring and removing Ansible variables that are not secret, importing, and marking machines managed by Ansible | [ANSVAR](../ansible/variables.md), [ANSIMP](../ansible/import.md) |
| Fleet | Secret Ansible values | Read, Write | reading the values of secret Ansible variables | setting, restoring and removing secret Ansible variables | [ANSVAR](../ansible/variables.md) |
| Fleet | Ansible runs | Read, Write | reading run leases | taking, extending, releasing and taking over run leases | [ANSRUN](../ansible/runs.md) |
| Fleet | Tamanu sign-in tokens | Read, Write | reading the record of sign-in tokens issued | issuing a sign-in token | [TSI](../tamanu-sign-in.md) |
| Fleet | Kubernetes clusters | Read, Write | reading Kubernetes clusters | registering Kubernetes clusters, re-issuing their relays' credentials, and setting how long one may go unheard | [K8S](../../monitoring/kubernetes.md) |
| Fleet | Cluster relay connection | Write | | connecting as a Kubernetes cluster relay | [K8S](../../monitoring/kubernetes.md#kubernetes-cluster-relay-connection) |
| Names and certificates | Domains | Read, Write | reading domain claims and zones | claiming and releasing domains | [DOM](../../servers/domains.md) |
| Names and certificates | DNS names | Read, Write | reading DNS names, denials and pauses | declaring, releasing and denying DNS names, pausing applications, giving and revoking applications' grants to manage their DNS names, and registering and reading DNS names as those grants allow | [DNS](../../public-server/dns-names.md), [ADR](../../public-server/addresses.md), [DOM](../../servers/domains.md#permission-for-an-application-to-manage-its-own-dns-names) |
| Names and certificates | TLS certificates | Read, Write | reading certificates | choosing certificate profiles, revoking certificates, and requesting certificates as an application's grants allow | [CRT](../../public-server/certificates.md) |
| Backups and restores | Backups | Read, Write | reading backup configurations, backups and WAL archives | changing backup configurations, layers, capabilities and WAL archiving, queueing and cancelling one-off backups and maintenance runs, and opening and closing restore windows | [BKO](../backup.md), [BKJ](../../jobs/backup.md) |
| Backups and restores | Backup runs | Write | | obtaining backup and WAL archive credentials and targets for, and reporting the backups of, the calling machine | [BAK](../../public-server/backup.md) |
| Backups and restores | Restore replicas | Read, Write | reading declarations, replicas and their outcomes | creating, editing, enabling, disabling and deleting declarations, and asking for tests | [RST](../../public-server/restore-replicas.md) |
| Backups and restores | Restore replica work | Write | | registering consumer capabilities, fetching the worklist, and obtaining restore credentials | [RST](../../public-server/restore-replicas.md) |
| Backups and restores | Restore-health reports | Write | | reporting restore verifications, migration tests and redaction checks | [RST](../../public-server/restore-replicas.md#restore-health-reporting) |
| Backups and restores | Reporting schemas | Read, Write | reading a group's reporting schema pairs, their SQL and their reports | setting the publishing mark and asking for builds | [RPT](../../public-server/reporting-schemas.md) |
| Backups and restores | Escrow | Read, Write | reading the recovery escrow's recipients and proofs | running the proof of a recipient's key | [ESC](../../jobs/escrow.md) |
| Releases | Versions | Read, Write | reading versions, their artifacts and their known issues | publishing versions, yanking them, moving them between draft and published, editing their changelogs, and recording and resolving their known issues | |
| Releases | Artifacts | Read, Write | reading artifacts | registering unscoped artifacts | [ART](../../platform/artifacts.md) |
| Monitoring | Incidents | Read, Write | reading incidents | resolving incidents and undoing resolutions | [INC](../../monitoring/incidents.md) |
| Monitoring | Notes | Read, Write | reading notes | adding, editing and deleting notes on issues and incidents, and replacing the notes of groups, machines and applications | [INC](../../monitoring/incidents.md#notes), [CHK](../../monitoring/checks.md#notes), [MCP](../mcp.md#notes) |
| Monitoring | Incident memory | Read, Write | reading incident memory | recording, amending, retiring and restoring memory entries | [MEM](../../monitoring/incident-memory.md) |
| Monitoring | Vulnerabilities | Read, Write | reading vulnerabilities | asking for a repository to be read again | [VUL](../../security/vulnerabilities.md) |
| Monitoring | Vulnerability reports | Write | | reporting the packages installed on the calling machine | [PKG](../../public-server/packages.md) |
| Monitoring | Vulnerability triage decisions | Read, Write | reading triage decisions | recording, withdrawing and editing triage decisions | [VTR](../../security/vulnerability-triage.md#decisions) |
| Access | Principals | Read, Write | reading principals, their credentials and holdings | creating, deleting and suspending principals, adding, editing and revoking credentials, and giving and ending direct holdings | [ACC](overview.md) |
| Access | Roles | Read, Write | reading roles | creating, editing, suspending and deleting roles | this spec |
| Access | Grants | Read, Write | reading tailnet grants and machine grants | creating, editing, suspending and deleting grants | [ACCGRT](grants.md) |
| Access | Relying parties | Read, Write | reading relying parties and identity grants | registering, editing and removing relying parties, and granting and revoking identity grants | [IDP](../identity-provider.md) |
| Access | Identity tokens | Write | | requesting an identity token, as the subject's identity grants allow | [IDT](../../public-server/identity-tokens.md) |
| Access | Audit log | Read | reading the audit log | | [AUD](../../platform/audit-log.md) |
| Access | SQL playground | Read | running queries in the SQL playground and reading its history | | [QRY](../query.md#sql-playground) |
| Access | Canopy settings | Read, Write | reading Canopy's own settings | changing any setting of Canopy's no other noun covers | |

A permission admits a principal to an action, and the per-subject grants of [DOM](../../servers/domains.md#permission-for-an-application-to-manage-its-own-dns-names) and [IDP](../identity-provider.md#grants) decide which application or machine it acts for.

## Roles

A role carries a name, its permissions and its members, and nothing else.
Canopy MUST refuse a blank role name, and a name another role holds, compared ignoring case.
Canopy MUST offer an administrator to create a role, to edit its name and permissions, to suspend and resume it, and to delete it.
A role's suspension MUST record who suspended it, when, and the reason.
Suspending a role MUST withhold its permissions from every member from the next request, and resuming it MUST restore them.
Deleting a role MUST end every holding of it and MUST remove it from every grant that gives it.
Canopy MUST NOT mark any role as built in, and MUST NOT refuse to edit, suspend or delete a role on the strength of its being seeded.

The roles list MUST present each role's name and state, its members with the number holding it each way, a summary of its permissions, and when a member last used it.
A role's page MUST present its permissions as a matrix of the catalogue's nouns, by section, against the two verbs, leaving blank a verb the noun does not accept.
A role's page MUST present its members, each with how it holds the role.

## Holdings

A principal holds a role directly, or through a tailnet grant or a machine grant (see [ACCGRT](grants.md)).
Wherever a role is presented as held, Canopy MUST present how it is held, naming the grant where it is held through one.
A holding MUST be live only while the role is live and, for a holding through a grant, while the grant is live.

Canopy MUST offer an administrator to give a principal a role directly, with an optional end date and an optional reason, and to end a direct holding.
A direct holding with an end date MUST end when that date passes.
Wherever a direct holding with an end date is presented, Canopy MUST present the date.
A principal holding a role directly whose end date falls within seven days SHOULD be presented with a warning.

Canopy MUST audit giving and ending a direct holding, naming the principal and the role.

## Seeded roles

A Canopy instance MUST start with these roles:

| role | permissions |
| --- | --- |
| `admin` | every verb on every noun |
| `pm` | Write on projects and on Tamanu sign-in tokens |
| `everyone` | Read on every noun accepting Read, other than secret Ansible values, reporting schemas, principals, roles, grants, relying parties, the audit log and the SQL playground |
| `fleet-machine` | Read on machines, and Write on status reports, backup runs, vulnerability reports, DNS names, TLS certificates and identity tokens |
| `releaser` | Write on versions and on artifacts |
| `restore-consumer` | Read on backups and restore replicas, and Write on restore replica work and restore-health reports |
| `relay` | Write on cluster relay connection |
| `triage` | Write on vulnerability triage decisions |
| `notes` | Write on notes and on incident memory |

> [!NOTE]
> A role holds a verb on a noun and nothing finer, so `releaser` holds everything Write on Versions admits, yanking among them, where the device roles it replaces kept yanking to an administrator.
> Splitting it again means a noun of its own, not a third verb.

A Canopy instance MUST start with the `admin` and `pm` tailnet grants, and with the default cases of the tailnet grants and the machine grants (see [ACCGRT](grants.md#seeded-grants)).
