---
id: CHK
---

# Check state

These requirements apply to checks, the check sources that report them, the check state Canopy keeps for each, the policy that grades them, how they are presented, and the operator controls over them.

## Terminology

### Check

A named condition on a target, carrying a result.

### Check source

A named component that reports checks to Canopy, identified by a short string.

### Check namespace

The part of a check's identity, beside its check source and its name, that holds apart checks of one name reported for different kinds of subject.

### Check instance

One occurrence of a check's condition on its target, named by a key.

### Observed result

The result a check source reported for a check.

### Effective result

The result policy makes of a check's observed result.

### Issue

A check state whose effective result is warning or failed.

### Catalogue entry

The fleet-wide record of one check, keyed by its identity, carrying its policy and its documentation.

### Silence

A scoped policy that grades one check, or one check instance, as skipped on one target or group.

## Targets

Every check MUST be held against exactly one target: an [application](../overview.md#application), a [machine](../overview.md#machine), a [Kubernetes cluster](../overview.md#kubernetes-cluster), a [group](../overview.md#group), or Canopy as a whole.

A check about an application's software MUST be held against the application.
A check about the [host](../overview.md#host) an application runs on MUST be held against that host, its machine or its Kubernetes cluster (see [K8S](kubernetes.md#kubernetes-cluster-as-host)).
A check held against an application, a machine or a Kubernetes cluster comes from the check sources reporting on it and from Canopy's own determinations, such as [reachability](#reachability).
A group's checks MUST be conditions Canopy determines about the group, such as its backup maintenance health (see [BKJ](../jobs/backup.md#maintenance-health)).
Checks held against Canopy as a whole MUST be conditions Canopy determines about its own operation (see [SELF](../private-server/self-alerts.md)).

### Filing target

Canopy MUST hold a check against the target it is about and no other.
Canopy MUST hold a reported check against the target its report put it under (see [STA](../public-server/statuses.md)).
Canopy MUST file each of its own checks against one kind of target, and the backup checks against the kinds of target [BKJ](../jobs/backup.md) files them against.
Canopy MUST resolve a check state of one of its own checks that is held against a target of any other kind, and that check state MUST NOT contribute to health, incidents or reachability.

Canopy MUST hold one check state for each machine check, however many applications run on the machine.
The operator interface MUST present and silence a machine's checks on the machine.
The operator interface MUST present a Kubernetes cluster's checks on the Kubernetes cluster.

## Check sources

Several check sources MAY report on one target, each concerned with part of the system.
Canopy MUST treat each check source's reports as independent of every other's, and a report from one check source MUST NOT affect another check source's checks.

These check sources are reserved to Canopy:

| check source | reports |
| --- | --- |
| `canopy` | conditions Canopy determines itself, such as reachability, backup health, key expiry and its own operation |
| `manual` | [manual conditions](#manual-conditions) an administrator raises |
| `kubernetes` | conditions a [Kubernetes cluster relay](kubernetes.md#kubernetes-cluster-relay) determines about the substrate of its Kubernetes cluster (see [K8S](kubernetes.md#checks-determined-about-the-substrate)) |

The device API MUST refuse a report that names a reserved check source, matching the name without regard to case.

A check source other than a reserved one is filled by reports pushed over the device API (see [STA](../public-server/statuses.md)).
A Kubernetes cluster relay files checks under the `kubernetes` and `alertd` check sources as [K8S](kubernetes.md#check-source-subjects) defines.
Canopy MUST give a check source a Kubernetes cluster relay files under the same check state, policy and controls as any other check source.

### Check source policy

Canopy MUST hold two modes for each check source other than a reserved one, each applying to the check source across the fleet: a reachability mode and an ingest mode.
Canopy MUST offer an administrator to set each mode, on a page of check sources reached from the check catalogue.
The operator interface MUST ask for confirmation before a change to either mode takes effect, stating the consequence of the mode chosen.
Abandoning the confirmation MUST leave the policy unchanged.

A check source's reachability mode governs how its silence bears on the [reachability](#reachability) of the targets it reports on:

| reachability mode | effect |
| --- | --- |
| `on` | a stale check source raises a warning, and counts towards its target being unreachable |
| `quiet` | a stale check source raises no warning, and counts towards its target being unreachable |
| `off` | the check source is left out of reachability |

A check source's ingest mode governs whether the device API accepts its reports (see [STA](../public-server/statuses.md#push)):

| ingest mode | effect |
| --- | --- |
| `allow` | the device API accepts the reports, and Canopy ingests them |
| `ignore` | the device API accepts the reports, and Canopy discards their data before ingesting it |
| `deny` | the device API refuses the reports |

Canopy MUST treat a check source with no mode set as `on` and `allow`.
Canopy MUST leave a check source whose ingest mode is `ignore` or `deny` out of reachability, whatever its reachability mode.

## Names

A check's name MUST name the condition checked, as a category configured once across the fleet.
A check's name MUST NOT carry anything that varies between occurrences of one condition, such as a backup configuration, a restore intent or a certificate.
Such a parameter MUST be carried in the check's detail, where [policy rules](#policy) read it.

> [!NOTE]
> A name that carries a parameter makes as many catalogue entries as there are occurrences, each graded and silenced on its own.
> Carried in the detail, the parameter lets a rule grade or silence one occurrence differently from the rest under one catalogue entry.

A check MUST be identified by its check source, its check namespace and its name.
A check's check namespace MUST take one of three forms:

| check namespace | of |
| --- | --- |
| an application type | a check reported for an application, which belongs to the reporting application's type |
| machine | a check reported for a machine |
| flat | a check of a reserved check source |

Canopy MUST derive a check's check namespace from its check source and the target it was filed against, and MUST NOT take it from a report.
A check's name MUST play no part in its check namespace.
A check reported for an application MUST belong to that application's type, even where its machine reports a check of the same name.
The names Canopy treats as a machine's in a [unified push](../public-server/statuses.md#unified-push) bear only on the target a check is filed against (see [STA](../public-server/statuses.md#unified-pushes)).

Canopy MUST present a check whose check namespace is an application type as `<type>:<check>`, and every other check by its name alone.
Canopy MUST hold the check namespace apart from the name, and MUST NOT join the two in the name it stores.
An address for a check MUST carry the check namespace as a part of its own.
Wherever Canopy accepts a check's presented name as input, it MUST also accept `<type>.<check>`.

Where an address names only a check source and a check name, Canopy MUST resolve it to the one check it can mean.
Where several checks share that check source and name, Canopy MUST refuse the address, naming the checks it could mean, and MUST NOT pick one of them.

### Checks with instances

Where a target has several instances of one condition, Canopy MUST hold one check state for the check, with a check instance for each.
Check instances come from a check source sending them (see [STA](../public-server/statuses.md#instances)) or from Canopy's own determinations, and Canopy MUST handle both alike.

Each check instance MUST have a key that is unique within its check on its target.
The same check instance MUST have the same key from one report or determination to the next.
A check source MAY choose the keys of the check instances it sends.
Canopy MUST key the check instances it determines by the thing that tells them apart, such as a backup type, a replica, a node pool or a Kubernetes cluster.
A check instance MAY carry a label.
Canopy MUST name a check instance to an operator by its label, or by its key where it has none.

Canopy MUST grade each check instance through the check's whole policy, its catalogue entry and every scoped transform, as it grades a check without instances.
Canopy MUST grade a check without instances as though it were its own single check instance.
A rule evaluated for a check instance MUST read the check instance's result as `check.result`, the check instance's fields and the fields the check shares across its check instances as `check.<field>`, and the report and tags it reads for the check.
Where the check instance and the check both carry a field, the rule MUST read the check instance's.
A rule condition naming a field a check instance does not carry MUST NOT match for that check instance.
A rule MUST NOT read a check instance's key.

Wherever the operator interface presents the fields a rule can read for a check with check instances, it MUST present them as a rule reads one check instance, with the check instance's fields merged over the check's shared ones.

A check's effective result MUST be the most urgent effective result among its check instances that are not skipped.
A check whose check instances are all skipped MUST be skipped.
A check instance's result MUST be one of passed, warning, failed and skipped.
Broken MUST be a result of the whole check and never of one check instance.
A rule grading a check instance as broken MUST grade it as warning.
Canopy MUST present a broken check's every check instance as broken, and the check MUST retain its last definite result as [Stability](#stability) defines.
A broken check MUST keep the check instances it held when it broke, and MUST NOT recover any of them.

A check state MUST keep every check instance it was last given, each with its own result.
Canopy MUST write the check's message from its graded check instances, naming the degraded ones, and MUST NOT count in it a check instance a silence or a rule has graded away.

Canopy MUST take a check's check instances as its complete set.
A check instance absent from a report MUST recover, and a report carrying an empty set MUST recover every check instance the check held.
A check MUST recover when none of its check instances is left degraded.

## Results

A check's result MUST be one of these, listed in decreasing order of urgency:

| result | meaning |
| --- | --- |
| failed | the condition is failing |
| warning | the condition is degraded but not failing |
| broken | the check could not run, and the condition is unconfirmed either way |
| passed | the condition holds |
| skipped | the check deliberately did not run |

Every check has an [observed result](#observed-result) and an [effective result](#effective-result).
Canopy MUST record the observed result as reported.
Canopy MUST derive issues, incidents and health from the effective result.

## Policy

Policy maps each check's observed result to its effective result, and is expressed in results.
Canopy MUST tell a check source the treatment of each check it reports, a projection of the check's ceiling and silences that leaves out its rules (see [STA](../public-server/statuses.md#response)).

Canopy MUST hold fleet-wide policy in a catalogue entry for each check, keyed by the check's identity.
A catalogue entry carries:

| member | meaning |
| --- | --- |
| ceiling | the result the observed result is capped at, on the order of urgency |
| rules | optional conditional transforms, each naming a result |
| escalates | whether an effective failure of the check notifies at once, bypassing the incident's [grace period](incidents.md#grace-period) (see [INC](incidents.md#notification)) |

A ceiling MUST be one of failed, warning, passed and skipped.
A ceiling of failed leaves the observed result unchanged, warning grades a failure as a warning, and passed records the check without its alerting.
Canopy MUST tell a check source not to run a check whose ceiling is skipped.

A rule MUST be evaluated against the check's own detail, the detail the report carries for the target, and the target's effective tags.
Where a rule matches, the first matching rule's result MUST be the effective result, whether more or less urgent than the observed result, in place of the capped result.
Where no rule matches, the effective result MUST be the observed result capped at the ceiling.
An escalates flag MUST take effect only where the ceiling is failed.

When a check is first reported, Canopy MUST register a catalogue entry for it with a ceiling of warning, pending review.
Canopy MUST audit each registration, with the actor that first reported the check (see [AUD](../platform/audit-log.md)).
The operator interface MUST surface the checks pending review.
While a check is pending review, Canopy MUST cap its effective result at warning, whatever its ceiling and rules yield.
Canopy MUST offer an administrator to edit a catalogue entry's ceiling, rules and escalates flag.
An administrator's save of a check's policy MUST end its review, even where the save changes nothing.
Canopy's own checks MUST register already reviewed, with the policy their condition warrants.

A change to a check's policy, a review included, MUST take effect on every target at once.
Canopy MUST re-grade each of the check's check states from the observed result of its most recent report, without waiting for the next report.
The re-graded result MUST be the check state's effective result wherever it is read, incidents included (see [INC](incidents.md#membership)).

### Scoped policy

A transform MAY be scoped to one application, machine, Kubernetes cluster or group, or to Canopy as a whole.
Canopy MUST apply transforms in order, the catalogue entry, then the group's transform, then the target's own, each acting on the effective result the one before it produced.

The operator interface MUST offer the [silence](#silence) as a scoped transform.
Canopy MUST offer an administrator to set and to clear a silence.
A silence MUST record who set it and when.
A silenced check MUST keep recording its observed results, and its effective result MUST be skipped.

A [maintenance window](maintenance.md#maintenance-window) MUST NOT change any check's effective result (see [MNT](maintenance.md#suspension)).

#### Silence scopes

Canopy MUST offer a silence of a check at the check's own target and at that target's group, and at no other scope.
Canopy MUST apply a silence alike at every point it is read: the checks a target presents as skipped, the checks the reporting check source is told not to run, and the issues an incident counts.

> [!NOTE]
> Quieting a check across the whole fleet is a ceiling of skipped on its catalogue entry, not a silence.

A silence MUST name the check namespace of the check it silences.
Where a silence's target is of one application type, Canopy MUST take the check namespace from the target.
A silence on a group MUST state the check namespace it applies to.

#### Silencing one instance

Canopy MUST offer a silence of one check instance, named by its key, which grades that check instance as skipped and leaves the check's other check instances graded as before.
An instance silence MUST be set, recorded and scoped as any silence is.
A group's instance silence MUST apply to the check instance with that key on every target in the group that reports the check.
Within one scope, Canopy MUST apply a transform naming a check instance after the transform covering the whole check.
A target's checks as presented and an incident's count MUST agree on an instance silence as on any silence.
Canopy MUST tell the reporting check source the check's policy, and MUST NOT tell it each check instance's (see [STA](../public-server/statuses.md#response)).

The operator interface MUST offer an instance silence wherever a target's check is presented with its check instances: among the target's checks, and on the check's issue wherever that is presented, an incident included.
Where a target's check is presented, the operator interface MUST list its degraded check instances and its silenced ones, each by its label and result, with a silence control of its own.
It SHOULD count the check's passing check instances, and those skipped other than by a silence, without listing them.
The fleet-wide page of a check MUST present the check across every target and offer its catalogue entry's policy.

Wherever a target's silences are listed, the operator interface MUST mark an instance silence whose key the check does not currently report.
Canopy MUST NOT remove an instance silence other than at an administrator's request.

## Documentation

Canopy MUST offer an administrator to author and edit one markdown document for each catalogue entry, and to clear it.
The editor SHOULD seed new documentation with a template of three sections: the condition the check observes, the meaning of each result, and hints for solving a failure.
Canopy MUST NOT attach meaning to the structure of the document.
Editing a check's documentation MUST NOT end its review.

Canopy MUST present a check's documentation alongside the check wherever its check state is presented, and MUST offer it through the [fleet query interface](../private-server/mcp.md#incidents-and-issues).
Canopy's own checks MUST ship with their documentation.

## State

For each target, check source and check, Canopy MUST keep exactly one check state, holding:

| member | meaning |
| --- | --- |
| observed result | as defined under [Results](#results) |
| effective result | as defined under [Results](#results) |
| detail | the detail the check source attached to the check's most recent report |
| check instances | as defined under [Checks with instances](#checks-with-instances) |
| first reported | when the check was first reported |
| last reported | when the check was most recently reported |
| degraded since | while the check state is degraded, when the current degradation began |

Canopy MUST keep the check state of a passing check as it keeps any other.
Degraded since MUST be the start of the current unbroken run of degradation.
A recovery MUST end the run, and a later degradation MUST start a new one.
An [issue](#issue) is eligible to contribute to incidents (see [INC](incidents.md)).

### Stability

Canopy MUST keep a bounded stability record beside each check state, updated as reports arrive.
The stability record MUST be derived from observed results, and MUST NOT be affected by policy.
An observation MUST count as degraded where its observed result is warning, failed or broken, and as healthy where it is passed.
Canopy MUST NOT record a skipped observation.

The stability record holds:

| member | meaning |
| --- | --- |
| observations | how many observations the check state has received, and how many of them were degraded |
| transitions | the most recent transitions between healthy and degraded, each with its time, held as a bounded ring |
| hour-of-week profile | how often the check is observed degraded in each hour of the week, weighted towards recent weeks |

From the transitions, Canopy MUST derive and present how often the check state has flapped recently, and how long its degraded runs and healthy gaps typically last.
Canopy MUST present the stability record on the check's detail page, and MUST offer it through the [fleet query interface](../private-server/mcp.md#incidents-and-issues).
Canopy MUST NOT keep a history of observations beyond the stability record.

An effective result of broken MUST neither confirm nor clear the check state's previous definite result.
While broken, a check state MUST retain the contribution and the degraded since of its last definite effective result, and the brokenness MUST additionally count as a warning.
A policy rule MAY grade a broken result as failed or as passed.
A definite effective result, passed, warning or failed, MUST end the broken condition and replace the retained contribution.

## Reporting semantics

A check source's report for a target MUST carry that check source's complete current set of checks for the target.
Canopy MUST record as recovered a check the check source reported before and leaves out of its current report.
An application left out of a machine's report is not a recovered check, and becomes unreachable as [FLT](../servers/overview.md#application-creation) defines.

## Reachability

A target MUST be reachable while something is currently reporting about it, and unreachable while nothing is.
Canopy MUST compute the reachability of machines, Kubernetes clusters and applications the same way at each.
A machine is reported on by its [machine agent](../overview.md#machine-agent), a Kubernetes cluster by its Kubernetes cluster relay, an application on a machine by that machine, and an application on a Kubernetes cluster by that Kubernetes cluster's Kubernetes cluster relay.

For each target, Canopy MUST track the check sources expected to report on it, and when each last reported.
An expected check source MUST be one that has reported on the target, is not `canopy` or `manual`, is not in reachability mode `off`, is ingested (see [Check source policy](#check-source-policy)), and has a catalogued check that is not decommissioned.

Canopy MUST keep one `reachability` check for each target, under the `canopy` check source, graded against the target's down threshold:

| result | when |
| --- | --- |
| passed | at least one expected check source is fresh, and no stale one is in mode `on` |
| warning | at least one expected check source is fresh, and a stale one is in mode `on` |
| failed | every expected check source is stale |

A check source in mode `quiet` and one in mode `on` MUST count alike towards failed.
The warning's detail MUST name each stale check source.
Where a target has no expected check source, Canopy MUST grade its reachability check passed where anything has reported about the target within its down threshold, and failed otherwise.
An application or a Kubernetes cluster nothing has ever reported about MUST be graded failed.
A machine nothing has ever reported about is awaiting check-in instead (see [FLT](../servers/overview.md#machine-creation)), and Canopy MUST NOT grade its reachability check, and MUST close any failure of it already open.
Canopy MUST carry the staleness of a target's check sources in its one reachability check, and MUST NOT keep a check of staleness for each check source.

Canopy MUST NOT derive one target's reachability from another's.

> [!NOTE]
> A machine that goes quiet stops reporting about the applications on it by the same act, so each of them becomes unreachable on its own account, and recovers the same way.
> A Kubernetes cluster relay that stops answering makes its Kubernetes cluster and every application on it unreachable in the same way.
> An application whose machine reports normally but no longer mentions it becomes unreachable under the same rule.

An unreachable target's checks MUST keep their last observed results.
Canopy MUST present an unreachable target as unreachable, and each of its checks as last reported when its check source went quiet (see [Presentation](#presentation)).

Canopy MUST present every target's reachability check as it currently stands, whether or not a check source has ever gone quiet.
A target with nothing stale MUST present its reachability check as passed, and a target whose reachability is silenced MUST present it as skipped.
A target's checks as they stood at a past time MUST carry reachability only where it was recorded at that time.

A target's reachability MUST be one of reachable, unreachable and never reported, with no degree between them.
Canopy MUST measure how long a target has been quiet against the target's own down threshold, and not against a fixed one.
Canopy MUST present a target as unreachable only while its reachability check is failed.
A warning is a target still reachable with one of its check sources quiet.
Every surface presenting reachability MUST present these three states, graded on the target's own down threshold.
A target that has ever reported MUST present as unreachable however long ago it last reported.
A target MUST present as never reported only where nothing has ever reported about it.

## Liveness and decommissioning

For each catalogue entry, Canopy MUST track when its check was most recently reported on any target.

Canopy MUST surface to operators, as a candidate for decommissioning, a catalogued check not reported anywhere for seven days.
Canopy MUST raise a [self-alert](../private-server/self-alerts.md) as a warning while any catalogued check has gone unreported anywhere for thirty days.
Canopy MUST leave out of both a check whose check namespace names an application type absent from the live fleet.
Canopy MUST NOT leave out a check of the machine or the flat check namespace on that ground.

> [!NOTE]
> Both signals are about a check source falling silent.
> No report is possible of a check whose application type has left the fleet, whatever an operator does.

The self-alert for checks gone unreported MUST name each such check by its check source, its check namespace and its name, and each MUST lead to that check's own policy, where the check is decommissioned.
That self-alert MUST clear once no such check remains, each having been decommissioned or reported again.

> [!NOTE]
> A check's name alone can belong to several catalogue entries.
> Resolving the self-alert does not clear the condition.

Canopy MUST NOT decommission a check other than at an administrator's request.
Decommissioning MUST retire the check across the fleet.
Canopy MUST resolve the decommissioned check's check state on every target, recording decommissioning as the reason.
A decommissioned check MUST NOT contribute to health, incidents or reachability.
Canopy MUST treat a decommissioned check that is reported again as newly registered, pending review at a ceiling of warning.

## Health rollup

Canopy MUST derive a target's health from the checks currently contributing across all its check sources.
A target MUST be unhealthy where any effective result is failed, otherwise degraded where any is warning or broken, and otherwise healthy.
Passed and skipped checks, and check states that are resolved, snoozed or decommissioned, MUST NOT count against a target.
A check state whose check source has gone quiet MUST count as its last effective result until the check source reports again.

Canopy MUST grade a check against the target it is filed against and no other.
A machine's checks MUST NOT affect the health of the applications on it.

## Presentation

Wherever a target's checks are presented, as they stand now or as they stood at a past time, the operator interface MUST present all its check sources' checks together, each by its effective result, rolled into the target's health by the rules of [Health rollup](#health-rollup).
A target MUST present its own checks and no other target's.
The operator interface MUST link an application's machine from the application, and present the machine's checks there.

A target MUST present each of its checks once, as it currently stands.
A check MUST count as current where its check source included it in that check source's latest report about the target, or, for a check of a reserved check source, while its check state is unresolved.
The operator interface MUST NOT present a resolved check state, a check state held against a kind of target its check is not filed against, or a check its check source has stopped reporting.

A check whose check source has not reported about the target within the target's down threshold MUST be presented at its last result, muted, and marked with how long ago it was last reported.
The operator interface MUST NOT mute the checks of the `canopy` and `manual` check sources this way.
Canopy MUST judge a check source quiet on the clock and the threshold [reachability](#reachability) uses.

Checks SHOULD be ordered by effective result, most urgent first, and alphabetically by presented name within each result.

The operator interface MUST present the detail a check source attached to a check with the check, attributed to its check source.
The operator interface MUST NOT present one check source's checks in isolation, and MUST NOT present a check source's report other than as check state.

### One subject per mark

A status mark MUST say one thing about one subject, and the element carrying it MUST show which subject that is.

An application's mark MUST carry that application's state alone: healthy, warning where a check is failing but the application is serving overall, failing, or never reported.
A machine's mark MUST carry the machine's own state: fine, degraded where its own checks are failing or warning, unreachable, or never reported.

Where the applications on a machine are not listed beside it, as on a group's status card, the machine's mark MUST enclose the marks of the applications on it.
A machine carrying one application MUST still be drawn as an enclosure.
An enclosure SHOULD be an outline over a pale wash, so the marks inside it stay the most prominent.
Where the applications are listed beneath the machine, as in a group's tree of its machines (see [FLT](../servers/overview.md#navigation)), the machine's mark MUST stand alone.
That mark SHOULD be a solid dot filled in the machine's colour, its edge a shade darker, the size of an enclosure holding one mark.
A fine machine SHOULD be green there.

A machine that has never reported SHOULD be drawn empty, filled with the surface it sits on and edged with a dotted line, in either form.
It MUST NOT be drawn faded, which marks a target a maintenance window reaches.

A mark MUST NOT carry a second encoding for a second subject.
An application's mark MUST NOT carry its machine's reachability, which the machine's mark carries.

Severity MUST read from colour, and subject from shape or position.
A colour MUST mean the same wherever it appears.
A degraded machine MUST be distinguishable from a degraded application.

Wherever a group's environments are drawn, the operator interface MUST mark an incident on the [environment](../overview.md#environment) it is on (see [INC](incidents.md#targets)).
A group's own mark MUST stand for whichever of its environments is in trouble.
Where several of its environments have an incident at once, the group's mark MUST take the state of the most serious of them.

The operator interface MUST mark a maintenance window where the [grain](maintenance.md#grain) it is declared over is drawn: an application's window on the application's mark, and a machine's on the machine's mark in either form.
Where a maintenance window reaches a target it was not declared over, the operator interface MUST mute that target without giving it the window's mark.
A maintenance window's mark MUST be distinguishable from the mark of an unmonitored target.

The status legend SHOULD accompany the fleet's status page and a Kubernetes cluster's page.

## Operator controls

### Reachability silence

A machine's and an application's own settings MUST each carry a silence of the target's reachability check, presented beside its monitoring switch.
That control MUST be the silence of the reachability check an administrator sets from the check itself, and each MUST reflect a change made through the other.
The operator interface MUST offer the silence of a machine's reachability wherever that machine's state is read, including from the applications on it.

> [!NOTE]
> With monitoring off, no check on the target alerts.
> With the reachability check silenced, every other check alerts as normal, and only the target going away is quiet.

### Snoozes

Canopy MUST offer an administrator to snooze one check state until a chosen time, and to lift a snooze.
A snoozed check state MUST NOT contribute until that time, after which it MUST contribute again if still degraded.

### Resolution

Canopy MUST offer an administrator to resolve one check state, recording the administrator and a reason, and to undo a resolution.
A resolved check state that degrades again MUST reopen.
Canopy MUST clear the resolution of a reopened check state, and the check state MUST contribute anew.

### Notes

Canopy MUST hold notes on an issue as [INC](incidents.md#notes) defines.

## Manual conditions

Canopy MUST offer an administrator to raise a condition against an application, under the `manual` check source, with a check name, a result, a message, an optional headline, and whether it escalates.
Canopy MUST refuse a manual condition whose check name is blank, or whose headline holds a line break.
A manual condition's result MUST default to failed.
Canopy MUST register a manual condition's catalogue entry already reviewed, at a ceiling of failed.
Whether it escalates MUST seed its catalogue entry the first time its check name is raised, and MUST NOT change the catalogue entry after.
A manual condition MUST behave as a reported check whose check source is the administrator.
A manual condition MUST stay active until an administrator resolves it or raises it again as recovered.

## Monitoring gate

Canopy MUST hold a monitoring switch on each machine and each application.
Canopy MUST record and present the checks held against an unmonitored machine or application, and those checks MUST NOT contribute to incidents.
Canopy MUST make its own determinations for an unmonitored target as for a monitored one.
Checks held against a group, a Kubernetes cluster or Canopy as a whole MUST NOT be subject to any monitoring switch.
A machine's monitoring switch MUST govern the checks held against the machine, and MUST NOT govern the applications on it.

Every surface presenting an unmonitored target's health or reachability as they currently stand MUST mark the target as unmonitored.
Its health MUST be presented muted, with a silenced indicator stating that alerting is off for it.
Its indicator SHOULD be struck through with a diagonal cut, so the distinction survives at the smallest size it is drawn.
The status legend SHOULD name the mark.
