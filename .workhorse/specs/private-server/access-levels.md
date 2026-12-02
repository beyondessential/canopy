---
id: ADM
---

# Access levels

These requirements apply to the access level an operator holds on the operator interface and the private API behind it: the levels, the sources that confer them, and their presentation to an administrator and to the caller.

## Terminology

### Administrator

An operator at the admin access level.

### PM

An operator at the PM access level.

## The levels

An access level is one of admin, PM (project manager) and all, in descending order.
Each level MUST admit everything the levels below it admit.
A caller's level MUST be the highest that any source confers on them.

Canopy MUST admit a caller at the all level to every read the operator interface offers, other than the reads another spec keeps to an administrator.
Those reads include the [audit log](../platform/audit-log.md), [secret Ansible variable values](ansible/variables.md) and the [fleet query interface's access tokens](mcp.md).
Canopy MUST admit a PM to editing any group's project details (see [GRP](../servers/groups.md#project-details)) and to signing in to Tamanu (see [TSI](tamanu-sign-in.md)).
Canopy MUST admit an administrator to every read and every change the operator interface offers, Canopy's own settings included.

Every caller that reaches the operator interface bearing a tailnet user identity MUST hold the all level.

A requirement that names an administrator applies to a caller at the admin level.
A requirement that names an operator or a tailnet user, without naming a level, applies to a caller at the all level.

The safety mode a session's requests are held to is defined by [SAFE](safety-modes.md).

> [!NOTE]
> The admin access level is an operator's and is distinct from the `admin` role a device holds (see [DTR](device-trust.md#roles)).

## Sources of a level

A caller MUST hold the admin level, or the PM level, where that level's list holds the caller's login.
A caller MUST hold the admin level, or the PM level, where the tailnet policy grants that level to the caller (see [the Canopy grant](#the-canopy-grant)).

Canopy MUST hold one list for the admin level and one for the PM level.
Canopy MUST NOT offer a means of changing the tailnet policy.
Canopy MUST compare logins ignoring case, on the lists and in the policy.

## The Canopy grant

A grant in the tailnet policy confers a level where both of these hold:

- its application capabilities include `bes.au/cap/canopy` with a value that carries the level's key set true;
- its destinations include `tag:server-canopy`, the tag the Canopy service is published under on the tailnet.

The key is `admin` for the admin level and `pm` for the PM level.
A value that carries several level keys set true MUST confer each of those levels.
A value that carries no level key set true MUST confer no level.
A value can also carry a default homepage for the grant's sources (see [HOME](homepage.md#the-default-homepage)).

A grant that confers a level MUST confer it on every caller its sources cover.
A caller covered by several grants MUST receive a value from each.

## Resolving grant sources

Canopy MUST resolve each source of a grant that confers a level, against the policy that holds the grant, to the callers it covers:

| source | covers |
| --- | --- |
| a group | the member logins the policy lists for it |
| a user login | that login |
| `autogroup:member` | every caller bearing a tailnet user identity |
| `autogroup:tagged` | every caller identified only by a tailnet tag |
| `*` | every caller |
| any other autogroup | no caller |

A caller MUST hold a policy-granted level where any source of a grant conferring it covers them.

> [!NOTE]
> The operator interface admits only callers bearing a tailnet user identity, so a source that covers only tagged tailnet nodes confers a level on nobody who can use it.

## Freshness and availability

Canopy MUST resolve a caller's level afresh for each request, from the caller's tailnet user identity.

Canopy MUST read the tailnet policy periodically, and a level derived from the policy MUST reflect the policy as of the most recent read that succeeded.
Reading the policy requires read access to the tailnet policy file.
While the policy cannot be read, a level held through a list MUST stand.
Where Canopy is not configured to read the policy, the lists alone MUST confer levels.

## The permissions page

The operator interface MUST present the levels on a permissions page under the access section of Canopy's settings.
The page MUST state the actions each level admits, and SHOULD hold one row for each level, highest first.
Canopy MUST NOT present the page, the lists or the policy's grants for a level to a caller below the admin level.

Beside the admin level and the PM level, the page MUST present the level's two sources:

- the tailnet grant, naming the capability key that confers the level and the sources the policy grants it to;
- the list, with the logins on it.

The page MUST present each source of a grant as the policy writes it, with the callers it resolves to:

| source | presented as |
| --- | --- |
| a group | the number of members it lists |
| a user login | that one person |
| `autogroup:member` and `*` | everyone on the tailnet |
| any other source, including a group the policy does not define | covering no one |

Beside the all level, the page MUST state that everyone on the tailnet who can reach Canopy holds it.

The page MUST explain how to grant a level on the tailnet: the capability's name, the destination tag, that a grant's sources receive every level whose key is true, and how a grant sets a default homepage.
The page MUST state when the policy was last read, or that Canopy is not configured to read it.

Canopy MUST offer an administrator the addition of a login to a list and its removal, and MUST refuse both to a caller below the admin level.
Canopy MUST refuse to add a login that is not shaped as a tailnet login or an email address, with text either side of one `@` and no spaces or angle brackets.
Canopy MUST grade adding a login as issuing credentials and removing one as invalidating them (see [SAFE](safety-modes.md#handler-grades)).
Canopy MUST audit each addition and each removal, naming the level and the login (see [AUD](../platform/audit-log.md)).

## Reporting a level to a caller

Canopy MUST answer a caller that asks for its own level, whatever level the caller holds.
The answer MUST be the caller's level, which is the all level for a caller that no source confers a higher one on.
Canopy MUST answer a caller that bears no tailnet user identity that it holds no level.
Canopy MUST report a failure that is not an authorisation outcome, such as a list that cannot be read, as an error, and MUST NOT report it as a lower level.

> [!NOTE]
> A caller cannot tell a wrongly low answer from a true one.

## Presenting controls by level

The operator interface MUST decide the controls of a whole session from one answer to the caller's level.
Until an answer arrives, the operator interface MUST withhold every control beyond reading.
The operator interface MUST keep the answer for the session and MUST refresh it periodically.
Where a refresh fails, the operator interface MUST keep the answer it holds.
While no answer has arrived and the request for one is failing, the operator interface MUST retry, and MUST tell the operator that their access level is undetermined.

The operator interface MUST leave out a control that the operator's access level does not reach.
A control the operator could use in a higher safety mode is presented as [SAFE](safety-modes.md#presenting-graded-controls) defines.
