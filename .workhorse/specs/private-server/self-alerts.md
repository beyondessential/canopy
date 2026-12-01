---
id: SELF
---

# Self-alerts

These requirements apply to self-alerts: the conditions Canopy raises about its own operation, their notification, and their presentation.

## Terminology

### Self-alert

A Canopy-wide check by which Canopy reports a problem with its own operation.

## Conditions

Canopy MUST hold each self-alert as a Canopy-wide check, with the state, policy, silences and resolution of any check (see [CHK](../monitoring/checks.md#targets)).
Each condition MUST be a check with a stable name under the `canopy` [check source](../monitoring/checks.md#check-source).
Canopy MUST hold at most one state per condition, and a repeated detection MUST update that state.

A condition is active while it holds, and MUST recover when it clears.
A condition that has no automatic recovery MUST stay active until an operator resolves it.

The spec that owns the operation a condition reports on defines when the condition holds, how it is graded, what it names and when it clears.

### Kubernetes cluster relay version

Canopy MUST raise a condition when one or more Kubernetes cluster relays are not running the version of the check suite Canopy has named for them (see [K8S](../monitoring/kubernetes.md#kubernetes-cluster-relay-version)).
Each registered Kubernetes cluster MUST be an instance of the check, its detail carrying the version its Kubernetes cluster relay runs and the version named for it.
The condition MUST clear when every Kubernetes cluster relay runs the version named for it.

> [!NOTE]
> A Kubernetes cluster relay whose update did not take grades the conditions it files differently from the rest of the fleet.
> A Kubernetes cluster relay left on an older version means either an update that did not complete or a Kubernetes cluster relay that does not accept the version named, and both need an operator.

## Notification

Self-alerts notify through incidents: an effective failure MUST open an incident on the Canopy target, which notifies the operator channel under the grace period, escalation and recovery notice of any incident (see [INC](../monitoring/incidents.md#notification)).
Where the notification channel is not configured, Canopy MUST still record and present self-alerts, and the operator interface MUST warn the operator that notification is off.

## Presentation

The operator interface MUST present active self-alerts in a view of their own, apart from fleet issues and incidents.
While any self-alert is active, the operator interface MUST show a persistent notice on every page, leading to that view.
The view MUST present the active self-alerts and recent recoveries.

The operator interface MUST NOT present a self-alert in the fleet issue listings, or as belonging to any machine or application.
The view MUST NOT present a check filed about an application, a machine or a group.

Each self-alert MUST present its effective result, when it became active, a description of the condition, and the action to take about it.

A self-alert that names things an operator has to act on MUST present each of them as a link to it, and not only as text in its message.
