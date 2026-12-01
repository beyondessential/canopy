---
id: DID
---

# Machine self-identity

These requirements apply to the device API endpoints by which a machine agent reads its own device and the machine that device belongs to.

## Query

Canopy MUST serve `GET /machines/self` to a [device](../private-server/device-trust.md#device) at the `machine` role or the `admin` role, authenticated as [DTR](../private-server/device-trust.md#authentication) defines.
Canopy MUST resolve the calling device, and the machine it belongs to (see [FLT](../servers/overview.md#cardinality)), from the request's authentication, and MUST NOT read either from an identifier the caller sends.

The response is a JSON object:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `device_id` | UUID | yes | the calling device |
| `machine_id` | UUID | yes | the machine the calling device belongs to |
| `applications` | array of string | yes | the type of each live application Canopy holds on that machine (see [APP](../servers/application-types.md)) |
| `issuer` | string | no | the Canopy instance's issuer (see [IDP](../private-server/identity-provider.md#configuration)) |

`applications` MUST be empty for a machine no application has been reported on.
The response MUST NOT carry Canopy's identifier for an application.
`issuer` MUST be absent where the Canopy instance has no issuer or no signing key configured.

Canopy MUST refuse the request with one of:

| status | condition |
| --- | --- |
| 401 | the request authenticates as no device |
| 403 | the calling device holds a role other than `machine` and `admin` |
| 412 | the calling device belongs to no machine |

## Deprecated query

Canopy MUST serve `GET /servers/self`, and MUST serve `GET /applications/self` with the same answer.
`GET /servers/self` is deprecated in favour of `GET /machines/self`.
Each is authenticated, and refused, as `GET /machines/self` is.

The response is a JSON object:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `server_id` | UUID | yes | the machine the calling device belongs to |
| `device_id` | UUID | yes | the calling device |

The compatibility of this response is governed by [API](../platform/api-compatibility.md).
