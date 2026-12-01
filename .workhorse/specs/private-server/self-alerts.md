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

Canopy MUST raise each of these conditions:

| condition | grading | names | clears when | subject defined by |
| --- | --- | --- | --- | --- |
| Canopy's own identity for reaching backup storage is broken | escalates | | | |
| an operator-notification delivery has permanently failed | | | an operator resolves it | |
| the recovery escrow could not be written, or was written leaving out values Canopy could not read | | the values missing | the next escrow is written whole | [ESC](../jobs/escrow.md#keeping-the-escrow-whole) |
| a fleet query access token is within fifteen days of its expiry | | | | [MCP](mcp.md#access-tokens) |
| one or more catalogued checks have gone unreported across the whole fleet for thirty days | | each check | no such check remains, each having been decommissioned or reported again | [CHK](../monitoring/checks.md#liveness-and-decommissioning) |
| a history has less than two weeks of future range left to write into | fails below one week | | every history is provisioned ahead again | [HST](../platform/history-storage.md#running-short) |
| one or more closed weeks of the audit log have not been archived | warns after a day, and fails once an unarchived week's earliest entries are ninety days old | the weeks outstanding | every closed week is archived | [AUD](../platform/audit-log.md#self-alerts) |
| an archived week of the audit log reads back missing or changed since it was archived | fails | the week | that week reads back as it was archived | [AUD](../platform/audit-log.md#archive) |
| one or more group domains fall outside the DNS zones Canopy is configured with | fails when Canopy can read no zones at all, and warns when only some claims are uncovered | | every live group's domains sit within a configured zone again | [DOM](../servers/domains.md#zone-configuration-changes) |
| the dependencies of one or more tracked repositories have not been read for a day, because the repository cannot be fetched or a lockfile in it cannot be parsed | warns | each repository, and why | each is read again | [VUL](../security/vulnerabilities.md#repository-reads) |
| the Ansible variable catalogue has not been read for a day, or the copy last published does not read as a catalogue | warns | which of the two | the next good read | [ANSVAR](ansible/variables.md#catalogue-1) |
| a person or a Tamanu has reached its limit on signing in to Tamanu | warns | each person and each Tamanu limited | none is limited | [TSI](tamanu-sign-in.md#signing-in) |

### Kubernetes cluster relay version

Canopy MUST raise a condition when one or more Kubernetes cluster relays are not running the version of the check suite Canopy has named for them (see [K8S](../monitoring/kubernetes.md#kubernetes-cluster-relay-version)).
Each registered Kubernetes cluster MUST be an instance of the check, its detail carrying the version its Kubernetes cluster relay runs and the version named for it.
The condition MUST clear when every Kubernetes cluster relay runs the version named for it.

> [!NOTE]
> A Kubernetes cluster relay whose update did not take grades the conditions it files differently from the rest of the fleet.
> A Kubernetes cluster relay left on an older version means either an update that did not complete or a Kubernetes cluster relay that does not accept the version named, and both need an operator.

### Identity provider documents

Canopy MUST raise a condition when the documents served at the identity provider's issuer cannot be fetched, name a different issuer, or carry a key set that differs from the configured signing keys, and when no configured key can sign (see [IDP](identity-provider.md#signing-keys)).

The condition MUST fail when no configured key can sign, and MUST say why.
The condition MUST fail when relying parties cannot verify the tokens Canopy signs: when the documents cannot be fetched, name a different issuer, or omit the key that signs.
The condition MUST warn when the key set differs in any other way.
The condition MUST warn when a configured key has never been read from the key service.
Canopy MUST raise documents that cannot be fetched only once they have stayed so for a few minutes.

The condition's detail MUST name the keys configured and not served, the keys served and not configured, and, by its reference, each key never read.
The operator interface MUST lead from each of them to the identity provider settings.
The condition MUST clear when the documents served match the configuration again and a key can sign.

> [!NOTE]
> A key set that differs otherwise leaves signing unaffected.
> A key never read can be neither served nor compared, so a mistyped key reference shows as this warning.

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
The self-alert for checks gone unreported MUST name each check by its check source, its namespace and its name, and each MUST lead to that check's own policy, where the check is decommissioned.

> [!NOTE]
> A check's name alone can belong to several catalogue entries.
> Resolving the self-alert does not clear the condition, which holds until each check named has been decommissioned or has reported again.
