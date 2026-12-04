---
id: CNP
---

# Canopy

Canopy keeps the record of a fleet of machines and the applications they run, monitors them, and holds the state they share.

## Requirements notation

The key words MUST, MUST NOT, REQUIRED, SHALL, SHALL NOT, SHOULD, SHOULD NOT, RECOMMENDED, NOT RECOMMENDED, MAY and OPTIONAL in Canopy's specifications are to be interpreted as described in BCP 14 ([RFC 2119](https://www.rfc-editor.org/rfc/rfc2119), [RFC 8174](https://www.rfc-editor.org/rfc/rfc8174)) when, and only when, they appear in all capitals, as here.

## External documents

| document | covers |
| --- | --- |
| [RFC 2119](https://www.rfc-editor.org/rfc/rfc2119) and [RFC 8174](https://www.rfc-editor.org/rfc/rfc8174) | the requirement keywords above |
| [OpenID Connect Core 1.0](https://openid.net/specs/openid-connect-core-1_0.html) and [OpenID Connect Discovery 1.0](https://openid.net/specs/openid-connect-discovery-1_0.html) | the issuer of [IDP](private-server/identity-provider.md) and the tokens of [IDT](public-server/identity-tokens.md) |
| [RFC 7516](https://www.rfc-editor.org/rfc/rfc7516), [RFC 7518](https://www.rfc-editor.org/rfc/rfc7518) and [RFC 7638](https://www.rfc-editor.org/rfc/rfc7638) | the sign-in token and its key of [TSI](private-server/tamanu-sign-in.md) |
| [RFC 6454](https://www.rfc-editor.org/rfc/rfc6454) | the origins of [TSI](private-server/tamanu-sign-in.md) |
| [Model Context Protocol](https://modelcontextprotocol.io/specification) | the fleet query interface of [MCP](private-server/mcp.md) |
| [OpenAPI Specification](https://spec.openapis.org/oas/latest.html) | the public API document of [API](platform/api-compatibility.md) and [APIC](platform/api-client-crate.md) |
| [Semantic Versioning 2.0.0](https://semver.org/spec/v2.0.0.html) | the version ranges of [ART](platform/artifacts.md) and the compatibility bar of [API](platform/api-compatibility.md) |
| [OSV schema](https://ossf.github.io/osv-schema/) | the advisories of [VUL](security/vulnerabilities.md) and [PKG](public-server/packages.md) |
| [SPDX](https://spdx.github.io/spdx-spec/) | the dependency scopes of [VUL](security/vulnerabilities.md) |
| [GitHub Flavored Markdown](https://github.github.com/gfm/) | the notes of [FLT](servers/overview.md) |

## Terminology

### Operator

A person who uses Canopy to run the fleet, admitted to an action by holding Read on the noun it falls under (see [ACCROL](private-server/access/roles.md#permissions)).

### Administrator

A caller holding Write on the noun an action falls under.
Defined in [ACCROL](private-server/access/roles.md#permissions).

### Principal

One identity known to Canopy, which holds credentials and roles and is the actor the audit log names.
Defined in [ACC](private-server/access/overview.md#principal).

### Role

A named set of permissions, held by principals.
Defined in [ACCROL](private-server/access/roles.md#role).

### Permission

A verb, Read or Write, on a noun of the catalogue.
Defined in [ACCROL](private-server/access/roles.md#permission).

### PGRO

The Kubernetes operator Canopy drives to restore backups into replicas.
Defined in [PGRO](restore-operator/overview.md).

### Machine agent

The software on a machine that authenticates as the machine's device, reports on the machine and its applications, and acts on the answers Canopy gives it.

### Kubernetes cluster relay

The component Canopy runs inside a Kubernetes cluster to determine that Kubernetes cluster's checks and file them with Canopy.
Defined in [K8S](monitoring/kubernetes.md#kubernetes-cluster-relay).

### Restore consumer

A device that restores backups into replicas as Canopy directs.
Defined in [RST](public-server/restore-replicas.md#restore-consumer).

### Fleet query client

Software an operator runs that calls the fleet query interface.
Defined in [MCP](private-server/mcp.md#fleet-query-client).

### Canopy instance

An installation of Canopy.

### Operator interface

The web interface through which an operator reads and changes Canopy's records.

### Internet-facing address

The address at which a Canopy instance is reached from outside the tailnet, where the instance is configured with one.

### Fleet

The machines, Kubernetes clusters and applications a Canopy instance holds records of.
Defined in [FLT](servers/overview.md).

### Machine

A computer an operator has entered into the fleet.
Defined in [FLT](servers/overview.md#machine).

### Kubernetes cluster

A Kubernetes cluster whose applications Canopy monitors.
Defined in [K8S](monitoring/kubernetes.md#kubernetes-cluster).

### Host

The machine or Kubernetes cluster an application runs on.
Defined in [FLT](servers/overview.md#host).

### Application

A piece of software running on a host, known to Canopy through reports.
Defined in [FLT](servers/overview.md#application).

### Type

The slug naming the software an application is an instance of, together with the role the application plays within that software.
Defined in [APP](servers/application-types.md#type).

### Device

A principal that authenticates to the device API.
Defined in [DTR](private-server/device-trust.md#device).

### Identity

The enrolled keys, tailnet node and tailnet tags a device authenticates by.
Defined in [DTR](private-server/device-trust.md#identity).

### Tamanu

An application of type `tamanu-central` or `tamanu-facility`.
Defined in [TSI](private-server/tamanu-sign-in.md#tamanu).

### Group

The unit Canopy holds shared state against.
Defined in [GRP](servers/groups.md#group).

### Rank

The environment tier of a machine and the applications on it.
Defined in [GRP](servers/groups.md#rank).

### Environment

A group's members at one rank.
Defined in [GRP](servers/groups.md#environment).

### Pending

The state of a machine or application that has no rank yet.
Defined in [GRP](servers/groups.md#pending).

### Group domain

A domain within a managed zone that a group controls.
Defined in [DOM](servers/domains.md#group-domain).

### Managed zone

A DNS zone Canopy can create and change records in.
Defined in [DOM](servers/domains.md#managed-zone).

### Status

One check source's complete current picture of a machine and the applications on it.
Defined in [STA](public-server/statuses.md#status).

### Reported figure

A fact about a machine or an application, derived from the detail its check sources report.
Defined in [FIG](private-server/figures.md#reported-figure).

### Check

A named condition on a target, carrying a result.
Defined in [CHK](monitoring/checks.md#check).

### Check source

A named component that reports checks to Canopy, identified by a short string.
Defined in [CHK](monitoring/checks.md#check-source).

### Check state

The record Canopy keeps of one check source's check on one target.
Defined in [CHK](monitoring/checks.md).

### Issue

A check state whose effective result is warning or failed.
Defined in [CHK](monitoring/checks.md#issue).

### Self-alert

A Canopy-wide check by which Canopy reports a problem with its own operation.
Defined in [SELF](private-server/self-alerts.md#self-alert).

### Incident

A span of trouble on one incident target, aggregating the issues active on it over that span.
Defined in [INC](monitoring/incidents.md#incident).

### Incident target

The environment, or Canopy as a whole, an incident is on.
Defined in [INC](monitoring/incidents.md#incident-target).

### Incident memory

The store of short titled entries that carry knowledge from past incidents to later investigations.
Defined in [MEM](monitoring/incident-memory.md).

### Maintenance window

An operator's declaration, bounded in time, that an application, one or several machines, a group, or one of a group's environments is being worked on.
Defined in [MNT](monitoring/maintenance.md#maintenance-window).

### Upgrade plan

The record that one of a group's environments intends to move to a version.
Defined in [UPG](private-server/upgrade-plans.md#upgrade-plan).

### Backup type

A name under which a machine agent registers a kind of backup it can run.
Defined in [BAK](public-server/backup.md#backup-type).

### Backup configuration

The record of where a group's backup repository lives and how Canopy reaches it.
Defined in [BKO](private-server/backup.md#backup-configuration).

### Replica

A database restored from one machine's backup of one backup type.
Defined in [RST](public-server/restore-replicas.md#replica).

### Reporting schema

The set of database views a Tamanu application's reports read from.
Defined in [RPT](public-server/reporting-schemas.md#reporting-schema).

### Identity token

A token Canopy issues to a machine naming the machine or one of its applications.
Defined in [IDT](public-server/identity-tokens.md#identity-token).

### Safety mode

The extent of change a session may make at a given moment.
Defined in [SAFE](private-server/safety-modes.md#safety-mode).

### Fleet query access token

A bearer token credential of a fleet query agent, which admits a fleet query client from outside the tailnet.
Defined in [MCP](private-server/mcp.md#fleet-query-access-token).
