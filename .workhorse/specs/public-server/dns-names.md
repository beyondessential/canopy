---
id: DNS
---

# Application DNS names

These requirements apply to the DNS names applications act on through the device API, common to [address registration](addresses.md) and [certificate requests](certificates.md): the declaration of a DNS name for an application, the resolution and authorisation of a request about one, the recording and denial of requests that resolve to no application, an application's entitlements, pausing, and their presentation.

## Terminology

### Kind

Addresses or certificates: the feature a request, a declaration, an undeclared request or a denial is about.

### Declaration

The record that an application holds a DNS name for one kind.

### Holder

The application that holds a DNS name, for one kind or both.

### Undeclared request

The record of a machine's request about a DNS name, of one kind, that resolved to no application.

### Denial

An administrator's decision that a machine is not to be served a DNS name for one kind.

### Pause

The state of an application on whose behalf Canopy makes no new change to addresses or certificates.

## Credentials

Canopy MUST NOT give an application write access to a [managed zone](../servers/domains.md#managed-zone), or the use of Canopy's certificate authority account.

> [!NOTE]
> An application holding zone credentials can change any record in the zone, and a fleet whose applications all held them would leave the zone to its least-defended member.

## Declared DNS names

Canopy MUST hold each [declaration](#declaration) for one [kind](#kind), apart from any declaration of the other kind.
Canopy MUST resolve an address registration against the declarations for addresses, and a certificate request against the declarations for certificates.

A DNS name MUST have at most one [holder](#holder) across the fleet, whichever kinds it is declared for.
An application MAY hold a DNS name for addresses, for certificates, or for both.

Canopy MUST offer an administrator to declare a DNS name for an application, for a kind, and to release that declaration.
Canopy MUST refuse an administrator's declaration of a DNS name that another application holds, for either kind, and the refusal MUST name the holder.
Canopy MUST accept a declaration of a DNS name that lies within no [group domain](../servers/domains.md#group-domain) of the application's group.
Such a declaration routes requests as any other does, and a request about it is refused as [Identity and authorisation](#identity-and-authorisation) describes until the group controls a domain covering it.

An application MAY hold any number of DNS names.
Releasing a declaration MUST end the application's hold on the DNS name for that kind, and MUST NOT remove a record published or withdraw a certificate issued for it.
Releasing the last kind a DNS name is held for MUST free it to be declared for another application.
The certificates of a released DNS name are renewed as [CRT](certificates.md#renewal) defines, and alerted on as [CRT](certificates.md#issuance-failures) defines.

## Identity and authorisation

Canopy MUST authenticate a request about a DNS name as a [device](../private-server/device-trust.md#device) holding Write on DNS names (see [ACCROL](../private-server/access/roles.md#the-catalogue)), as [DTR](../private-server/device-trust.md#authentication) defines.
Canopy MUST resolve the application a request concerns from the DNS name it asks about and from the application type it names, and MUST NOT resolve it from the calling device.

Canopy MUST check a request in this order, and MUST refuse it at the first check it fails:

1. The calling device belongs to a live machine.
2. The requested DNS name is a valid domain name.
3. The DNS name is not denied to the machine for the request's kind (see [Denied DNS names](#denied-dns-names)).
4. The request resolves to one application on the machine (see [Resolving the application](#resolving-the-application)).
5. That application is not paused (see [Pausing an application](#pausing-an-application)).
6. That application holds the grant the request needs (see [DOM](../servers/domains.md#permission-for-an-application-to-manage-its-own-dns-names)): the DNS records grant for addresses, the TLS certificates grant for certificates.
7. The DNS name lies at or beneath a group domain of that application's own group (see [DOM](../servers/domains.md#application-reach)).
8. A managed zone covers the DNS name.

Canopy MUST normalise the requested DNS name as a claimed domain is normalised (see [DOM](../servers/domains.md#claiming-and-releasing)), and MUST refuse a DNS name that is not a syntactically valid domain name of at least two labels.
Each check MUST refuse with its own status and problem type:

| status | problem type | refused because |
| --- | --- | --- |
| 412 | `device-has-no-server` | the calling device belongs to no live machine |
| 400 | `bad-request` | the DNS name is not a valid domain name |
| 403 | `dns-name-denied` | the DNS name is denied to the machine for the request's kind |
| 409 | `dns-name-type-mismatch` | the request names an application type the machine contradicts |
| 403 | `dns-name-undeclared` | the request resolves to no application, or to several |
| 409 | `name-management-paused` | the application is paused |
| 403 | `auth-insufficient-permissions` | the application does not hold the grant the request needs |
| 403 | `name-not-entitled` | the DNS name lies within no group domain of the application's group |
| 409 | `conflict` | no managed zone covers the DNS name |

A problem type is the last path segment of the problem's `type`, which reads `/errors/{problem type}`.

### Resolving the application

Before narrowing, Canopy MUST refuse a request that names an application type the machine contradicts: a type other than the type of the application on the machine that holds the DNS name, or a type no application on the machine is.
The refusal MUST name the holder's type, or the types of the machine's applications.

Canopy MUST start from every application on the machine and narrow in this order, stopping as soon as one application remains:

1. Where an application on the machine holds the requested DNS name, for either kind, to that application.
2. Where the machine carries exactly one application, to that application.
3. Where the request names an application type, to the applications of that type.
4. To the applications that hold the grant the request needs and whose group controls a group domain covering the DNS name.

Canopy MUST refuse a request left with no application, or with several, as undeclared.

A request that passes every check MUST declare its DNS name for the application it resolved to, for the request's kind, where that application does not already hold that declaration.
Where another application holds the DNS name, Canopy MUST refuse the request as undeclared in place of declaring it.

Canopy MUST narrow a request about a DNS name held by an application on another machine exactly as it narrows one about a DNS name nobody holds.
The undeclared refusal MUST read the same in both cases.

> [!NOTE]
> A refusal that told a DNS name held elsewhere apart from one held by nobody would let a machine learn which DNS names other machines serve.

### Undeclared requests

Canopy MUST record each request it refuses as undeclared as an [undeclared request](#undeclared-request) against the machine that made it.
An undeclared request carries:

| field | meaning |
| --- | --- |
| DNS name | the DNS name asked about, normalised |
| kind | addresses or certificates |
| first asked | when the machine first asked |
| last asked | when the machine last asked |

Canopy MUST hold at most one undeclared request per machine, DNS name and kind.
A machine asking again about the same DNS name for the same kind MUST update the last-asked time of that one record.
Canopy MUST hold at most 100 undeclared requests per machine.
Past that bound, Canopy MUST refuse a request about a new DNS name or kind as undeclared without recording it, and MUST keep the records already held.

Canopy MUST end an undeclared request when an application on the machine declares the DNS name for its kind, when its kind is denied to the machine for the DNS name, when the machine's next request of its kind about the DNS name is accepted, and when a day passes without the machine asking about the DNS name for its kind.

Canopy MUST NOT disclose an undeclared request through the device API.
An undeclared request MUST read the same whether the DNS name is held by an application on another machine or by nobody.

### Denied DNS names

Canopy MUST offer an administrator to deny a DNS name to a machine for one kind, and to lift that [denial](#denial).
A denial of one kind MUST leave requests of the other kind unaffected.
A denial carries the administrator who made it, when it was made, and an optional note.
Canopy MUST NOT disclose the note through the device API.
Denying a DNS name already denied for that kind MUST replace the administrator, the time and the note.
Canopy MUST refuse to deny a DNS name for a kind while a live application on the machine declares it for that kind.

Canopy MUST NOT record a request refused as denied as an undeclared request.

A denial MUST stand until an administrator lifts it, or until an administrator declares the DNS name for its kind on one of the machine's applications, which ends it.
Canopy MUST NOT end a denial on anything the machine does or stops doing.

## Entitlements

Canopy MUST serve `GET /names/entitlements` to a device holding Write on DNS names (see [ACCROL](../private-server/access/roles.md#the-catalogue)), authenticated as [DTR](../private-server/device-trust.md#authentication) defines.
Canopy MUST answer for every live application on the machine the calling device belongs to.

The response is a JSON object:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `applications` | array of application entitlements | no | one entry per live application on the machine |
| `may_manage_dns` | boolean | yes | the sole application's DNS records grant |
| `may_manage_tls` | boolean | yes | the sole application's TLS certificates grant |
| `paused` | boolean | yes | whether the sole application is paused |
| `domains` | array of string | yes | the sole application's domains |
| `registered_names` | array of string | yes | the DNS names the sole application declares for addresses |
| `certificate_names` | array of string | no | the DNS names the sole application declares for certificates |
| `certificates` | array of held certificate | yes | the certificates Canopy holds for the sole application |

The sole application is the machine's one live application where it carries exactly one.
Where the machine carries none or several, Canopy MUST set each member describing the sole application to `false` or empty, and `applications` alone answers.

An application entitlements object:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `type` | string | yes | the application's type (see [APP](../servers/application-types.md)) |
| `may_manage_dns` | boolean | yes | whether the application holds the DNS records grant |
| `may_manage_tls` | boolean | yes | whether the application holds the TLS certificates grant |
| `paused` | boolean | yes | whether the application is paused |
| `domains` | array of string | yes | the group domains of the application's group that a configured managed zone covers |
| `registered_names` | array of string | yes | the DNS names the application declares for addresses |
| `certificate_names` | array of string | no | the DNS names the application declares for certificates, whether or not a certificate has been issued |
| `certificates` | array of held certificate | yes | the certificates and orders Canopy holds for the application |

A held certificate object:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `name` | string | yes | the DNS name it covers |
| `key_fingerprint` | string | yes | the lower-case hexadecimal SHA-256 digest of the certified key's subject public key info |
| `profile` | string or null | no | the profile it was issued under, where the authority named one |
| `not_after` | timestamp or null | no | when it expires |
| `usable` | boolean | yes | whether its chain can be served: issued, not revoked and not expired |
| `revoked` | boolean | yes | whether an administrator revoked it |
| `key_must_be_replaced` | boolean | yes | whether it was revoked for key compromise (see [CRT](certificates.md#revocation)) |

The response MUST NOT carry Canopy's identifier for an application.
Canopy MUST answer an application that holds no grant, or whose group controls no group domain, with its entry, and MUST NOT refuse the request for it.
Canopy MUST answer a machine that carries no live application with an empty `applications`.
Canopy MUST refuse the request with 412 and problem type `device-has-no-server` where the calling device belongs to no machine.

Canopy MUST carry the same object on the response to a status push (see [STA](statuses.md#response)).

## Pausing an application

Canopy MUST offer an administrator to [pause](#pause) an application, recording a reason, and to unpause it.
A pause carries the administrator who set it, when it was set, and the reason.
Pausing an application already paused MUST leave the existing pause unchanged.
Revoking a certificate MUST pause its application, as [CRT](certificates.md#revocation) defines.

> [!NOTE]
> A key revoked as compromised would otherwise have its replacement requested within minutes by a machine agent, and if the key leaked because the machine was compromised, the replacement hands the same attacker a fresh certificate.

Canopy MUST NOT unpause an application other than at an administrator's request.

While an application is paused, Canopy MUST NOT order or renew a certificate for it, and MUST NOT publish, change or withdraw an address record of it.
Pausing MUST NOT withdraw a record already published, and MUST leave a certificate already issued collectable until it expires.
On unpausing, Canopy MUST work the orders already recorded, renew the certificates that fell due, and publish the address changes waiting.

Canopy MUST NOT file the `certificate-expiry`, `certificate-issuance` or `dns-records` check of a paused application (see [CRT](certificates.md#issuance-failures) and [ADR](addresses.md#publishing-failures)).

Canopy MUST raise a self-alert against itself, check `name-management-pause-forgotten` under the `canopy` check source (see [SELF](../private-server/self-alerts.md#conditions)), while a paused application holds a certificate past the point Canopy would have renewed it:

| condition | result |
| --- | --- |
| a paused application holds a certificate past its renewal point, none expired | warning |
| a paused application holds a certificate that has expired | failed |

The self-alert MUST NOT count a certificate whose application is archived or no longer holds the TLS certificates grant, or whose DNS name the application no longer declares for certificates or no longer lies within a group domain of the application's group.
The self-alert MUST name each paused application and certificate it counts.
The self-alert MUST recover once no paused application holds such a certificate.

## Presentation

The operator interface SHOULD present DNS names and TLS certificates in separate sections wherever they appear, each section carrying only its own kind.
An application, a machine and a group SHOULD each present the two sections alike, differing in the DNS names a section covers and in the detail [ADR](addresses.md#presentation) and [CRT](certificates.md#presentation) give it.
The operator interface SHOULD NOT present a section with nothing to show.

Wherever the operator interface presents a paused application's DNS names or certificates, it MUST present the pause with its administrator, time and reason.

### On an application

An application's page MUST present the DNS names the application declares for each kind, and SHOULD present them in that kind's section.
The operator interface MUST offer an administrator to declare and to release an application's DNS names for each kind, and SHOULD offer it in that kind's section.
The operator interface MUST flag a declared DNS name that lies within no group domain of the application's group.
The operator interface MUST offer an administrator to pause and to unpause the application.

### On a group

A group's page MUST present, under each group domain of the group, the DNS names declared for each kind beneath it, in that kind's section, with the state [ADR](addresses.md#presentation) or [CRT](certificates.md#presentation) gives each.

### On a machine

A machine's page MUST present, in each kind's section, the DNS names its applications declare for that kind, each with the application declaring it.
A machine's page MUST present, in each kind's section, the machine's undeclared requests of that kind, each with when it was last asked.
The operator interface MUST offer an administrator, for each undeclared request, to declare its DNS name for its kind on one of the machine's applications, and to deny its kind to the machine for the DNS name.
Canopy MUST treat a declaration made from a machine's page as the same declaration made from the application's page, refused the same way.
A machine's page MUST present, in each kind's section, the DNS names denied to the machine for that kind, each with the administrator, the time and the note, and MUST offer an administrator to lift each denial.

### Notices

Canopy MUST NOT file an undeclared request as a check, and MUST NOT send one to a notification channel.
A group's page MUST present a notice while any of the group's machines holds an undeclared request, giving how many there are, of which kind, and on which machines, and leading to each machine.
The status page MUST present one notice across the fleet while any machine holds an undeclared request, giving how many there are, of which kind, and in which groups, and leading to each group.
A notice MUST go once the undeclared requests it counts have ended.
