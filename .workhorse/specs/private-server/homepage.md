---
id: HOME
---

# Homepage

These requirements apply to the page the operator interface opens at its root, the choosing of that page by an operator, and the default given to an operator who has not chosen.

## Terminology

### Homepage

The path within the operator interface that the interface's root opens for an operator.

## Root page

The operator interface's root MUST open the operator's chosen [homepage](#homepage) where they have chosen one, and their [default homepage](#the-default-homepage) otherwise.

A homepage MUST be a path within the operator interface that:

- begins with a single `/`;
- is more than `/` alone;
- has no `.` or `..` segment, written plainly or percent-encoded;
- carries no query and no fragment;
- carries no backslash and no control character.

Canopy MUST refuse to record a chosen homepage that is not such a path.

A homepage that names no page, whether the page was removed or the operator's access level does not show it to them, MUST open as any page that does not exist opens.
Where that homepage is the operator's chosen homepage, the home toggle on the page it opens MUST clear it.

Canopy MUST hold an operator's chosen homepage against their tailnet login, compared ignoring case, so that it holds across their sessions and the clients they use.

## Choosing a homepage

The operator interface MUST present a home toggle on every page.
The home toggle SHOULD sit in the top-right corner of the navigation, beside the Canopy mark.
The home toggle SHOULD be faint at rest, stronger and filled on the page that is the operator's homepage, and at full strength under the pointer.

Activating the home toggle on a page that is not the operator's homepage MUST make that page their chosen homepage.
Activating the home toggle on the operator's chosen homepage MUST clear their choice.
On a page that is the operator's homepage by default alone, the home toggle MUST present as on, and activating it MUST change nothing.
The home toggle's label MUST state the effect of activating it or, where activating it changes nothing, that the page is the operator's default homepage.

Choosing or clearing a homepage MUST change the acting operator's own homepage and no other operator's.
The safety grade of choosing and of clearing a homepage is defined by [SAFE](safety-modes.md#grading-the-operator-surface).

## The default homepage

An operator's default homepage is the `home` their tailnet grants give them, and the status page where their grants give none.

A Canopy capability value in the tailnet policy MAY carry these members, alongside or in place of a level key (see [ADM](access-levels.md#the-canopy-grant)):

| member | type | meaning |
| --- | --- | --- |
| `home` | string | a path within the operator interface, given to the grant's sources as a default homepage |
| `priority` | number | the rank of this value's `home` against the `home` of other values |

Canopy MUST give a `home` to the sources of its grant, resolved as [ADM](access-levels.md#resolving-grant-sources) resolves the sources of a level-conferring grant.
Canopy MUST give a `home` only where its grant's destinations include `tag:server-canopy`.
Canopy MUST rank at zero a value that carries no `priority`, or a `priority` that is not a number.
Canopy MUST ignore a `home` that is not a path a homepage may be (see [Root page](#root-page)).

> [!NOTE]
> The path rule keeps a policy value from sending an operator to another site, or back to the root.

Where an operator's grants give them several `home`s, Canopy MUST choose one as their default by, in order:

1. the highest `priority`;
2. the path with the most segments, a trailing `/` adding none, so that `/fleet/pm` ranks above `/status`;
3. the path first in alphabetical order.

> [!NOTE]
> Operators commonly sit in several overlapping policy groups, so differing `home`s are expected, and this rule settles them without reporting a conflict.

Canopy MUST refresh a default homepage derived from the policy as it refreshes the access levels derived from the policy (see [ADM](access-levels.md#freshness-and-availability)).
When the policy cannot be read, the last default homepage read MUST stand.
