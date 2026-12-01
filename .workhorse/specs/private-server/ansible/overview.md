---
id: INV
---

# Ansible

These requirements apply to Canopy's Ansible feature as a whole: the environment it serves to Ansible runs, the variables it holds for them, and the import of an Ansible inventory file.

## Terminology

### Infra repository

The repository holding the playbooks Ansible runs, the [inventory plugin](runs.md#inventory-plugin), and the [variable catalogue](variables.md#variable-catalogue) Canopy reads.

## Presentation

A group's page SHOULD present one of the group's environments at a time, letting the operator choose where the group has more than one.
For the environment it presents, the group's page MUST offer the ways to start an Ansible run (see [ANSRUN](runs.md#presentation)) and MUST present the environment's variables (see [ANSVAR](variables.md#presentation)).
