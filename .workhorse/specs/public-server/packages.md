---
id: PKG
---

# Package reporting

These requirements apply to the report a machine makes of the Linux packages installed on it, and to how Canopy holds and presents that report.

## Borrowed terms

| term | meaning |
| --- | --- |
| OSV ecosystem | The ecosystem a package belongs to, as the [OSV schema](https://ossf.github.io/osv-schema/) names it. |
| source package, source version | The package a distribution builds its binary packages from, and that package's version, as the distribution's package manager records them. |
| `ID`, `VERSION_ID` | Fields of a distribution's `/etc/os-release` file. |

## Report

A machine agent reports the packages installed on its machine with `POST /machine-packages` on the device API.
The request MUST be authenticated as that machine's [device](../overview.md#device), holding Write on vulnerability reports (see [ACCROL](../private-server/access/roles.md#the-catalogue)).
Canopy MUST take a report as describing the machine its device belongs to (see [FLT](../servers/overview.md#machine-resolution)).
Canopy MUST refuse a report from a device that belongs to no machine.

Canopy MUST hold a report against its machine, and MUST NOT hold packages against an application.

The request body is a JSON object:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `distribution` | string | yes | the distribution's identifier, as `/etc/os-release` gives it in `ID`, such as `ubuntu` |
| `release` | string | yes | the distribution's release, as `/etc/os-release` gives it in `VERSION_ID`, such as `24.04` |
| `packages` | array of package | yes | every package installed on the machine |

A package is a JSON object:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `name` | string | yes | the name of the package's source package |
| `version` | string | yes | the package's source version |

> [!NOTE]
> Vulnerability databases record advisories against source packages, and not against the binary packages built from them.

Canopy answers a report with one of:

| status | meaning |
| --- | --- |
| 204 | the report was accepted |
| 400 | the report was refused as malformed |
| 412 | the device belongs to no machine |

Canopy MUST refuse a report in which a `distribution`, `release`, `name` or `version` is empty or is longer than 256 characters.
Canopy MUST refuse a report in which one of those members contains a character other than an ASCII letter, an ASCII digit, or the punctuation its member allows:

| member | punctuation allowed |
| --- | --- |
| `distribution`, `release` | `.` `-` `_` |
| `name` | `+` `.` `-` `_` |
| `version` | `.` `+` `~` `:` `-` `_` |

Canopy MUST refuse a report carrying more than 20,000 packages.

A report MUST carry the machine's whole package list.
Canopy MUST replace the package list it holds for the machine with the list of an accepted report.
Canopy MUST keep a machine's report until the machine's next report replaces it, however long that is.
A report identical to the report Canopy holds for the machine MUST change nothing.
Two reports are identical when they carry the same distribution, the same release and the same set of packages, in any order.

Canopy MUST audit a report that changes the machine's package list as a routine action, with the machine as the record acted on and the distribution, the release and the package count as its detail (see [AUD](../platform/audit-log.md)).

A machine agent SHOULD report when its machine's package list changes, and SHOULD NOT report on every status push.

## Ecosystems

Canopy MUST place a report in the OSV ecosystem that its distribution and release name.
Canopy MUST name an Ubuntu release's OSV ecosystem with the release's long-term support marking, where the release carries one.
Canopy MUST keep a report whose distribution or release it cannot place in an OSV ecosystem.
Such a report MUST match no advisory (see [VUL](../security/vulnerabilities.md#matching)).

## Presentation

A machine's page MUST present how many packages the machine reported, and when its package list last changed.
A machine's page MUST mark a report Canopy could not place in an OSV ecosystem as not checked.
