---
id: IDP
---

# Identity provider

These requirements apply to Canopy as an OpenID Connect issuer: its configuration, its discovery documents, its signing keys, its register of relying parties, and the grants that let machines and applications obtain tokens.

## Terminology

### Token

An [identity token](../public-server/identity-tokens.md#identity-token) or a [sign-in token](tamanu-sign-in.md#sign-in-token), signed with one of Canopy's signing keys.

### Grant

A permission for one machine, or one application, to obtain identity tokens for one relying party.

## Borrowed terms

| term | meaning |
| --- | --- |
| issuer | the entity that issues tokens, named by an `https` URL, as defined by [OpenID Connect Core 1.0](https://openid.net/specs/openid-connect-core-1_0.html) |
| relying party | a service that accepts tokens from an issuer, as defined by OpenID Connect Core 1.0 |
| audience | the value of a token's `aud` claim, naming the relying party it is for, as defined by OpenID Connect Core 1.0 |
| discovery document | the issuer's provider metadata, as defined by [OpenID Connect Discovery 1.0](https://openid.net/specs/openid-connect-discovery-1_0.html) |
| key set | the issuer's public signing keys as a JWK Set, as defined by [RFC 7517](https://www.rfc-editor.org/rfc/rfc7517) |

## Configuration

Canopy MUST take its issuer and its signing keys from the Canopy instance's configuration.
Canopy MUST NOT offer an operator a means of changing the issuer or the signing keys.
Each Canopy instance MUST have an issuer no other Canopy instance has.
The issuer MUST be a name apart from the device API's.
Canopy MUST read the configuration once, when it starts.

> [!NOTE]
> Every relying party's trust configuration fixes the issuer, while the device API's name can change.

A Canopy instance with no issuer or no signing key configured MUST NOT issue tokens.

## Discovery

Canopy MUST serve the discovery document at `<issuer>/.well-known/openid-configuration`, and the key set at `<issuer>/.well-known/jwks.json`.

The discovery document is a JSON object:

| member | value |
| --- | --- |
| `issuer` | the issuer |
| `jwks_uri` | `<issuer>/.well-known/jwks.json` |
| `response_types_supported` | `["id_token"]` |
| `subject_types_supported` | `["public"]` |
| `id_token_signing_alg_values_supported` | `["ES384"]` |
| `claims_supported` | the claims an identity token can carry (see [IDT](../public-server/identity-tokens.md#the-token)) |

Canopy MUST serve the two documents from a component that serves nothing else.
That component MUST serve them without authentication.
That component MUST NOT hold access to Canopy's database, and MUST NOT be able to sign.
That component MUST build the key set from the public halves of the configured keys.

## Signing keys

Each signing key MUST be a P-384 key held by a key service that signs on Canopy's behalf.
A signing key's private half MUST NOT leave the key service.

Canopy MUST publish in the key set every configured P-384 key whose public half it has read from the key service.
Canopy MUST NOT publish or sign with a configured key that is not a P-384 key.

Canopy MUST order the configured keys by their place in the configuration, the first being the oldest.
Canopy MUST sign with the newest configured key that has matured.
A key matures thirty minutes after Canopy first observes it served at the issuer.
While no key has signed, the oldest configured key MUST count as mature.
Once Canopy has signed with a key, it MUST NOT sign with an older key.
While the key that last signed is configured but cannot be read, Canopy MUST sign with a newer key that has matured.
While the key that last signed is not configured, Canopy MUST NOT sign with any key.

> [!NOTE]
> By the time a key matures, relying parties' cached key sets include it.

Canopy MUST judge a key's maturity from the key set it fetches from the issuer, and MUST NOT judge it from its own configuration.
Canopy MUST record the moment it first observes a key served, and MUST NOT change that record.

> [!NOTE]
> The discovery component and the device API take up a configuration change separately.

Each configured key is in one of these states:

| state | holds while the key |
| --- | --- |
| not yet served | has not been observed served at the issuer |
| waiting to sign | is served and newer than the key signing, and has not matured |
| signing | is the key Canopy signs with |
| retired | is older than the key signing, and a token it signed has not yet expired |
| removable | is older than the key signing, and every token it signed has expired, which a key that never signed is from the moment a newer key signs |

> [!NOTE]
> A removable key can be taken out of the configuration without affecting any token.

The operator interface MUST present a signing key as signing, a removable key as removable, and a key in any other state as published.
The operator interface MUST present each key with the time it was first served, the time it last signed within the last ninety days, and the number of tokens it signed in the last thirty days, to two significant figures.
Canopy MUST derive those figures from the audit log's entries for tokens issued (see [IDT](../public-server/identity-tokens.md#recording) and [TSI](tamanu-sign-in.md#recording)).

Canopy MUST raise a [self-alert](self-alerts.md) when the documents served at the identity provider's issuer cannot be fetched, name a different issuer, or carry a key set that differs from the configured signing keys, and when no configured key can sign.

The self-alert MUST fail when no configured key can sign, and MUST say why.
The self-alert MUST fail when relying parties cannot verify the tokens Canopy signs: when the documents cannot be fetched, name a different issuer, or omit the key that signs.
The self-alert MUST warn when the key set differs in any other way.
The self-alert MUST warn when a configured key has never been read from the key service.
The self-alert MUST warn when a configured key is not a P-384 key, naming the key.
Canopy MUST raise documents that cannot be fetched only once they have stayed so for a few minutes.

The self-alert's detail MUST name the keys configured and not served, the keys served and not configured, and, by its reference, each key never read.
The operator interface MUST lead from each of them to the identity provider settings.
The self-alert MUST clear when the documents served match the configuration again and a key can sign.

> [!NOTE]
> A key set that differs otherwise leaves signing unaffected.
> A key never read can be neither served nor compared, so a mistyped key reference shows as this warning.

## Relying parties

Canopy MUST NOT register a relying party other than at an administrator's request.
Canopy MUST register a relying party with a name, an audience and a token lifetime.
Canopy MUST trim the name and the audience, and MUST refuse a blank one.
Canopy MUST refuse to register a relying party whose audience another relying party holds.
A token lifetime MUST be a whole number of minutes from one to sixty, and MUST default to five minutes.

Canopy MUST offer an administrator the editing of a relying party's name and token lifetime.
A changed lifetime MUST apply to tokens issued from then on, and MUST NOT change the expiry of a token already issued.
Canopy MUST NOT change a relying party's audience once it is registered.

Canopy MUST offer an administrator the removal of a relying party.
Removing a relying party MUST revoke every grant for it.
The operator interface MUST ask the administrator to confirm a removal first, saying how many grants it revokes.

Canopy MUST audit registering, editing and removing a relying party, each acting on the relying party (see [AUD](../platform/audit-log.md)).
Canopy MUST record each grant a removal revokes as a revocation of its own.
An edit's entry MUST record the name and the token lifetime it changed from and to.
A save that changes nothing MUST NOT record an entry.

## Grants

Canopy MUST NOT create a grant other than at an administrator's request.
Canopy MUST offer an administrator granting and revoking.
Canopy MUST NOT issue an identity token to a subject that holds no grant for its relying party (see [IDT](../public-server/identity-tokens.md#refusals)).

A machine's grant MUST cover only tokens naming the machine itself.
An application's grant MUST cover only tokens naming that application.

> [!NOTE]
> A relying party sees a machine and each application on it as different principals, and no workload on a machine stands in for another.

Revoking a grant MUST refuse the subject's next request.
A token already issued remains valid until it expires.

Canopy MUST keep the grants of an archived machine or application, and restoring the machine or application MUST return them.

Canopy MUST audit granting and revoking, each acting on the subject and the relying party.
A save that leaves a subject's grants as they were MUST NOT record an entry.
Canopy MUST keep the entries for granting and revoking, and for registering, editing and removing relying parties, for one year (see [AUD](../platform/audit-log.md#keeping-entries)).

## Presentation

The operator interface MUST present the identity provider on a page of its own among Canopy's settings, holding the issuer, the discovery document's address, the signing keys and the register of relying parties.
Where the Canopy instance issues no tokens, the page MUST say so.
The register MUST offer the addition, editing and removal of relying parties.
The register MUST present each relying party with its audience, its token lifetime, the number of machines and of applications holding a grant for it, and the time a token was last issued for it within the last ninety days.

A machine's edit page MUST offer, for the machine and for each of its applications, a searchable choice of the registered relying parties it may obtain tokens for.
The choice SHOULD sit beside the other permissions the page offers over the machine.
Each choice MUST present the subject its tokens carry, and MUST offer to copy it.
The operator interface MUST NOT offer the choice for a machine or application that holds no grant while no relying party is registered, while the Canopy instance issues no tokens, or while the machine is pending or belongs to no group.
