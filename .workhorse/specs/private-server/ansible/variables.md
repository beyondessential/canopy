---
id: ANSVAR
---

# Ansible variables

These requirements apply to the variables Canopy holds for [Ansible runs](runs.md#ansible-run), set on a group, an [environment](../../overview.md#environment) or a machine, and to the variable catalogue that describes the variables the playbooks read.

## Terminology

### Scope

The group, environment or machine a variable is set on.

### Effective variables

The variables a machine is served: those of its group, its environment and the machine itself, merged by name.

### Secret variable

A variable whose whole value is marked as a secret.

### Variable catalogue

The document the [infra repository](overview.md#infra-repository) publishes, describing the variables its playbooks read and the playbooks a run can start.

### Reserved variable

A variable the variable catalogue marks as one an Ansible run sets for itself.

### Managed machine

A machine whose own `managed_by_ansible` variable is true.

## Borrowed terms

| term | meaning |
| --- | --- |
| JSON Schema | a schema as defined by [JSON Schema draft 2020-12](https://json-schema.org/draft/2020-12) |
| playbook, tag | as defined by the [Ansible documentation](https://docs.ansible.com/ansible/latest/) |

## Variables

Canopy MUST hold each variable at exactly one scope: a group, one of a group's environments, or a machine.
A variable MUST have a name, and the name MUST be unique within its scope.
Canopy MUST refuse a name that is empty, that is longer than 253 characters, that is `.` or `..`, or that holds any character other than an ASCII letter, a digit, `-`, `.` and `_`.

A value MUST be JSON, and Canopy MUST serve a value to a run as the JSON it was set as.

A machine's effective variables MUST be the variables of its group, of its environment and of the machine itself, merged by name.
A machine's value MUST take precedence over its environment's, and an environment's over its group's.
An effective variable MUST be secret exactly where the value that takes precedence is secret.

The operator interface SHOULD present a variable whose name is prefixed with an application's type against that application.
Canopy MUST NOT scope such a variable differently from any other.

Canopy MUST refuse `ansible_host` at any scope other than a machine, and MUST refuse a value of it that is not a string (see [ANSRUN](runs.md#addresses-and-host-names)).

### Secrecy

Canopy MUST offer to mark a variable as secret.
Secrecy MUST apply to a variable's whole value and never to a part of it.
Canopy MUST hold a secret variable's value in its secret store (see [BKO](../backup.md)), and MUST NOT hold it beside the variable's name.
Canopy MUST NOT write a secret variable's value to a log or to an audit entry.

Canopy MUST list the variables set under a group to any operator, a secret variable by its name and without its value.
Canopy MUST NOT return a secret variable's value other than in the environment it serves to an Ansible run (see [ANSRUN](runs.md#served-environment)).
Canopy MUST state, wherever it serves a variable, whether the variable is secret.
A consumer SHOULD NOT cache or display the value of a secret variable.

Canopy MUST refuse to set, restore or remove a variable, secret or not, for any operator other than an [administrator](../../overview.md#administrator).

## Managed machines

Canopy MUST read a `managed_by_ansible` value as true where it is the boolean `true`, the number `1`, or one of the strings `yes`, `true`, `on`, `1`, `y` and `t` in any letter case, and as false otherwise.
Canopy MUST treat a machine with no `managed_by_ansible` variable of its own as not managed.
Canopy MUST refuse `managed_by_ansible` at any scope other than a machine.

The operator interface MUST offer an administrator a switch on each machine that sets `managed_by_ansible`.
The operator interface SHOULD NOT list `managed_by_ansible` among the machine's variables.

## History

A variable's history is the audit entries that set, restored or removed it (see [AUD](../../platform/audit-log.md)).
The entry that sets a plain variable MUST record the value set.
The entry that removes a plain variable MUST record the value removed.
An entry about a secret variable MUST record that the variable changed and MUST NOT record its value.

Canopy MUST offer an administrator the restoring of a variable to any earlier value its history holds.
A restore MUST set the variable again, and Canopy MUST audit it as a set.
Canopy MUST restore a removed variable at the scope it was removed from.

Canopy MUST hold the value a set replaced, or a removal took away, from a secret variable in the secret store for seven days after that change.
Within those seven days Canopy MUST offer an administrator the restoring of the secret variable to that value.
A restore of a secret variable MUST hold the value it replaces for seven days in turn.
After the seven days Canopy MUST forget the held value.
Canopy MUST refuse to restore a secret value it has forgotten, and the refusal MUST say that the value is recoverable from the escrow.

Canopy MUST include every variable, and every earlier secret value it still holds, in the recovery escrow (see [ESC](../../jobs/escrow.md)).
Canopy MUST write the escrow again within an hour of a secret variable changing.

## Catalogue

Canopy MUST read the variable catalogue from the file `ansible/variables.schema.json` on the main branch of the infra repository.
Canopy SHOULD read it hourly.

The variable catalogue is a JSON object that is a JSON Schema of an environment's variables:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `properties` | object | yes | one member per variable, keyed by the variable's name, each the JSON Schema of that variable's value |
| `x-canopy` | object | no | the playbooks and the tag notes |

Canopy reads these members of a variable's schema:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `description` | string | no | the variable's meaning |
| `default` | any | no | the value a playbook uses where the variable is not set |
| `x-canopy.secret` | boolean | no | whether the variable is secret; false where absent |
| `x-canopy.scope` | array of `group`, `environment` and `machine` | no | the scopes the variable may be set at; every scope where absent |
| `x-canopy.applications` | array of strings | no | the application types the variable configures; any type where absent |
| `x-canopy.reserved` | boolean | no | whether the variable is reserved; false where absent |

The top-level `x-canopy` object holds:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `playbooks` | object | no | one member per playbook a run can start, keyed by the playbook's file name |
| `tags` | object | no | one member per tag that has a documented meaning, keyed by the tag, each a string describing it |

Each member of `playbooks` is an object:

| member | type | required | meaning |
| --- | --- | --- | --- |
| `intent` | `configure` or `upgrade` | yes | the [intent](runs.md#run-intent) a run of the playbook is taken with |
| `preset` | `install` or `upgrade` | no | the preset run the playbook backs (see [ANSRUN](runs.md#presentation)) |
| `description` | string | no | the playbook's purpose |
| `applications` | array of strings | no | the application types the playbook configures; every type where absent |
| `tags` | array of strings | no | the tags the playbook takes; none where absent |

A document MUST read as a variable catalogue only where it is a valid JSON Schema and every member above that it carries has the type the tables give.
Canopy MUST check a variable's value against the variable catalogue as the one property of an object, disregarding the variable catalogue's top-level `required`, and MUST assert each `format` the schema names.

Canopy MUST keep, and keep using, the last document that read as a variable catalogue while the repository cannot be reached or publishes a document that does not read as one.
Canopy MUST raise a [self-alert](../self-alerts.md) as a warning once either has lasted a day, naming which of the two holds.
That self-alert MUST clear on the next read of a document that reads as a variable catalogue.
A failure to reach the repository MUST NOT replace a verdict that the document last published does not read as a variable catalogue.
That verdict MUST stand until Canopy reads a document that does.

Canopy MUST refuse a value of a variable the variable catalogue describes where the value does not match the variable's schema.
Canopy MUST refuse to set a variable the variable catalogue describes at a scope the variable catalogue does not allow it.
Canopy MUST refuse to set a variable the variable catalogue describes as secret where the variable catalogue calls it plain, and as plain where the variable catalogue calls it secret.
Canopy MUST refuse to set a reserved variable.
Canopy MUST NOT hold a variable the variable catalogue does not describe to any of these rules, and MUST NOT hold any variable to them while it has read no variable catalogue.

Canopy MUST NOT refuse a variable on account of the application types the variable catalogue says it configures.

> [!NOTE]
> A machine is configured before its applications arrive, so the application types on it say nothing of the variables it needs.

Canopy MUST leave a stored variable as it is, secret or plain, when the variable catalogue comes to describe it or comes to describe it differently.
The operator interface MUST mark a stored variable that does not match the variable catalogue Canopy holds.
When Canopy reads a variable catalogue that calls a variable secret, it MUST move every plain value of that variable into the secret store.
A secret variable the variable catalogue stops calling secret MUST stay in the secret store until an administrator sets it again.

## Audit

Canopy MUST audit every set, restore and removal of a variable (see [AUD](../../platform/audit-log.md)).
Canopy MUST audit, as its own action, the forgetting of an earlier secret value at the end of its seven days.
Canopy MUST audit, as its own action, each change in the variable catalogue it holds, naming the commit the document was read at.
Canopy MUST audit, as its own action, each value it moves into the secret store.

## Presentation

The operator interface SHOULD present an environment's variables collapsed, showing their count, until an operator expands them.
Where neither an environment nor any of its machines carries a variable, the operator interface SHOULD offer adding the first beside an [import](import.md).

Expanded, the variables SHOULD be listed by scope, each scope nested within the one it narrows: the group's, the environment's indented beneath it, and each of the environment's machines indented beneath that.
The operator interface SHOULD list every [member](runs.md#member) of the environment, each with its [managed switch](#managed-machines).
A machine that is not managed SHOULD be greyed, with its variables collapsed until an operator expands them.
A value overriding one from a wider scope SHOULD be marked with the scope it overrides.
A secret variable SHOULD be presented by its name and the time it last changed.

Each scope SHOULD end with a row for adding a variable, operable from the keyboard alone.
The row's name SHOULD complete from the variable catalogue, showing the type, default and meaning the variable catalogue gives each variable.
The row's value SHOULD be entered in a form shaped by the variable's type.
Setting a variable SHOULD leave the operator in a fresh row of the same scope.
A value the variable catalogue types as an object SHOULD be entered as one labelled field per property the variable catalogue names, each required where the variable catalogue requires it and checked against that property's own constraints as it is typed.
A list SHOULD be entered one item at a time, with items added and removed without retyping the rest.
A list of objects SHOULD take a row of fields per item.
A value the variable catalogue does not describe SHOULD be entered as JSON.
The operator interface MUST mask the fields of a secret value as they are typed.
A variable the variable catalogue calls secret SHOULD be entered as a secret.
The row SHOULD NOT offer a variable the variable catalogue limits to other scopes, nor one the variable catalogue limits to application types the scope holds none of.
A machine with no application on it SHOULD be offered the variables of every application type.

Each variable SHOULD be editable in its row, its value opening in the form that adds one, holding its current value.
A secret variable's field SHOULD open empty, and saving it SHOULD require a new value.
Saving SHOULD replace the value, and leaving the row without saving SHOULD keep the value as it was.

Removing a variable SHOULD take no confirmation, and SHOULD be followed by an offer to undo it, which restores the value the variable had.
Each variable SHOULD open its history, newest first, offering a restore to each earlier value it can be restored to.
Each scope SHOULD list the variables removed from it in the last seven days, each opening its history.
Each scope SHOULD open its own history: every change to a variable set at that scope, removed variables included, newest first, each naming its variable and offering the same restores.

The operator interface SHOULD offer editing a scope as text, one variable per line as YAML, with names completing from the variable catalogue as they do in a row.
The text editor MUST read a value as an import reads one from an inventory file (see [ANSIMP](import.md#reading-the-file)).
A secret variable SHOULD appear in the text as a placeholder, kept unless a new value is typed over it.
A value tagged as secret in the text SHOULD be set as a secret variable.
Saving the text SHOULD apply only the changes, as variables set and removed.
The operator interface SHOULD refuse to save the text while a line breaks a rule, naming the line.
The text editor SHOULD open from a button on the scope, and from a keyboard shortcut acting on the scope that holds focus.
