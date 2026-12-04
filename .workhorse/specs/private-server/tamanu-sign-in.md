---
id: TSI
---

# Signing in to Tamanu

These requirements apply to the sign-in tokens Canopy issues for a person to sign in to one Tamanu, and to the checks the machine agent on the Tamanu's machine makes before the Tamanu accepts one.

## Terminology

### Tamanu

An application of type `tamanu-central` or `tamanu-facility`.

### Sign-in token

A token Canopy issues for one person to sign in to one Tamanu as that Tamanu's administrator.

## Borrowed terms

| term | meaning |
| --- | --- |
| JSON Web Token | a signed set of claims, as defined by [RFC 7519](https://www.rfc-editor.org/rfc/rfc7519) |
| ES384 | ECDSA over P-384 with SHA-384, as defined by [RFC 7518](https://www.rfc-editor.org/rfc/rfc7518) |
| JWE | a JSON Web Encryption object in its compact serialisation, as defined by [RFC 7516](https://www.rfc-editor.org/rfc/rfc7516), with its algorithms named as in RFC 7518 |
| JWK thumbprint | a hash identifying a public key, as defined by [RFC 7638](https://www.rfc-editor.org/rfc/rfc7638) |
| origin | the scheme, host and port a web address is served from, as defined by [RFC 6454](https://www.rfc-editor.org/rfc/rfc6454) |

> [!NOTE]
> A Tamanu administrator can act as any of its users, so a sign-in is administrative access whichever account it lands on.
> Sign-in needs a permission of its own, and Canopy records every sign-in token it issues, for that reason.

## Sign-in offer

The operator interface MUST offer sign-in beside each of a Tamanu's two addresses in the [projects view](../servers/projects.md), and beside the [application link](service-links.md#application-link) on the Tamanu's own page, whatever the Tamanu's rank.

The operator interface MUST offer sign-in on an address where, and only where, all of these hold:

- the address is the Tamanu's configured URL served over HTTPS, or the tailnet name of its machine's device served over HTTPS;
- the Canopy instance has an issuer and a signing key configured (see [IDP](identity-provider.md#configuration));
- the Tamanu is live, and runs on a live machine whose [device](device-trust.md#device) holds an active key that has authenticated over mutual TLS (see [DTR](device-trust.md#authentication));
- Canopy holds the key a check source names the Tamanu by (see [STA](../public-server/statuses.md#identifying-an-application));
- a check source reporting on the Tamanu declares the `tamanu-sign-in` capability for it (see [STA](../public-server/statuses.md#capabilities)).

The operator interface MAY offer sign-in where every condition but the declaration holds, in a browser set for testing.
Canopy MUST NOT refuse to issue a token for want of the declaration.

Canopy MUST NOT issue a sign-in token to a caller not holding Write on Tamanu sign-in tokens (see [ACCROL](access/roles.md#the-catalogue)).
Signing in is graded as [SAFE](safety-modes.md#handler-grades) defines.

## Signing in

Choosing sign-in MUST issue a token at that moment, and the operator interface MUST open the Tamanu's sign-in address, carrying the token, in a new tab.
Each choice MUST issue a token of its own.
The operator interface MUST NOT issue a token in presenting a sign-in control.

The sign-in address MUST be `<origin>/login?token=<token>`.
Its origin MUST be the origin of the address sign-in was chosen beside, serialised as RFC 6454 serialises an origin: the scheme and host in lowercase, and the port only where it is not the scheme's default.
The origin MUST NOT carry the configured URL's path.

Canopy MUST refuse a sign-in as rate limited where the person has been issued thirty sign-in tokens in the preceding ten minutes.
Canopy MUST refuse a sign-in as rate limited where thirty sign-in tokens have been issued for the Tamanu in the preceding ten minutes.
Canopy MUST raise a [self-alert](self-alerts.md) as a warning while a person or a Tamanu is at its limit, naming each person and each Tamanu limited.

Where sign-in is refused, or Canopy cannot sign or encrypt the token, the operator interface MUST say why in the view sign-in was chosen in, and MUST NOT open a tab.

## Signed token

The token MUST be a JSON Web Token signed with ES384 by the signing key [IDP](identity-provider.md#signing-keys) chooses.
Its header MUST name the signing key as `kid`, and MUST carry `typ` `canopy-sign-in+jwt`.

It carries these claims:

| claim | value |
| --- | --- |
| `iss` | the Canopy instance's issuer |
| `iat` | the time of issue |
| `nbf` | equal to `iat` |
| `exp` | one minute after `iat` |
| `jti` | an identifier unique to the token |
| `sub` | `person:<login>`, the person's tailnet login in lowercase |
| `origin` | the origin of the sign-in address the token is sent to |
| `application_key` | the key a check source names the Tamanu by |
| `application_type` | the Tamanu's type |

> [!NOTE]
> The type and the subject's `person:` prefix keep a sign-in token from being taken for an [identity token](../public-server/identity-tokens.md), whose subjects name machines and applications, and the reverse.

## Encryption

Canopy MUST send the signed token encrypted, as a JWE to the active key the device of the Tamanu's machine most recently authenticated with over mutual TLS.
The encryption MUST use `ECDH-ES` key agreement and `A256GCM` content encryption, with a `cty` of `JWT`.
The ephemeral key MUST be on the curve of the key the token is encrypted to, P-256 or P-384.
Its header MUST name the key it was encrypted to by that key's JWK thumbprint, as `kid`.

> [!NOTE]
> The key the device last authenticated with is the one the machine agent holds.
> A device can hold other active keys, such as one provisioned for a person to carry elsewhere (see [DPK](provisioned-credentials.md)), which the machine agent cannot open a token with.

> [!NOTE]
> Encryption keeps the token's claims private and binds the token to one machine, not to one browser.
> Whoever holds the sign-in address can use it at that Tamanu within its minute, if the tab it was opened for has not used it first.

## Accepting a token

A Tamanu receiving a sign-in token MUST hand it to the [machine agent](../overview.md#machine-agent) on its machine before it renders anything carrying the sign-in address.
The machine agent MUST tell which Tamanu on its machine handed it the token.

> [!NOTE]
> A page carrying the sign-in address could pass it onward, for instance in a referrer.

The machine agent MUST learn Canopy's issuer from the device API (see [DID](../public-server/machine-identity.md#query)), and MUST verify a token against the key set Canopy publishes at that issuer (see [IDP](identity-provider.md#discovery)).
Where a token names a signing key absent from its copy of the key set, the machine agent MUST fetch the key set again before deciding.

The machine agent MUST accept a token only where every condition below holds, and otherwise MUST refuse it for the first condition that fails:

| order | condition | refused as |
| --- | --- | --- |
| 1 | it decrypts with a key the machine agent holds | not for this machine |
| 2 | the key set can be fetched | unverifiable for now |
| 3 | the signature verifies against the key set, `iss` is Canopy's issuer, and the type is a sign-in token's | not signed by Canopy |
| 4 | the machine agent's clock reads no earlier than thirty seconds before `nbf` and no later than thirty seconds after `exp` | expired or not yet valid |
| 5 | `origin` is one of the origins the Tamanu is configured to serve | for another address |
| 6 | `application_key` and `application_type` name the Tamanu that handed it over | for another Tamanu |
| 7 | the machine agent has not accepted a token with that `jti` before | already used |

The machine agent MUST remember each token it accepts until thirty seconds after its `exp`, across its own restarts.
On accepting a token, the machine agent MUST tell the Tamanu so, and MAY give it the token's `sub`.
On refusing one, the machine agent MUST give the Tamanu the reason, and the Tamanu MUST show the reason to the person.

> [!NOTE]
> A request's address can be relayed: a host set as an application's URL in Canopy could forward a token to the real Tamanu under its own name.
> The origin is therefore compared with the Tamanu's own configuration, and not with the address a request arrived at.

## Recording

Canopy MUST audit each issuance of a sign-in token as an important action (see [AUD](../platform/audit-log.md#actions)).
The entry's actor MUST be the person signing in, by their tailnet login.
The entry MUST name the Tamanu and its machine as the records acted on.
The entry's detail MUST hold the token's identifier, the signing key and the expiry, recorded as an identity token's issuance records them (see [IDT](../public-server/identity-tokens.md#recording)), with the JWK thumbprint of the key the token was encrypted to, the origin and the subject.
The entry MUST NOT hold the token.

Canopy MUST commit the entry before returning the token, and MUST NOT return a token whose entry it cannot commit.
Canopy MUST NOT record a sign-in refused as rate limited.
Canopy MUST keep these entries for the audit log's default retention (see [AUD](../platform/audit-log.md#keeping-entries)).
