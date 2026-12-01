---
id: ANSRUN
---

# Ansible runs

These requirements apply to Ansible runs against an environment: the environment Canopy serves a run, the run lease the run holds, the maintenance window it declares, and how the operator interface starts one.

## Terminology

### Ansible run

One run of a playbook from the [infra repository](overview.md#infra-repository) against one environment, reading that environment from Canopy through the inventory plugin.

### Inventory plugin

The Ansible inventory plugin in the [infra repository](overview.md#infra-repository) that reads the served environment and builds Ansible's inventory from it.

### Run lease

The hold an Ansible run has on one environment while it runs.

### Run intent

The purpose a run lease is taken for: `configure`, to configure the environment as it stands, or `upgrade`, to upgrade it.

### Member

A live machine at the environment's rank that has a device bound to it, or carries an application that has reported.

## Borrowed terms

| term | meaning |
| --- | --- |
| playbook, tag, host pattern, inventory | as defined by the [Ansible documentation](https://docs.ansible.com/ansible/latest/) |

## Served environment

Canopy MUST serve an Ansible run exactly one [environment](../../overview.md#environment) (see [GRP](../../servers/groups.md#environments)).
Canopy MUST serve the environment only under a run lease, and only to the [administrator](../../overview.md#administrator) holding it.
Canopy MUST serve every member of the environment, managed or not, and no other machine.
Canopy MUST either serve the whole environment or refuse to serve it.
Canopy MUST refuse to serve the environment where it cannot read the value of a secret variable it would serve.
Every refusal to serve an environment, or to take a run lease, MUST name its reason, so that an operator can tell how to resolve it or whom to wait for.

The inventory plugin MUST build its inventory from the [managed machines](variables.md#managed-machine) among the members alone, and an Ansible run MUST NOT act on any other member.
The inventory plugin MUST take the run intent, playbook, limit and tags from the run lease Canopy serves, and MUST NOT take them from the way the run was started.

> [!NOTE]
> A lease taken for one purpose, such as configuring, would otherwise serve a run started for another, such as an upgrade of production with no plan.

The inventory plugin MUST put each managed member in Ansible groups named after each application type on it, or after the type its lease assigns it where nothing is on it (see [Machines with nothing on them](#machines-with-nothing-on-them)).
For a type holding a hyphen, the groups MUST be the part before its first hyphen and the part after it.
For a type holding no hyphen, the groups MUST be the type itself and `standalone`.

Canopy MUST offer the served environment as a `POST` to `/api/ansible/for_group`, taking a JSON object of these fields:

| field | type | required | meaning |
| --- | --- | --- | --- |
| `lease_id` | UUID | yes | the run lease the run holds |
| `intent` | `configure` or `upgrade` | no | the run intent the run was started with |
| `playbook` | string | no | the playbook the run was started with |
| `limit` | string | no | the limit the run was started with, empty for none |
| `tags` | array of strings | no | the tags the run was started with, empty for none |
| `skip_tags` | array of strings | no | the tags the run was started to skip, empty for none |

Canopy MUST refuse a read naming a run lease that is not the caller's, or that no longer holds.
[Starting a run](#starting-a-run) holds the optional fields to the lease.

The served environment is a JSON object of these fields:

| field | type | meaning |
| --- | --- | --- |
| `group_id` | UUID | the identifier of the environment's group |
| `group` | string | the name of the environment's group |
| `rank` | rank | the environment's rank |
| `lease` | run lease | the run lease the environment is served under (see [Run leases](#run-leases)) |
| `vars` | object | the group's variables and the environment's, merged by name, the environment's taking precedence |
| `secret_vars` | array of strings | the names in `vars` whose values are secret |
| `hosts` | array of hosts | the members, ordered by name |

Each host is a JSON object of these fields:

| field | type | meaning |
| --- | --- | --- |
| `id` | UUID | the machine's identifier |
| `name` | string | the machine's name |
| `host_name` | string | the member's host name (see [Addresses and host names](#addresses-and-host-names)) |
| `address` | string or null | the member's address, null where Canopy holds none |
| `applications` | array of applications | the applications on the machine, each with its `id`, its `name` as [FLT](../../servers/overview.md#naming) defines it, and its `type` |
| `assigned_type` | string or null | the application type the run lease assigns the machine, null where the lease assigns none or something is on the machine |
| `vars` | object | the member's [effective variables](variables.md#effective-variables) |
| `own_vars` | object | the variables set on the machine itself |
| `secret_vars` | array of strings | the names in `vars` whose values are secret |

Every field MUST be present in every served environment.

## Addresses and host names

Canopy MUST serve as a member's address the first of these it holds:

1. the member's `ansible_host` variable;
2. the tailnet name of the device bound to the machine;
3. the recorded host of an application on the machine.

Canopy MUST refuse to serve an environment in which two members share an address.

Canopy MUST serve each member under a host name, which is the name an Ansible run's limit and output give it.
A member's host name MUST be the first label of its address where the address is the tailnet name of its device, and the address itself otherwise.
Where a member has no address, or shares that name with another member, Canopy MUST name it instead by its machine's name reduced to ASCII letters, digits, `_`, `.` and `-`, each run of any other characters replaced by one `-` and none left at either end.
Where nothing of the machine's name remains, Canopy MUST name the member by its machine's identifier.

Canopy MUST name the managed members among themselves, and the other members among themselves.
Canopy MUST refuse to serve an environment in which two managed members would still share a host name.
Where two members that are not managed would still share a host name, Canopy MUST name every member that is not managed by its machine's identifier.

> [!NOTE]
> Ansible merges two hosts of one name into one host.

## Run leases

An environment MUST hold at most one run lease.
A run lease MUST name its environment and its run intent.
Canopy MUST refuse to take, extend or release a run lease for any operator other than an administrator.

A run lease MUST expire 30 minutes after it was taken or last extended.
Canopy MUST offer the holder of a run lease the extending of it, and MUST refuse to extend a run lease for anyone else.
Canopy MUST refuse to extend a run lease that has been released or has expired.
An Ansible run MUST extend its run lease while it runs, and MUST release it when it ends.

Canopy MUST offer the taking of a run lease as a `POST` to `/api/ansible/take_lease`, taking a JSON object of these fields:

| field | type | required | meaning |
| --- | --- | --- | --- |
| `server_group_id` | UUID | one of these two | the group's identifier |
| `group` | string | one of these two | the group's name, matched exactly |
| `rank` | rank | where the group has more than one environment | the environment's rank |
| `intent` | `configure` or `upgrade` | no | the run intent, `configure` where absent |
| `note` | string | no | the holder's description of the work |
| `take_over` | boolean | no | whether to take over a run lease another operator holds |
| `playbook` | string | no | the playbook the run is started with |
| `limit` | string | no | the limit, as an Ansible host pattern, the whole environment where absent |
| `tags` | array of strings | no | the tags the run runs |
| `skip_tags` | array of strings | no | the tags the run skips |
| `assignments` | array of assignments | no | for each machine with nothing on it, its `machine_id` and the `application_type` the run carries it as, or null to leave it unassigned |

Canopy MUST refuse a take that names both or neither of `server_group_id` and `group`, a name that several live groups share, or an archived group.
Canopy MUST refuse a take that names a rank at which the group has no environment, and a take naming no rank for a group with more than one environment or with none.

Canopy MUST offer the extending of a run lease as a `POST` to `/api/ansible/extend_lease`, and the releasing of one as a `POST` to `/api/ansible/release_lease`, each taking the lease's `lease_id`.
A release MAY carry `unless_started`, and Canopy MUST then refuse to release a run lease whose run has started.

Canopy MUST answer a take and an extension with the run lease, a JSON object of these fields:

| field | type | meaning |
| --- | --- | --- |
| `id` | UUID | the run lease's identifier |
| `server_group_id` | UUID | the identifier of the environment's group |
| `rank` | rank | the environment's rank |
| `intent` | `configure` or `upgrade` | the run intent |
| `held_by` | string or null | the tailnet login of the holder |
| `note` | string or null | the holder's description of the work |
| `taken_at` | timestamp | when it was taken |
| `expires_at` | timestamp | when it expires unless extended |
| `released_at` | timestamp or null | when it was released, null while it is held |
| `released_by` | string or null | who released it |
| `playbook` | string or null | the playbook it was taken for |
| `limit_pattern` | string or null | the limit as it was given |
| `limited_to` | array of UUIDs or null | the machines the limit matched, null where the run acts on the whole environment |
| `tags` | array of strings | the tags the run runs |
| `skip_tags` | array of strings | the tags the run skips |
| `assignments` | object | the application type assigned to each machine with nothing on it, keyed by the machine's identifier |
| `started_at` | timestamp or null | when a run first read the served environment under it |
| `release_reason` | `released`, `taken_over`, `unstarted`, `expired` or null | why it stopped holding |

### Starting a run

A run lease is started by the first read of the served environment under it.
The operator interface MUST take the run lease for the playbook the operator chooses, and MUST hand the lease to the run in the command it shows.
An Ansible run started without a run lease MAY take one of its own, and Canopy MUST treat that lease as it treats one handed to a run.

Canopy MUST release, as its own action, a run lease no run has read within 5 minutes of its being taken.
When Canopy releases a run lease in this way, the operator interface MUST tell the operator, and MUST offer to start again.
Canopy MUST offer the holder of a run lease no run has read the releasing of it, and MUST record that release as one of an unread lease.

Canopy MUST refuse a read whose `intent`, `playbook`, `limit`, `tags` or `skip_tags` differs from the run lease's, naming both, before the read starts the run.
Canopy MUST compare tags as sets, disregarding blank tags and surrounding space.
Canopy MUST treat an absent limit and an empty limit as the same.
Canopy MUST NOT hold a read's `playbook` to anything where the run lease names no playbook.

Canopy MUST refuse to take a run lease another operator holds, naming the holder, when the lease expires, and its note.
Canopy MUST offer an administrator the taking over of a run lease another operator holds, and MUST audit the takeover as such.

Canopy MUST refuse to take a run lease for a playbook the [variable catalogue](variables.md#variable-catalogue) does not list, and for any playbook while it has read no variable catalogue (see [ANSVAR](variables.md#catalogue)).
Canopy MUST refuse to take a run lease whose run intent is not the one the variable catalogue gives its playbook.
Canopy MUST refuse to take a run lease with a tag the variable catalogue does not list for its playbook.
Canopy MUST refuse to take a run lease naming a playbook or a limit for an environment with no managed member.
Canopy MUST refuse to take a run lease whose limit matches no managed member, or that Canopy cannot evaluate (see [Limits](#limits)).

Taking a run lease MUST NOT wait on Canopy's own work against the group, such as its backups or its status.

### Limits

Canopy MUST evaluate a limit against the managed members, by their host names and the Ansible groups the inventory plugin puts them in.
A limit is a list of patterns separated by `:` or `,`.
Each pattern names a host name or a group, either of which MAY hold the globs `*` and `?`, and MAY be prefixed with `&` to intersect or `!` to exclude.
The pattern `all` names every managed member.

Canopy MUST apply every plain pattern, then every `&` pattern, then every `!` pattern, whatever order they are written in.
A limit of exclusions alone MUST match every managed member less those excluded.
Canopy MUST refuse to evaluate an empty limit, an empty pattern, a pattern beginning with `~`, and a pattern holding `[`, wherever the pattern sits in the limit, including after `&` or `!`.

### Work under way

Canopy MUST treat a [maintenance window](../../monitoring/maintenance.md#maintenance-window) as the work of its declarer and of the operator whose amendment of it stands.
An amendment that a later amendment replaced MUST NOT make the window the work of the operator who made it.

Canopy MUST refuse to take a run lease while a maintenance window that is not the caller's work holds over the environment's group, over the environment, or over any machine of the environment (see [MNT](../../monitoring/maintenance.md)).
The refusal MUST name whose work the window is.
A maintenance window over a machine outside the environment MUST NOT refuse a run lease.

When a run lease starts, Canopy MUST declare a maintenance window, with the lease's holder as its declarer, over the targets the run acts on: the environment, or the machines its limit matches where that is only some of the environment's machines.
The window's note MUST name the lease's playbook, or its run intent where the lease names no playbook.
Where a window that is the holder's work already covers part of those targets, Canopy MUST let it serve for the part it covers and MUST declare the run's window over the rest only.
Where windows that are the holder's work already cover all of those targets, Canopy MUST NOT declare a window.

A window a run declared MUST end when its run lease is released or expires, and settles as any window does (see [MNT](../../monitoring/maintenance.md#settling)).
Taking over the run lease MUST pass the window to the new holder as an amendment.
Canopy MUST offer the administrator whose work the window is to hold it, giving it an expected end as a declaration does.
A held window MUST NOT end with its run lease, and ends as any window does (see [MNT](../../monitoring/maintenance.md#ending)).

### Planned upgrades

Canopy MUST refuse to take a run lease with the `upgrade` intent on a production environment unless that environment has an open upgrade plan (see [UPG](../upgrade-plans.md)).
Canopy MUST NOT refuse such a run lease on account of the plan's planned date.
Canopy MUST NOT require an upgrade plan for a run lease with the `configure` intent.

## Machines with nothing on them

A run lease MAY assign each managed member with nothing on it the application type it is to carry, from among those its playbook configures.
Canopy MUST refuse an assignment to a machine the run does not act on, to a machine with an application on it, or of a type the playbook does not configure.
Canopy MUST refuse assignments that would give the environment more than one `tamanu-central`, counting a central the environment already holds.
Canopy MUST hold the assignments with the run lease, and they last for that run alone.

The operator interface MUST show every assignment before work starts, and MUST offer to change each.
Where the environment already holds a `tamanu-central` and the playbook configures `tamanu-facility`, the operator interface SHOULD start each such machine assigned `tamanu-facility`.
The operator interface MUST NOT offer `tamanu-central` for a machine where the environment already holds one or another machine is assigned one.

## Audit

Canopy MUST audit taking, extending, taking over and releasing a run lease (see [AUD](../../platform/audit-log.md)).
The entry for taking a run lease, or taking one over, MUST record its playbook, its limit and the machines the limit matched, the tags it runs and skips, and the application type assigned to each machine with nothing on it.
Canopy MUST NOT record the further arguments typed for a playbook.

> [!NOTE]
> Further arguments are typed freely and can carry a secret.

Canopy MUST audit every read of the served environment as a routine action, naming its run intent (see [AUD](../../platform/audit-log.md#actions)).
Canopy MUST audit a run lease's first read as the run starting, an action that is not routine.
The entry for the maintenance window a run's start declares MUST name the run lease it was declared for.
Canopy MUST audit, as its own actions, its release of a run lease no run read and the expiry of a run lease.

## Presentation

The operator interface MUST offer three ways to start an Ansible run on an environment: an install, an upgrade, and a run of any playbook the variable catalogue lists.
The install and the upgrade MUST run the playbooks the variable catalogue marks as the install preset and the upgrade preset, with the run intent the variable catalogue gives each (see [ANSVAR](variables.md#catalogue)).
The operator interface MUST offer the install and the upgrade only where the environment holds a Tamanu application.
The operator interface MUST NOT offer starting a run until Canopy has read a variable catalogue, and MUST say so.
The run of any playbook MUST offer the playbooks that configure an application type the environment holds, and every playbook where the environment has a member with nothing on it.

The operator interface MUST offer to limit a run to some of the environment's managed members.
The operator interface SHOULD offer the limit as a choice of the managed members and the Ansible groups the inventory plugin puts them in, or as a typed host pattern.
The operator interface MUST show the members a limit matches as it is typed.
The operator interface MUST NOT start work under a limit that matches no member or that Canopy cannot evaluate, and MUST say which.
The operator interface MUST offer tags to run and tags to skip, chosen from those the variable catalogue lists for the playbook.
The operator interface MUST offer further arguments for the playbook, typed as on the command line.
The operator interface SHOULD collapse the tags and the further arguments until the operator asks for them.

The operator interface MUST take the run lease before it shows the command, and MUST NOT show the command until it has the lease.
The command MUST bring the operator's checkout of the infra repository up to date with its main branch, by git or by jj as the operator chooses, and MUST then run the playbook.
The command MUST run the playbook only if the update succeeded.
The command MUST hand the run its run lease in the `CANOPY_LEASE` environment variable and Canopy's address in `CANOPY_URL`, and MUST NOT otherwise name the environment or the run intent.
The command's first step, changing into the checkout, SHOULD be shown and SHOULD be left out of the text the operator interface copies.
While the run lease waits for its run, the operator interface MUST show the time left for the run to start, and MUST offer to give the lease up.
Once the run has started, the operator interface MUST say so, and MUST say that maintenance is declared.

The operator interface MUST show a refusal to take the run lease before any command, naming its reason.
Where a run lease or a maintenance window holds over the environment, the operator interface MUST name whose work it is and the work, by playbook where the lease names one and by run intent otherwise.
Where another operator's run lease holds the environment and a run can be started, the operator interface MUST offer to take the lease over, which starts a run in its place.
The operator interface MUST NOT offer to take over a run lease the operator holds.
Where the operator holds the run lease and its run has started, the operator interface MUST offer to release it, and MUST ask for confirmation first.

> [!NOTE]
> The release is for a run that ended without giving its lease back, and ends the maintenance window the run declared.
