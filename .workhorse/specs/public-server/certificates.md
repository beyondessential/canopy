---
id: CRT
---

# Application TLS certificates

These requirements apply to the device API endpoint by which an application obtains a TLS certificate for one of its DNS names, to Canopy's ordering, keeping, renewal and revocation of those certificates, to the alerting on them, and to their presentation.

## Terminology

### Authority

The ACME certificate authority a Canopy instance is configured to obtain certificates from.

### Profile

The authority's name for a kind of certificate it issues, which sets the certificate's lifetime.

### Renewal point

The time from which Canopy renews a certificate it holds.

## Borrowed terms

| term | meaning |
| --- | --- |
| certificate signing request | a PKCS #10 certification request ([RFC 2986](https://www.rfc-editor.org/rfc/rfc2986)) |
| subject public key info, subject alternative name, revocation reason | as defined by [RFC 5280](https://www.rfc-editor.org/rfc/rfc5280) |
| account, order, `dns-01` challenge | as defined by ACME ([RFC 8555](https://www.rfc-editor.org/rfc/rfc8555)) |
| renewal information | the suggested renewal window of the ACME Renewal Information extension ([RFC 9773](https://www.rfc-editor.org/rfc/rfc9773)) |

The [declaration](dns-names.md#declaration) of a DNS name for certificates, the resolution and authorisation of a request, and its refusals other than those below are defined by [DNS](dns-names.md).
Canopy MUST accept a certificate request for a DNS name whatever addresses the application has registered for it, including none.

## Requesting

Canopy MUST serve `POST /certificates/request` to a [device](../private-server/device-trust.md#device) holding Write on TLS certificates (see [ACCROL](../private-server/access/roles.md#the-catalogue)), authenticated, checked and refused as [DNS](dns-names.md#identity-and-authorisation) defines for the certificates kind.

The request is a JSON object:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `name` | string | yes | the DNS name to certify |
| `csr` | string | yes | the certificate signing request, DER, base64 |
| `application_type` | string or null | no | the type of the application the DNS name is for (see [DNS](dns-names.md#resolving-the-application)) |

The application MUST generate its own key pair.
Canopy MUST NOT ask for or hold an application's private key.

Canopy MUST check the certificate signing request after every check [DNS](dns-names.md#identity-and-authorisation) defines has passed, and MUST refuse with 400 and problem type `bad-request` a request whose certificate signing request:

- is not valid base64, or does not parse;
- carries a signature that does not verify against its own key;
- names, in its subject common name and its subject alternative names together, anything other than exactly the requested DNS name;
- names anything other than a DNS name in a subject alternative name;
- names a wildcard;
- certifies an RSA key of fewer than 2048 bits, or a key that is neither RSA nor elliptic-curve.

Canopy MUST compare names after normalising each as [DNS](dns-names.md#identity-and-authorisation) defines.
Canopy MUST certify exactly the requested DNS name, and MUST NOT certify a narrower or wider set of names than the certificate signing request carries.

Canopy MUST prove control of a DNS name to the authority through a `dns-01` challenge in the managed zone covering it.

> [!NOTE]
> An application's DNS name often resolves to an address unreachable from the public internet, so a challenge answered at that address cannot be relied on.
> Proving control through the zone needs no address record for the DNS name held in Canopy.

## Fulfilment

Canopy MUST accept a request and work its order in the background, and MUST NOT hold the request open while the order is worked.
An accepted request MUST be durable, and its outcome MUST become collectable by repeating the request.
Canopy MUST answer a request with the order as it stands:

| status | when |
| --- | --- |
| 202 | the order is pending and no chain is collectable |
| 200 | otherwise |

The response is a JSON object:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `name` | string | yes | the DNS name, normalised |
| `state` | string | yes | one of `pending`, `issued`, `failed`, `revoked` |
| `chain` | string or null | no | the certificate chain, PEM, while it is usable |
| `profile` | string or null | no | the profile the certificate was issued under, where the authority named one |
| `not_after` | timestamp or null | no | when the certificate expires |
| `usable` | boolean | yes | whether the chain can be served: issued, not revoked and not expired |
| `revoked` | boolean | yes | whether an administrator revoked the certificate |
| `key_must_be_replaced` | boolean | yes | whether the certificate was revoked for key compromise |
| `key_should_be_replaced` | boolean | yes | whether Canopy advises replacing the certified key (see [Key replacement](#key-replacement)) |
| `last_error` | string or null | no | why the last attempt at the order failed, where one did |

Canopy MUST carry a usable chain while a renewal of it is under way, and MUST NOT carry a chain that is revoked or expired.

Canopy MUST hold at most one certificate or order per DNS name and certified key.
A request for a DNS name and key Canopy holds a current certificate for MUST be answered with that certificate, without a new order.
A request for a DNS name and key whose order is pending MUST be answered with the order as it stands.
A request for a DNS name and key whose certificate expired, whose order failed, or whose certificate was revoked for a reason other than key compromise, MUST restart the order, unless the key is retired (see [Key replacement](#key-replacement)).
A request naming a key different from any Canopy holds for the DNS name MUST open a new order.

## Records kept

Canopy MUST keep, for each certificate, the DNS name it covers, the application it was issued for, the certified key's fingerprint, the certificate signing request, the chain, the profile it was issued under, and when it was issued and expires.

## Lifetime

Canopy MUST offer an administrator to choose, for each application, the profile its certificates are requested under, from the profiles the authority advertises, and to clear that choice.
Canopy MUST refuse a profile the authority does not advertise.
Where no profile is chosen for an application, Canopy MUST request its certificates without naming a profile.
A change of profile MUST take effect on the application's next issuance or renewal, and MUST NOT change a certificate already issued.
Where the authority no longer advertises an application's chosen profile, Canopy MUST fail the order, naming the profile as unavailable, and MUST NOT request it.

## Renewal

Canopy MUST renew a certificate it holds before it expires, without being asked, and the renewed chain MUST become collectable as the first one did.
Canopy MUST set a certificate's renewal point from the authority's renewal information where the authority gives it.
Otherwise Canopy MUST set the renewal point at the time a third of the certificate's lifetime remains.
When renewing, Canopy MUST tell the authority which certificate the renewal replaces, as the renewal information extension defines.

> [!NOTE]
> A fixed interval cannot serve every lifetime: one measured in weeks leaves a certificate that lives days permanently overdue, and one measured in hours renews a long-lived certificate hundreds of times.

When ordering a certificate for a DNS name whose certificate for another key is current, Canopy MUST tell the authority that the order replaces that certificate, as the renewal information extension defines.

Canopy MUST NOT renew, and MUST stop working an order for, a certificate whose application is archived, no longer holds the TLS certificates grant, or no longer declares the DNS name for certificates, or whose DNS name no longer lies within a group domain of the application's group.
Revoking a grant MUST NOT withdraw a certificate already issued.

## Key replacement

A certified key is weak where it is an elliptic-curve key on a curve of fewer than 384 bits, or an RSA key of fewer than 3072 bits.

Canopy MUST set `key_should_be_replaced` for a certificate of a weak key from the earlier of the moment half its lifetime has passed and its renewal point, and MUST NOT set it before then or for any other key.
Advising replacement MUST NOT change whether the chain is usable, and MUST NOT stop Canopy renewing the certificate.

> [!NOTE]
> Advising from half the lifetime spreads replacement over one certificate lifetime rather than prompting every application at once, and leaves time for the new key's certificate to issue before Canopy renews the old one.
> Holding back Canopy's own renewal instead would raise `certificate-expiry` on every weak key, and leave an application that never replaces its key heading for expiry.

Once Canopy has issued a certificate for a key, every key for the same DNS name that Canopy was first asked to certify before it is retired for that DNS name.
Canopy MUST stop renewing the certificate of a retired key, and MUST stop working its order.
Canopy MUST NOT revoke a certificate on retiring its key.
Canopy MUST NOT certify a retired key again for that DNS name.
Canopy MUST refuse a request naming a retired key with 409 and problem type `certificate-key-retired`.

> [!NOTE]
> Retiring only the keys first seen earlier keeps an order for an older key that happens to issue late from retiring the key the application moved to.
> A key held in an old backup of an application cannot be brought back into use, and the distinct problem type lets a machine agent restored from one generate a fresh key and ask again without anyone reading the refusal.

## Revocation

Canopy MUST offer an administrator to revoke a certificate Canopy holds, with a revocation reason that is one of unspecified, key compromise, superseded and cessation of operation.
The operator interface MUST ask the administrator to confirm before revoking.
Canopy MUST revoke through the account that obtained the certificate, and MUST NOT ask for the application's private key.
Canopy MUST record a revocation only once the authority has accepted it.
Canopy MUST refuse to revoke an order that has produced no certificate, and a certificate already revoked.

A revocation MUST be permanent.
Canopy MUST stop renewing a revoked certificate, and MUST record the administrator who revoked it, when, and the reason.
Revoking a certificate MUST pause its application (see [DNS](dns-names.md#pausing-an-application)).

Canopy MUST tell an application that collects a revoked certificate that it is revoked, and MUST tell it separately whether the certificate was revoked for key compromise.

Canopy MUST NOT certify a key revoked for key compromise again, for any DNS name or application.
Canopy MUST refuse a request naming such a key with 409 and problem type `certificate-key-compromised`.
A revocation for any other reason MUST leave the key certifiable.

> [!NOTE]
> The distinct problem type lets a machine agent generate a fresh key and ask again without anyone reading the refusal.

## Issuance failures

Canopy MUST retry a failed order with a growing interval between attempts.

Canopy MUST file the following checks under the `canopy` check source against the application a certificate is for (see [CHK](../monitoring/checks.md)), each shipping with a ceiling of failed and not escalating by default:

| check | result | condition |
| --- | --- | --- |
| `certificate-expiry` | warning | a certificate has a third or less of its lifetime remaining |
| `certificate-expiry` | failed | a certificate has a sixth or less of its lifetime remaining, or has expired |
| `certificate-issuance` | failed | an order has failed six or more times without ever producing a certificate |

Each check MUST cover every such certificate or order of the application, graded by the worst, and MUST pass once none remains.
Canopy MUST NOT count, in the `certificate-expiry` check, a certificate of a retired key (see [Key replacement](#key-replacement)), or a certificate whose application is archived or no longer holds the TLS certificates grant, or whose DNS name the application no longer declares for certificates or no longer lies within a group domain of the application's group.
Canopy MUST evaluate that entitlement each time it evaluates the check.
A paused application raises neither check, and its pause is reported instead (see [DNS](dns-names.md#pausing-an-application)).

Canopy MUST raise self-alerts against itself (see [SELF](../private-server/self-alerts.md#conditions)) for its own inability to issue, each failed while it holds, and each recovering on the next order that does not hit it:

| check | condition |
| --- | --- |
| `certificate-authority-unreachable` | the authority cannot be reached |
| `certificate-authority-account` | the authority will not act on Canopy's account |
| `certificate-authority-throttled` | the authority refuses an order for rate limiting |

At most one of the three MUST be active at a time.
On a rate-limit refusal, Canopy MUST NOT work the orders queued behind the refused one in the same pass over the order queue.

> [!NOTE]
> The authority's rate limits are shared across every group whose domains lie in one zone, so retrying the order that was refused spends the allowance every other group needs.

## Presentation

An application's TLS certificates section MUST present the DNS names the application declares for certificates, and each certificate Canopy holds for it with the DNS name it covers, the profile it was issued under, its state, and the time left before it expires.
The section MUST present an order that has not produced a certificate as pending, or as failed with the reason.
The operator interface MUST offer an administrator to set the application's profile, and SHOULD offer it beside the application's other permissions.
The operator interface SHOULD offer revocation where a certificate is presented.

The time left SHOULD be presented once, as a duration in a unit suited to its size, with the exact instant available from it, and SHOULD be rounded the same way wherever it is presented.
The operator interface MUST grade the time left on the measure the `certificate-expiry` check uses, relative to the certificate's own lifetime and renewal point.
The time left SHOULD read as calm while the certificate is valid, draw attention once it is past its renewal point, and read as urgent once it is expiring or expired.

A group's TLS certificates section MUST present, under each group domain, the DNS names declared for certificates beneath it, and which of them hold a current certificate.

A machine's TLS certificates section MUST present the DNS names declared for certificates, each with the application declaring it and the state of its certificate, the undeclared certificate requests, and the DNS names denied for certificates (see [DNS](dns-names.md#on-a-machine)).

## Issuance authority

Canopy's settings MUST present the authority Canopy is configured to use, the profiles it advertises, and whether Canopy's account with it is usable, with the standing self-alert's message where one of the self-alerts above is active.
