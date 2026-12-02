---
id: ADR
---

# Application DNS addresses

These requirements apply to the device API endpoint by which an application registers the addresses one of its DNS names resolves to, to Canopy's publishing of those addresses into a managed zone, and to their presentation.

The [declaration](dns-names.md#declaration) of a DNS name for addresses, the resolution and authorisation of a registration, and its refusals are defined by [DNS](dns-names.md).
Canopy MUST accept a registration for a DNS name whatever the state of the application's certificates for it.

## Registering

Canopy MUST serve `POST /names/register` to a [device](../private-server/device-trust.md#device) at the `machine` role or the `admin` role, authenticated, checked and refused as [DNS](dns-names.md#identity-and-authorisation) defines for the addresses kind.

The request is a JSON object:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `name` | string | yes | the DNS name to publish records at |
| `addresses` | array of string | yes | every external IPv4 and IPv6 address the application is reachable at |
| `application_type` | string or null | no | the type of the application the DNS name is for (see [DNS](dns-names.md#resolving-the-application)) |

The response is a JSON object:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `name` | string | yes | the DNS name, normalised |
| `addresses` | array of string | yes | the addresses Canopy will publish |
| `published_addresses` | array of string | yes | the addresses Canopy has published |
| `published` | boolean | yes | whether the published addresses match the addresses registered |
| `last_error` | string or null | no | why the last attempt to publish failed, where it did |

Canopy MUST publish in the background, and MUST answer without waiting for the managed zone.

A registration MUST replace the addresses registered before for the DNS name.
Canopy MUST publish each IPv4 address as an A record and each IPv6 address as an AAAA record, at the DNS name, in the [managed zone](../servers/domains.md#managed-zone) the DNS name resolves to.
Where an address family is no longer registered for the DNS name, Canopy MUST remove the records of that family it published.
A registration naming no addresses MUST withdraw the records Canopy published at the DNS name, and once they are withdrawn Canopy MUST end the application's declaration of the DNS name for addresses.

Canopy MUST publish the addresses an application registers without requiring proof that they are the application's.

> [!NOTE]
> The DNS records grant is the trust boundary for an application's addresses (see [DOM](../servers/domains.md#permission-for-an-application-to-manage-its-own-dns-names)).

Canopy MUST NOT change or remove a record in a managed zone that it did not publish.
Canopy MUST record the addresses it has published for each DNS name.

## Publishing failures

Canopy MUST retry publishing a DNS name's registered addresses until the managed zone holds them.
While the last attempt to publish a DNS name's addresses has failed and the zone does not hold them, Canopy MUST file the check `dns-records` under the `canopy` check source against the application that holds the DNS name (see [CHK](../monitoring/checks.md)).
The check MUST be graded failed, MUST name each such DNS name with the error, and MUST pass once every DNS name of the application is published.
The check MUST ship with a ceiling of failed and MUST NOT escalate by default.
Where the attempt failed because the zone holds a record set at the DNS name that Canopy did not publish, the error MUST say so and MUST say that removing that record set in the zone is what lets Canopy publish.

> [!NOTE]
> Nothing Canopy does clears a record set someone else made, so an error reading as a transient fault would have the name fail on every retry with no one knowing to act.
Canopy MUST NOT file the check for an archived application.

## Presentation

An application's DNS names section MUST present each DNS name the application declares for addresses, with the addresses registered, the addresses published, and whether the managed zone holds the addresses registered.
The section MUST present a DNS name declared with no addresses registered as declared without addresses, apart from a DNS name whose addresses are being withdrawn.

A group's DNS names section MUST present, under each group domain, the DNS names declared for addresses beneath it, and whether each has its records published.

A machine's DNS names section MUST present the DNS names declared for addresses, the undeclared address requests and the DNS names denied for addresses (see [DNS](dns-names.md#on-a-machine)).
