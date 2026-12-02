---
id: ACCGRT
---

# Grants

These requirements apply to the grants that give roles to principals by a condition: tailnet grants, on what the tailnet policy carries for a person, and machine grants, on a machine's fields.

## Terminology

### Tailnet grant

A grant that gives roles to the person principals whose Canopy capability value meets its condition.

### Machine grant

A grant that gives roles to the machine principals whose machine meets its condition.

### Default case

The grant of each kind that has no condition and so covers every principal of its kind.

### Canopy capability value

The value the tailnet policy gives a caller under the capability `bes.au/cap/canopy`.

## Grants in common

A grant carries a name, one condition, the roles it gives, and its state.
Canopy MUST refuse a blank grant name, and a name another grant of the same kind holds, compared ignoring case.
A principal a grant covers MUST hold each role the grant gives, through that grant, for as long as the grant covers it.
Canopy MUST offer an administrator to create, edit, suspend, resume and delete a grant.
A grant's suspension MUST record who suspended it, when, and the reason.
Suspending a grant MUST end, from the next request, every holding through it, and resuming it MUST restore them.
Canopy MUST NOT mark any grant as built in, and MUST NOT refuse to edit, suspend or delete a grant on the strength of its being seeded.

Each kind MUST have exactly one default case.
Canopy MUST offer an administrator to edit the roles a default case gives, and to suspend and resume it.
Canopy MUST NOT offer a name or a condition for a default case, and MUST refuse to delete one.

Canopy MUST audit creating, editing, suspending, resuming and deleting a grant, naming the grant and the roles it gives.

## Tailnet grants

### Tailnet conditions

A tailnet grant's condition is one of:

- a key of the Canopy capability value that equals a value, a string, a number or a boolean;
- a key of the Canopy capability value, holding a list, that contains a value.

A Canopy capability value MUST meet a condition only where the key is present and equals, or contains, the condition's value.
A key present with no value the condition names MUST NOT meet it.

Canopy MUST take a caller's Canopy capability value from each grant of the tailnet policy whose application capabilities include `bes.au/cap/canopy` and whose destinations include `tag:server-canopy`, the tag the Canopy service is published under, and whose sources cover the caller.
A caller covered by several such policy grants MUST meet a tailnet grant's condition where any of their values meets it.

> [!NOTE]
> The capability and destination are fixed, so a tailnet grant names neither.
> The keys `home` and `priority` set a default homepage (see [HOME](../homepage.md#the-default-homepage)) and are not conditions of a tailnet grant.

### Resolving policy sources

Canopy MUST resolve each source of a policy grant carrying a Canopy capability value, against the policy that holds it, to the callers it covers:

| source | covers |
| --- | --- |
| a group | the member logins the policy lists for it |
| a user login | that login |
| `autogroup:member` | every caller bearing a tailnet user identity |
| `autogroup:tagged` | every caller identified only by a tailnet tag |
| `*` | every caller |
| any other autogroup | no caller |

Canopy MUST compare logins ignoring case, in the policy and against principals.

> [!NOTE]
> Tailnet grants give roles to person principals alone, so a source that covers only tagged tailnet nodes gives a role to nobody.
> A tagged node is a principal through its tailnet tag credential (see [ACC](overview.md#tailnet-tag)).

### Provisioning

Where the tailnet policy covers a login that no person principal holds, Canopy MUST make its person principal (see [ACC](overview.md#principals)).
The default case MUST cover every person principal.

### The tailnet policy

Canopy MUST NOT offer a means of changing the tailnet policy.
Canopy MUST read the tailnet policy periodically, and holdings through tailnet grants MUST reflect the policy as of the most recent read that succeeded.
Reading the policy requires read access to the tailnet policy file.
Where Canopy is not configured to read the policy, the default case MUST be the only tailnet grant that covers anyone.

### Uncovered values

A key and value of a Canopy capability value in the policy that meets no tailnet grant's condition is uncovered.
Canopy MUST NOT count `home` and `priority` as uncovered.

### The tailnet grants page

The tailnet grants page MUST state, once, the capability and the destination the policy grants Canopy capability values under, when the policy was last read or that Canopy is not configured to read it, and a link to edit the policy in Tailscale.
The page MUST list each tailnet grant with its name and state, its condition, the sources the policy writes for the policy grants it covers, the roles it gives, the number of principals holding roles through it, and when it was last used.
The page MUST present each source as the policy writes it.
The page MUST list the default case last.
The page MUST list the uncovered values below the grants, each offering to create a grant with that condition.

## Machine grants

### Machine conditions

A machine grant's condition is one of:

| field | equals |
| --- | --- |
| group | one group |
| rank | one rank |
| cloud-hosted | true or false |
| managed by Ansible | true or false |

A machine MUST meet a condition while its own field equals the condition's value.
A machine grant MUST cover the machine principal bound to each live machine that meets its condition, and MUST cover it again or no longer as the machine's fields change.
The default case MUST cover the machine principal of every live machine.

Deleting a group MUST delete every machine grant whose condition names it.

### The machine grants page

The machine grants page MUST list each machine grant with its name and state, its condition, the roles it gives, the number of machine principals holding roles through it, offering their list, and when it was last used.
The page MUST list the default case last.

## Seeded grants

A Canopy instance MUST start with these grants:

| grant | kind | condition | gives |
| --- | --- | --- | --- |
| `admin` | tailnet | `admin` equals true | `admin` |
| `pm` | tailnet | `pm` equals true | `pm` |
| default case | tailnet | none | `everyone` |
| default case | machine | none | `fleet-machine` |
