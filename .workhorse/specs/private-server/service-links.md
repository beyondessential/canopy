---
id: SVC
---

# Service links

These requirements apply to the links the operator interface offers from an application's page to the web service the application runs, and from a machine's page to the Munin running on the machine.

## Application link

An application's address is its configured URL or, where it has none, the tailnet name of the [device](../overview.md#device) belonging to its machine (see [DTR](device-trust.md)).
Where an application has an address, the application's page MUST offer a link that opens the address in a new tab.
The application's page MUST NOT offer an application link for an application with no address.

Beside the link to a Tamanu central or facility, the application's page MUST offer sign-in wherever [TSI](tamanu-sign-in.md#where-it-is-offered) offers it.

## Munin link

A machine reports whether it runs Munin as a field of its pushed status (see [STA](../public-server/statuses.md#health-and-detail)).
Canopy MUST hold that flag against the machine, as one of the machine's reported figures, sourced as [FIG](figures.md#sourcing) defines.

> [!NOTE]
> Munin monitors the machine and not any application on it, so the flag and the link are the machine's.

The machine's page MUST offer a link to the machine's Munin only when both hold:

- the machine is known to run Munin;
- the device belonging to the machine has a tailnet name.

The link MUST open Munin in a new tab, over HTTPS at that tailnet MagicDNS name on port 4950.
