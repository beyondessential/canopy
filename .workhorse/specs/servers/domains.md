---
id: DOM
---

# Server group domains

These requirements apply to the DNS zones Canopy manages, the domains a group claims within them, and the permission an application holds to act on DNS names beneath its group's domains.

## Terminology

### Managed zone

A DNS zone Canopy can create and change records in.

### Group domain

A domain within a managed zone that a group controls.

### Claim

The record that a group controls a group domain.

### Uncovered claim

A claim whose domain lies within no configured managed zone.

## Managed zones

A [managed zone](#managed-zone) carries:

| field | meaning |
| --- | --- |
| apex | the zone's apex domain, which names the zone |
| provider identifier | the identifier the zone's DNS provider knows the zone by |
| role | the role Canopy assumes to reach the zone, where it has one |

Canopy holds write access to every managed zone, and can create, change and delete records anywhere within it.

Canopy MUST take its managed zones from the Canopy instance's configuration.
Canopy MUST NOT offer an operator any means of adding, changing or removing a managed zone.
Canopy MUST read the configured zones when it starts, and a change to the configuration takes effect when Canopy next starts.

> [!NOTE]
> A zone Canopy has not been granted write access to is authority Canopy cannot honour, and granting that access is the work of the infrastructure that provisions Canopy.

A managed zone can hold the group domains of several groups, and DNS names Canopy does not manage.
Canopy MUST NOT treat a managed zone as belonging to a group.
Canopy MUST NOT assume that it is the only writer of records in a managed zone.

## Group domains

Canopy MUST allow a group to control any number of [group domains](#group-domain).
A group controls every DNS name at or beneath each of its group domains.

A group domain MUST lie within a managed zone, as the zone's apex or as a domain beneath it.
Canopy MUST refuse a claim to a domain that lies within no managed zone.

Canopy MUST resolve a group domain to exactly one managed zone: the configured zone with the longest apex the domain lies within.

## Exclusivity within Canopy

Canopy MUST refuse a [claim](#claim) to a domain already claimed, to a domain beneath an existing claim, and to a domain above an existing claim, whether the existing claim is the same group's or another group's.
The refusal MUST name the overlapping domain and the group holding it.

Canopy MUST authorise every action on a DNS name against the one group that controls it.

> [!NOTE]
> Exclusivity holds among the groups of one Canopy instance.
> A group domain can also be served by systems outside Canopy, which Canopy does not observe.

## Claiming and releasing

Canopy MUST offer an administrator to claim a domain for a group, and to release a claim.
Canopy MUST offer every operator the reading of a group's domains and of the configured zones.
A claim MUST record the administrator who made it and the time it was made.

Canopy MUST treat case and a trailing dot in a claimed domain as not significant, and MUST hold the domain in lower case without a trailing dot.
Canopy MUST accept an internationalised domain only in its ASCII-compatible form.
Canopy MUST refuse a claim to a domain that is not a syntactically valid domain name of at least two labels.

Releasing a claim MUST end the group's control of the domain and of every DNS name beneath it.
Canopy MUST NOT drop a claim by any means other than its release.

Archiving a group MUST keep its claims, and restoring the group MUST restore its control of them.

## Zone configuration changes

A claim MUST outlive the managed zone that admitted it.
When a managed zone leaves the configuration, or the configuration cannot be read, Canopy MUST keep every claim within that zone.
Canopy MUST keep refusing a claim that overlaps an [uncovered claim](#uncovered-claim).
Canopy MUST keep offering an administrator the release of an uncovered claim.
Canopy MUST NOT publish or renew anything for a DNS name beneath an uncovered claim.

> [!NOTE]
> A claim is an administrator's decision about a group, and a configuration Canopy cannot read is no evidence that the decision was withdrawn.
> Dropping the claim would hand a live group's domains to whichever group asked for them next.

Canopy MUST report uncovered claims as one self-alert against itself, and MUST NOT file them as issues on the groups holding them (see [SELF](../private-server/self-alerts.md#conditions)).
The self-alert MUST cover every uncovered claim of every live group, and MUST name each uncovered domain with the group holding it.
Canopy MUST grade the self-alert by its cause:

| cause | result |
| --- | --- |
| some claims are uncovered while at least one managed zone is configured | warning |
| the configuration names no managed zone while claims stand | failed |
| the configuration cannot be read | failed |

Where the configuration cannot be read, the self-alert MUST carry the parse error where there is one, and MUST say that Canopy is treating itself as having no zones.

A configuration that names no managed zone while no domain is claimed MUST NOT raise the self-alert.
An archived group's uncovered claims MUST NOT raise the self-alert.
The self-alert MUST recover once every live group's claims lie within a configured zone, whether a zone was restored or the claims were released.

## Permission for an application to manage its own DNS names

Canopy MUST NOT let an application act on a DNS name beneath its group's domains unless the application holds the grant the action needs:

| grant | permits the application to |
| --- | --- |
| DNS records | manage its own DNS records |
| TLS certificates | obtain TLS certificates for its own DNS names |

Canopy MUST hold each grant per application, apart from the other.
Canopy MUST withhold both grants until an administrator gives them.

Canopy MUST refuse a request that needs a grant its application does not hold, and the refusal MUST state that the permission is withheld.
Canopy MUST refuse a request from an application whose group controls no domain, and the refusal MUST state the want of a domain, apart from the want of a permission.
Canopy MUST authenticate either request as the application it is made for before refusing it, and MUST NOT leave it unanswered.

Revoking a grant MUST take effect on the application's next request.
Revoking a grant MUST stop the application making further changes, and MUST NOT remove the records and certificates already in place.

> [!NOTE]
> Withdrawing a live application's address records when its permission changes would take the application off the air.

## Application reach

Canopy MUST confine an application to DNS names at or beneath one of its own group's domains.
Canopy MUST refuse a request about a DNS name within another group's domain, and a request about a DNS name within no group's domain.
Canopy MUST refuse the two alike, stating that the application's group does not control the DNS name, and MUST NOT disclose that another group does.

The application a request is about is defined by [DNS](../public-server/dns-names.md#declared-dns-names), the publishing of the addresses a DNS name resolves to by [ADR](../public-server/addresses.md), and the obtaining of a certificate by [CRT](../public-server/certificates.md).

## Presentation

A group's page MUST present the domains the group controls, each with the managed zone it resolves to, and MUST flag each uncovered claim.
The group's page SHOULD NOT present anything about domains for a group with no claims where the Canopy instance has no managed zones.

Canopy's settings MUST list the configured managed zones, each with its apex, its provider identifier, and its role where it has one.
Where the zone configuration cannot be read, the settings MUST report that with the reason, and MUST NOT present Canopy as having no zones.

An application's page MUST present whether the application holds each grant, alongside the other permissions held over the application, and MUST offer an administrator to give and to revoke each grant there.
Where the application's group controls no domain, the operator interface SHOULD present the grant controls disabled, with that reason.
Where the Canopy instance has no managed zones and no group holds a claim, the operator interface SHOULD NOT present the grant controls, unless the application already holds a grant.
