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

A person who uses Canopy to run the fleet.

### Administrator

An operator at the admin access level.
Defined in [ADM](private-server/access-levels.md).

### PM

An operator at the PM access level.
Defined in [ADM](private-server/access-levels.md).

### PGRO

The Kubernetes operator Canopy drives to restore backups into replicas.
Defined in [PGRO](restore-operator/overview.md).

### Machine agent

The software on a machine that authenticates as the machine's device, reports on the machine and its applications, and acts on the answers Canopy gives it.

### Canopy instance

An installation of Canopy.

### Operator interface

The web interface through which an operator reads and changes Canopy's records.

### Fleet

The machines, Kubernetes clusters and applications a Canopy instance holds records of.
Defined in [FLT](servers/overview.md).

### Machine

A computer an operator has entered into the fleet.
Defined in [FLT](servers/overview.md#machine).

### Kubernetes cluster

A Kubernetes cluster whose applications Canopy monitors.
Defined in [K8S](monitoring/kubernetes.md).

### Host

The machine or Kubernetes cluster an application runs on.
Defined in [FLT](servers/overview.md#host).

### Application

A piece of software running on a host, known to Canopy through reports.
Defined in [FLT](servers/overview.md#application).

### Device

A record that authenticates to Canopy, holding a role.
Defined in [DTR](private-server/device-trust.md#device).

### Identity

The active keys and tailnet identity a device authenticates by.
Defined in [DTR](private-server/device-trust.md#identity).

### Group

The unit Canopy holds shared state against.
Defined in [GRP](servers/groups.md).

### Rank

The environment tier of a machine and the applications on it.
Defined in [GRP](servers/groups.md).

### Environment

A group's members at one rank.
Defined in [GRP](servers/groups.md).

### Pending

The state of a machine or application that has no rank yet.
Defined in [GRP](servers/groups.md).

### Check

A named condition on a target, carrying a result.
Defined in [CHK](monitoring/checks.md).

### Issue

A check whose effective result is warning or failed.
Defined in [CHK](monitoring/checks.md).

### Incident

The issues active on one target over a span of time.
Defined in [INC](monitoring/incidents.md).
