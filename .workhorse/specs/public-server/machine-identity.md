---
id: DID
---

# Device self-query

These requirements apply to the device API endpoints by which a machine agent reads its own device, the machine that device belongs to, and that machine's tags.

## Query

Canopy MUST serve `GET /machines/self` to a [device](../private-server/device-trust.md#device) holding Read on machines (see [ACCROL](../private-server/access/roles.md#the-catalogue)), authenticated as [DTR](../private-server/device-trust.md#authentication) defines.
Canopy MUST resolve the calling device, and the machine it belongs to (see [FLT](../servers/overview.md#cardinality)), from the request's authentication, and MUST NOT read either from an identifier the caller sends.

The response is a JSON object:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `device_id` | UUID | yes | the calling device |
| `machine_id` | UUID | yes | the machine the calling device belongs to |
| `applications` | array of string | yes | the type of each live application Canopy holds on that machine (see [APP](../servers/application-types.md#type-form)) |
| `issuer` | string | no | the Canopy instance's issuer (see [IDP](../private-server/identity-provider.md#configuration)) |

Where the machine has no live application, Canopy MUST answer with an empty `applications`, and MUST NOT refuse the request.
The response MUST NOT carry Canopy's identifier for an application.
`issuer` MUST be absent where the Canopy instance has no issuer or no signing key configured.

Canopy MUST refuse the request with the status and problem type beside each condition:

| status | problem type | condition |
| --- | --- | --- |
| 401 | `auth-missing-certificate`, `auth-certificate-not-found` or `auth-tailnet-identity-missing` | the request authenticates as no device |
| 403 | `auth-insufficient-permissions` | the calling device holds a role other than `machine` and `admin` |
| 412 | `device-has-no-server` | the calling device belongs to no machine |

## Tags

Canopy MUST serve `GET /tags` to a [device](../private-server/device-trust.md#device) at the `machine` role or the `admin` role, authenticated as [DTR](../private-server/device-trust.md#authentication) defines.
Canopy MUST resolve the calling device, and the machine it belongs to, from the request's authentication, as it does for [`GET /machines/self`](#query).

The response is a JSON object of tags, each value a string.
Where the machine holds exactly one live application, the response MUST be that application's effective tags.
Where the machine holds no live application, or several, the response MUST be the machine's effective tags.
The tags MUST be those Canopy answers a status push about the same target with (see [STA](statuses.md#response)).

> [!NOTE]
> A box running several workloads reads the box's tags rather than one of its applications', for the reason a split status push is answered with the machine's tags at the top level: no single application speaks for the box.

Canopy MUST refuse the request with the status and problem type beside each condition:

| status | problem type | condition |
| --- | --- | --- |
| 401 | `auth-missing-certificate`, `auth-certificate-not-found` or `auth-tailnet-identity-missing` | the request authenticates as no device |
| 403 | `auth-insufficient-permissions` | the calling device holds a role other than `machine` and `admin` |
| 412 | `device-has-no-server` | the calling device belongs to no machine |

## Deprecated query

Canopy MUST serve `GET /servers/self` and `GET /applications/self`, each answering identically.
`GET /servers/self` is deprecated in favour of `GET /machines/self`.
Canopy MUST authenticate and refuse a request to either as it does a request to `GET /machines/self`.

The response is a JSON object:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `server_id` | UUID | yes | the machine the calling device belongs to |
| `device_id` | UUID | yes | the calling device |
