---
id: PRJ
---

# Projects view

These requirements apply to the fleet's projects view: its location, the groups it lists, the entry it presents for each group, and its search.

## Location

The projects view is a listing of the fleet (see [FLT](overview.md#navigation)).
The operator interface MUST serve the projects view at `/fleet/pm`, and MUST name it "Projects" in its navigation.
Canopy MUST offer the projects view to every operator who can read the operator interface (see [ADM](../private-server/access-levels.md#the-levels)).

> [!NOTE]
> A tailnet policy can name `/fleet/pm` as a default homepage (see [HOME](../private-server/homepage.md#the-default-homepage)), so a policy written against the address depends on it staying where it is.

## Listed groups

The projects view MUST list every live group that has a production environment, and no other group (see [GRP](groups.md#environments)).

> [!NOTE]
> The view is for reaching live Tamanu, so a project before go-live is reached on its group's page until the group has a production environment.

The projects view MUST present the groups whose PM in charge is the viewing operator in a section of their own, highlighted, ahead of a second section holding every other listed group (see [GRP](groups.md#project-details)).
Canopy MUST match the viewing operator to a PM in charge by the operator's tailnet login, ignoring case.
The projects view SHOULD omit a section that holds no group.
Within each section, the projects view SHOULD order the groups by name.

## Group entries

Each group's entry MUST present the group's name, linked to the group's page, and its project details: its project, its PM in charge and its contact on the ground.
The projects view MUST present an empty project detail as none.

Beneath the project details, each entry MUST present the Tamanu centrals and facilities in the group's production environment.
The entry SHOULD present a central ahead of a facility, and the facilities in order of name.
The entry MUST name each application as [FLT](overview.md#naming) defines, distinguishing applications that present the same name by their machine.
Where the production environment holds neither a Tamanu central nor a Tamanu facility, the entry MUST present it as having no Tamanu.

Each application presented MUST carry two addresses, each a link opening in a new tab:

| address | value |
| --- | --- |
| public address | the application's configured URL |
| tailnet address | the tailnet name of the device belonging to the application's machine, linked over HTTPS at that MagicDNS name (see [SVC](../private-server/service-links.md)) |

The projects view MUST present an address that is not known as none.
An application on a Kubernetes cluster has no machine, and so no tailnet address.
Beside each address, the projects view MUST offer sign-in to that Tamanu wherever [TSI](../private-server/tamanu-sign-in.md#where-it-is-offered) offers it.

> [!NOTE]
> A machine can be off the tailnet and an application can lack a configured URL, so either address can be missing while the other is present.

## Searching

The projects view MUST offer a search box that narrows both sections to the groups whose name, project, PM in charge or contact on the ground contains the text typed, ignoring case.
The search MUST match a PM in charge by their display name as well as by their login or address.
