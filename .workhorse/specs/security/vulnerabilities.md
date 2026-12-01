---
id: VUL
---

# Vulnerabilities

These requirements apply to the published vulnerabilities Canopy tracks in the dependencies of the repositories it tracks and in the packages installed on its production machines, and to how Canopy presents them.

## Terminology

### Vulnerability source

The origin of a set of package versions Canopy matches against advisories: one tracked repository, or the packages installed on machines.

### Item

One advisory within one vulnerability source, which operators triage (see [VTR](vulnerability-triage.md)).

## Borrowed terms

| term | meaning |
| --- | --- |
| advisory, identifier, alias, affected range, event, ecosystem | As defined by the [OSV schema](https://ossf.github.io/osv-schema/). |
| runtime, build, development, test, design, other | The lifecycle scopes of a dependency, as defined by [SPDX](https://spdx.github.io/spdx-spec/). |
| CVSS score | A score under the Common Vulnerability Scoring System, as an advisory carries it. |

## Sources

Every item MUST belong to exactly one vulnerability source.
A vulnerability source is either a repository or the packages installed on machines.
An item of a repository is a repository item, and an item of the Linux vulnerability source is a Linux item.

The repositories Canopy tracks are Tamanu, Canopy, bestool, seedling, infra, Tupaia, bliti and pollen.
Canopy MUST read a repository's dependencies from the npm, Yarn, Cargo and uv lockfiles on the repository's default branch.
Canopy MUST read every such lockfile a repository carries.
Canopy MUST treat a Yarn classic lockfile as a lockfile that cannot be parsed.
Canopy MUST NOT read a branch other than the default branch, whichever branch is released or deployed.

When a repository stops being tracked, Canopy MUST keep the items scanned from it and the triage decisions taken on them.
Canopy MUST leave those items out of the item list and out of the list's counts.
Canopy MUST discard the packages and the reads it held for that repository.

The Linux and Windows vulnerability sources are the packages installed on machines, as each machine reports them (see [PKG](../public-server/packages.md)).
A machine that has not reported its packages has no Linux or Windows exposure.
An application on a Kubernetes cluster has no machine, and has no Linux exposure (see [K8S](../monitoring/kubernetes.md)).

Canopy MUST count a machine's packages for Linux or Windows only while the machine is live and at the production rank (see [GRP](../servers/groups.md#environments)).
A machine at another rank, a pending machine and an archived machine expose nothing.
Ranking, archiving or moving a machine MUST change the exposure without waiting for a scan.

## Dependency paths

For each package in a repository, Canopy MUST hold how the repository's default branch reaches it:

- the workspace packages that reach it;
- whether each of those workspace packages depends on it directly;
- the scopes of the paths by which each of those workspace packages reaches it, and for each scope the shortest chain of packages along such a path.

The workspace packages of a repository are its npm and Yarn workspaces, its Cargo workspace members and its uv workspace members.
A repository that is one package has that one workspace package.

A path's scope names when the package is used, and is one of runtime, build, development, test, design and other.
A path is also either optional or not, and the package of an optional path may not be installed.
Canopy MUST give a path only a scope that the path's ecosystem distinguishes:

| lockfile | scopes distinguished |
| --- | --- |
| npm and Yarn | runtime, development, and optional |
| Cargo | runtime, build, and development |
| uv | runtime, development from dependency groups, and optional from extras |

A package reached through paths of different scopes MUST carry each of those scopes.
Canopy MUST count a package reached through development or build paths as it counts any other package.

> [!NOTE]
> A flaw in a build tool can corrupt the artefact it builds, so the scope is a fact to weigh in triage and not a reason to leave a package out.

## Repository reads

Canopy MUST read a repository's lockfiles again whenever the repository's default branch moves.
Canopy MUST offer an administrator a request to read a repository again, and MUST audit that request (see [AUD](../platform/audit-log.md)).
Canopy MUST read a repository so requested on its next pass, whether or not its default branch has moved, and including where its last read failed.
Canopy MUST keep the packages it holds for a repository in place until the read that replaces them lands.
Canopy MUST refuse a request to read the Linux vulnerability source again.

## Matching

Canopy MUST ask OSV which advisories affect each package version it holds, and MUST keep each matching advisory's record.
Canopy MUST ask once for each distinct package version, however many repositories or machines carry it.
Canopy MUST ask again on a regular schedule.
Canopy MUST ask again promptly when a repository's default branch moves, and when a machine reports a changed package list.
Canopy MUST fetch an advisory's record again when OSV reports that the advisory has been revised, and MUST NOT fetch it again otherwise.

Canopy MUST keep a match only where the advisory's own affected ranges and listed versions do not rule the package version out.
A package version below the start of an affected range, or at or above its end, is ruled out of that range.
Canopy MUST read a version number of fewer than three parts, such as `0.65`, as though its missing parts were zero.
Where the advisory's record gives nothing to check a match against, Canopy MUST keep OSV's match.
A record gives nothing to check against where its range is of git commits, where an event is not a version, where no entry names the package, or where the package version is one the range does not order.

Canopy MUST NOT withhold a match on an advisory record older than the answer from OSV that reported the match.
Canopy MUST NOT rule a match out on the text of an advisory.

## Items

An item is identified by its advisory's identifier and its vulnerability source.
The same advisory in two vulnerability sources is two items.
An item MUST carry its advisory's aliases, such as a CVE identifier.
An item MUST carry each package its advisory affects that its vulnerability source holds.

An item's severity is the qualitative rating its advisory carries: the rating of the advisory's CVSS score where it has one, and otherwise the rating the advisory's database gives.
The ratings are critical, high, medium and low.
An item whose advisory has neither is unrated, and unrated MUST rank below low.

Where the advisory names a version that fixes the flaw, an item MUST carry a minimum fix version for each affected package version: the lowest fixing version above that package version.

## Exposure and closing

A repository item counts while the repository's default branch carries an affected package version.
A Linux item counts while a live production machine has an affected package version installed, and exposes each such machine.
An item that does not count is closed.

Canopy MUST close an item without a triage decision or any other act of an operator.
A closed item MUST keep its triage status, its triage decisions and its history.
When an item comes to count again, the item MUST stop being closed, and its triage decision MUST stand unless it lapses (see [VTR](vulnerability-triage.md#decision-lapse)).

Canopy MUST treat as a failed read a repository it cannot fetch, a repository with a lockfile it cannot parse, and a repository with no lockfile it can read.
A failed read MUST leave the repository's items as they were, and MUST NOT close them.
Canopy MUST raise a [self-alert](../private-server/self-alerts.md) as a warning while any repository has not been read for one day, naming each such repository and the reason.
That self-alert MUST clear once each repository it names has been read again.

> [!NOTE]
> A repository with no lockfile Canopy can read looks the same from outside as a repository with no dependencies.
> Taken as an empty read, it would record the commit as read, so that nothing reads it again, and would keep the repository fresh, so that no self-alert names it.

## Presentation

Canopy MUST NOT file a check for an item (see [CHK](../monitoring/checks.md)).

The operator interface SHOULD present vulnerabilities as a top-level section, with the item list and the sources page beneath it in the sidebar.
The section's sidebar entry MUST carry the number of items that need triage, leaving out closed items.

The item list SHOULD hold one row per item.
A row MUST show the item's severity, its summary and identifier, its affected packages with the vulnerability source and their scopes, and its triage status (see [VTR](vulnerability-triage.md#decisions)).
A Linux item's row MUST also show how many machines the item exposes.
A closed item's row MUST mark the item closed.
The row of an item that needs triage and has a suggestion MUST show the suggested outcome.

Every column SHOULD sort, ascending and descending.
Where no sort is chosen, the item list SHOULD be ordered by severity and then by how recently the advisory was published.

By default the item list MUST show the items that need triage, and MUST leave out closed items.
The item list MUST offer filters by vulnerability source, by triage status, by scope, by severity and by whether the item has a suggestion, and a switch that includes closed items.
Filtering by scope MUST give the items reached through a path of that scope, and optional MUST be one of the filter's choices.
Each filter's choices SHOULD show how many items they would give with the other filters, the switch and the search applied.
The filter bar SHOULD show how many items are in the result as it stands, with every filter and the search applied.

The item list MUST offer a search that matches partially and tolerates small typos, across an advisory's identifier and aliases, its summary, the names of its affected packages, the workspace packages that reach them, and the name of the vulnerability source.
The search MUST also match the advisory's full details by whole words and by the beginnings of words.
A match in the full details MUST count for less than a match in any of the other fields.
While a search is entered, rows SHOULD be ordered by how well they match, until a column is chosen to sort by.

An item's page MUST show the advisory's summary, details and affected ranges, with the versions that fix the flaw.
A repository item's page MUST list the affected packages on the default branch, and the commit of the default branch they were read at.
For each of those packages the page MUST show its version, its minimum fix version, and the workspace packages that reach it, each with the scope and shortest chain of each path and whether it depends on the package directly.
A Linux item's page MUST list the exposed machines, each with its group, the installed version of the package and that version's minimum fix version.
An item's page MUST present the item's triage history and the decision panel (see [VTR](vulnerability-triage.md#presentation)).

### The sources page

The sources page MUST list every vulnerability source.
A repository's row MUST show the GitHub repository it is read from, when it was last read, the commit it was read at, how many package versions it carries, and the reason its last read failed where it did.
The Linux row MUST show how many package versions the production fleet carries, and across how many machines.
The sources page MUST mark a repository as due while a requested read of it has not landed, and while Canopy has not yet read it.
A repository's row MUST offer an administrator the request to read the repository again.
