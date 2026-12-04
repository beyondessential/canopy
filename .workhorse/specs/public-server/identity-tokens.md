---
id: IDT
---

# Identity tokens

These requirements apply to the identity tokens a machine obtains from Canopy through the device API, naming the machine or one of its applications, for a relying party that trusts Canopy as an issuer (see [IDP](../private-server/identity-provider.md)).

## Terminology

### Identity token

A token Canopy signs and issues to a machine, naming the machine or one of its applications as its subject, for one relying party.

## Borrowed terms

| term | meaning |
| --- | --- |
| relying party, audience, issuer | as defined by [OpenID Connect Core 1.0](https://openid.net/specs/openid-connect-core-1_0.html) |
| JSON Web Token | a signed set of claims, as defined by [RFC 7519](https://www.rfc-editor.org/rfc/rfc7519) |
| registered claim | `iss`, `aud`, `iat`, `nbf`, `exp`, `jti` and `sub`, as defined by RFC 7519 |
| ES384 | ECDSA over P-384 with SHA-384, as defined by [RFC 7518](https://www.rfc-editor.org/rfc/rfc7518) |

## Requesting

Canopy MUST serve `POST /identity-tokens` to a [device](../private-server/device-trust.md#device) holding Write on identity tokens (see [ACCROL](../private-server/access/roles.md#the-catalogue)), authenticated as [DTR](../private-server/device-trust.md#authentication) defines.

The request is a JSON object:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `audience` | string | yes | the audience of the relying party the token is for |
| `application_type` | string | no | the type of the application on the calling device's machine the token names (see [APP](../servers/application-types.md#type-form)) |
| `application_key` | string | no | the key the application's check source reports it under (see [STA](statuses.md#identifying-an-application)) |

Canopy MUST trim `audience` before matching it.
A request MUST carry both of `application_type` and `application_key`, or neither.
Without them, the token's subject MUST be the calling device's machine.
With them, the token's subject MUST be the live application on the calling device's machine that Canopy holds under that key, where that application is of that type.
Canopy MUST match the key exactly as given.
Requesting a token MUST NOT give a key to an application, nor take one from it.

> [!NOTE]
> An application is named by the key its check source reports it under, so an agent running several applications of one type can obtain a token for each.
> Only a status push hands out a key, so an application obtains a token only once its check source has reported it under that key.

Canopy MUST mint a new token, with an identifier of its own, for each request.
Canopy MUST limit the rate of requests from each calling device.

The response is a JSON object:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `token` | string | yes | the identity token |
| `expires_at` | date-time | yes | the token's expiry |
| `subject` | string | yes | the token's `sub` |

A machine agent SHOULD present a token to its relying party as soon as it obtains one, and SHOULD request a new token each time it needs one.

## Refusals

Canopy MUST check a request against these conditions in order, and MUST refuse it for the first that holds, with the status and problem type beside it:

| order | condition | status | problem type |
| --- | --- | --- | --- |
| 1 | the calling device asks faster than Canopy accepts | 429 | `rate-limited` |
| 2 | the request carries one of `application_type` and `application_key` without the other | 400 | `bad-request` |
| 3 | the calling device belongs to no live machine | 412 | `device-has-no-server` |
| 4 | `audience` names no registered relying party | 404 | `identity-audience-unknown` |
| 5 | Canopy holds `application_key` for no live application on the calling device's machine, or holds it for one of another type than `application_type` | 404 | `identity-subject-not-found` |
| 6 | `application_type` is spelled as one of the [subject's labels](#subject) | 422 | `identity-subject-unrepresentable` |
| 7 | the subject holds no grant for the relying party | 403 | `identity-token-not-granted` |
| 8 | the subject's machine is pending or belongs to no group | 409 | `identity-subject-not-placed` |
| 9 | Canopy cannot sign, because no issuer or signing key is configured, no configured key can sign, or the key service is unavailable | 502 | `upstream` |

A refusal as not placed MUST name the placement missing.

> [!NOTE]
> The rate limit comes first, so a device stuck in a loop is held back whatever it asks for.
> An unrepresentable subject comes before a missing grant and a missing placement, because nothing clears it.
> A missing grant comes before a missing placement, so a subject missing both learns first of the one that waiting cannot clear.

## The token

An identity token MUST be a JSON Web Token signed with ES384.
Its header MUST carry `typ` `JWT`, and MUST name the signing key as `kid`.

It carries these claims:

| claim | value |
| --- | --- |
| `iss` | the Canopy instance's issuer |
| `aud` | the relying party's audience |
| `iat` | the time of issue |
| `nbf` | equal to `iat` |
| `exp` | `iat` plus the relying party's token lifetime (see [IDP](../private-server/identity-provider.md#relying-parties)) |
| `jti` | an identifier unique to the token |
| `sub` | the [subject](#subject) |
| `group_id` | the identifier of the subject's group |
| `group_name` | the name of the subject's group |
| `rank` | the subject's rank |
| `machine_id` | the identifier of the calling device's machine |
| `application_id` | for an application, its identifier |
| `application_type` | for an application, its type |

Every claim beyond the registered claims MUST be a top-level string, named without a prefix.
Canopy MUST derive every claim from its own record of the subject, and MUST NOT derive one from a tag.

> [!NOTE]
> A relying party able to match only top-level string claims can match every claim.
> A group can be renamed, so a rule matching `group_name` breaks silently on a rename, and the identifiers and fixed vocabularies are the values to match on.

### Subject

An application's subject MUST be `group:<group id>:rank:<rank>:application:<application type>:<application id>:`.
A machine's subject MUST be `group:<group id>:rank:<rank>:machine:<machine id>:`.

Every segment value MUST be drawn from lowercase letters, digits and hyphens.
A segment value MUST NOT be one of the labels `group`, `rank`, `application` and `machine`.
Canopy MUST NOT issue a token whose subject would carry a value outside that alphabet or equal to a label.
A subject MUST carry its group and its rank, and Canopy MUST NOT put a placeholder in place of either.

> [!NOTE]
> The separator terminates every segment, the last included.
> A pattern that ends at a separator then never matches a longer value sharing its prefix, and an exact match written without the trailing separator matches nothing, so a mistake in a rule refuses access.

> [!NOTE]
> The subject changes when its machine moves group or rank, and a rule written for one environment stops matching a machine that leaves it.

## Recording

Canopy MUST audit each issuance of an identity token as a routine action (see [AUD](../platform/audit-log.md#actions)).
The entry's actor MUST be the calling device, acting for the application where the subject is one.
The entry MUST name the subject and the relying party as the records acted on.
The entry's detail MUST hold the token's identifier, the signing key, the expiry and the subject as issued.
The entry MUST NOT hold the token.

Canopy MUST commit the entry before returning the token, and MUST NOT return a token whose entry it cannot commit.

Canopy MUST record a refusal as not granted as an issuance that failed, with not granted as its reason.
Canopy MUST NOT record any other refusal.

Canopy MUST keep these entries for the audit log's default retention (see [AUD](../platform/audit-log.md#keeping-entries)).
