---
id: QRY
---

# Query section

These requirements apply to the Query section of the operator interface, which gathers the means of querying Canopy other than its pages.

## Placement

The operator interface MUST present the Query section in the sidebar, to every operator, and SHOULD place it after Settings.
The Query section MUST hold the overview page, the SQL playground, the [fleet query interface page](mcp.md#in-the-operator-interface), a link to the private API's documentation, and a link to the public API's documentation, which documents the device API.
The Query section SHOULD hold them in that order.
The operator interface MUST present the SQL playground only where Canopy is configured with a read-only database connection and the operator holds Read on the SQL playground.
The operator interface MUST present the link to the public API's documentation only where the [internet-facing address](../overview.md#internet-facing-address) is configured.
The operator interface SHOULD open each documentation link in a new tab.

## SQL playground

Canopy MUST admit a caller to the SQL playground, its queries and its history alike, only where the caller's effective permissions hold Read on the SQL playground (see [ACCROL](access/roles.md#the-catalogue)).

> [!NOTE]
> The playground's read-only connection reads every table, those of nouns the caller may not otherwise read included, so the playground has a permission of its own.

## Overview page

The Query section MUST open on its overview page.
The overview MUST present each interface through which Canopy can be queried: the private API, the SQL playground where the Query section holds it, the fleet query interface and the device API.
For each interface, the overview MUST present what it is for, the addresses it is reached at, and the kinds of credential it authenticates by.
In place of an address, the overview MUST present the SQL playground as reached in the operator interface, and the device API's tailnet path as reached on the tailnet.
The overview MUST link each interface to its page, or to its documentation where the Query section holds a link to it.
The overview MUST name each kind of credential as the access section of Canopy's settings names it.
The overview MUST present the address of an internet-facing path only where the internet-facing address is configured.

The overview MUST say that every credential belongs to a principal, whose roles decide what the principal may read and write.
The overview MUST link to the operator's own effective permissions and to the list of principals.
