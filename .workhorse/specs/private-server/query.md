---
id: QRY
---

# Query section

These requirements apply to the Query section of the operator interface, which gathers the means of querying Canopy other than its pages.

## Placement

The operator interface MUST present the Query section in the sidebar after Settings, to every operator.
The Query section MUST hold, in this order, the overview, the SQL playground, the [fleet query interface page](mcp.md#in-the-operator-interface), a link to the documentation of the private API, and a link to the documentation of the public API.
The operator interface MUST present the SQL playground only where Canopy is configured with a read-only database connection.
The operator interface MUST present the link to the public API's documentation only where the [internet-facing address](../overview.md#internet-facing-address) is configured.
The operator interface MUST open each documentation link in a new tab.

## Overview

The Query section MUST open on its overview.
The overview MUST present each interface through which Canopy can be queried: the private API, the SQL playground, the fleet query interface and the device API.
For each interface, the overview MUST present what it is for, its address, and the kinds of credential it authenticates by, and MUST link to its documentation or its page.
The overview MUST name each kind of credential as the access settings name it.
The overview MUST present the address of an internet-facing path only where the internet-facing address is configured.

The overview MUST say that every credential belongs to a principal, whose roles decide what the principal may read and write.
The overview MUST link to the operator's own effective permissions and to the list of principals.
