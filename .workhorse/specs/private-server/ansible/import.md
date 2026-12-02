---
id: ANSIMP
---

# Importing an Ansible inventory file

These requirements apply to importing an Ansible YAML inventory file into an environment, carrying its variables and comments into Canopy.

## Borrowed terms

| term | meaning |
| --- | --- |
| inventory, host, group, `ansible_group_priority`, vault | as defined by the [Ansible documentation](https://docs.ansible.com/ansible/latest/) |

## Eligibility

Canopy MUST refuse to preview or apply an import for any operator other than an [administrator](../../overview.md#administrator).
Canopy MUST refuse an import into an environment that carries a variable, or any of whose machines carries a variable other than `managed_by_ansible` (see [ANSVAR](variables.md#managed-machines)).
Canopy MUST NOT refuse an import on account of the variables set on the environment's group.

> [!NOTE]
> An imported environment variable takes precedence over a group variable of the same name (see [ANSVAR](variables.md#variables)), so the two never clash.

## Reading the file

The file is a tree of groups under `all`, each with optional `vars`, `hosts` and `children`.
Canopy MUST carry each value as the JSON of the value Ansible reads, so that `yes` and `no` are booleans.
Canopy MUST carry a value with no JSON form, such as a date, as the text Ansible renders it as.
Canopy MUST refuse a file that does not parse as an inventory, or that has no `all` group, naming where it fails.
Canopy MUST refuse a file holding a vault-encrypted value, naming the variable.

Canopy MUST set the variables under `all` on the environment.
Canopy MUST set a host's own variables on the machine the host is matched to.
Canopy MUST set a variable of a group below `all` on each machine matched to a host in that group or in a group beneath it.
A host's own value MUST take precedence over a group's, and a nearer group's over a farther group's.
Where a host sits in groups at the same depth that set the same variable, Canopy MUST carry the value Ansible would use: the group with the higher `ansible_group_priority`, then the group whose name sorts later.
Canopy MUST NOT carry the file's groups as anything other than the source of these variables.

> [!NOTE]
> An Ansible run groups a machine by the applications on it (see [ANSRUN](runs.md#served-environment)).

Canopy MUST leave out every [reserved variable](variables.md#reserved-variable).
Where Canopy has read no [variable catalogue](variables.md#variable-catalogue), it MUST leave out `canopy_intent` and `tamanu_clone`.
Where the file's `tamanu_clone` disagrees with whether the environment is a clone, the preview MUST say so.

Where a host sets no `ansible_host`, and its key is not an address Canopy reaches the machine at, Canopy MUST set the key as the machine's `ansible_host`.
A key is an address Canopy reaches the machine at where it is the tailnet name of the machine's device, in full or by its first label, or, for a machine with no device, the recorded host of an application on it.
Where a host's key carries a `:port` suffix and the host sets no `ansible_port` of its own, Canopy MUST set the port as the machine's `ansible_port`.

> [!NOTE]
> Ansible reaches a host that sets no `ansible_host` at its key.

Canopy MUST set `managed_by_ansible` to true on every machine a host is imported onto.
Canopy MUST NOT carry a `managed_by_ansible` the file sets on a group.

Canopy MUST carry the file's comment lines as notes.
Canopy MUST append each comment within a host's entry, or in the run of comment lines directly above its key, to the notes of the machine the host is matched to.
Canopy MUST gather a host's comments from each place the file lists it.
Canopy MUST NOT import the comments of a skipped host.
Canopy MUST append every other comment to the group's notes (see [GRP](../../servers/groups.md#group-state)), under a heading naming the environment.

## Matching hosts to machines

Canopy MUST match each host against the live machines at the environment's rank by the names and addresses the host gives: its key, and its `tailscale_name`, `public_hostname` and `ansible_host`.
Canopy MUST compare those with each machine's name, the tailnet name of the device bound to it, and the hosts recorded for its applications.
Canopy MUST match a machine with no device by its name and its applications' hosts alone.
Canopy MUST propose a host that matches exactly one machine for that machine, and MUST leave a host that matches none or several for the operator to assign.

## Preview

Canopy MUST NOT apply an import until the operator has reviewed a preview of it.
The preview MUST list each host beside the machine it is matched to, and every variable the import would set, with its value and where it would be set.
The preview MUST list the reserved variables left out, and every group variable an imported environment variable would override.
The preview MUST show the comments the import would add to the group's notes and to each machine's, and MUST offer to edit or remove them before the import is applied.
The preview MUST offer to assign any host to a different machine of the environment, or to skip it.
Canopy MUST NOT import the variables of a skipped host.
Canopy MUST refuse to apply an import while a host is neither matched nor skipped, or while two hosts are matched to one machine.

A variable the variable catalogue describes MUST be secret exactly where the variable catalogue says so.
Canopy MUST propose any other variable as secret where its name, or the name of any key within its value, contains `salt`, `token`, `secret`, `password` or `key` in any letter case.
The preview MUST offer to mark or unmark as secret each variable the variable catalogue does not describe.
Secrecy applies to a whole value (see [ANSVAR](variables.md#secrecy)).

Canopy MUST hold each imported variable to the rules for setting a variable by hand (see [ANSVAR](variables.md)), and the preview MUST name each variable that breaks them.
The preview MUST name any two members the import would give the same address or the same host name (see [ANSRUN](runs.md#addresses-and-host-names)).
Canopy MUST refuse to apply an import holding either.

## Applying

Canopy MUST apply an import in full or not at all.
Canopy MUST check an import again against the environment as it stands when it is applied.
Canopy MUST refuse to apply an import where a variable has been set on the environment or its machines, or the live machines at its rank have changed, since the preview.
Canopy MUST refuse to apply an import while a run lease holds the environment (see [ANSRUN](runs.md#run-leases)).
The environment's presentation SHOULD show the imported variables as soon as the import is applied.

## Audit

Canopy MUST audit an import as one entry naming the environment, each variable it set with the machine it was set on, and the notes it added to, the group's and each machine's (see [AUD](../../platform/audit-log.md)).
